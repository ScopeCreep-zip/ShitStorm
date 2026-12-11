//! Spool ingestion: `spool/observations/*.jsonl` -> SQLite, one transaction
//! per file, all-or-nothing, idempotent.

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use station_contracts::extension::{self, EXTENSION_KEY, EXTENSION_VERSION, Extension, Facts};
use station_contracts::lookups::{NETWORK_COUNTRIES_KEY, NetworkCountries};
use station_contracts::observation::{self, Observation, RECEIPT_RECORD_VERSION, ReceiptRecord};
use station_contracts::spool_file::{self, SpoolFileError};

use crate::error::Result;
use crate::legacy;
use crate::store::Store;
use crate::timeutil::parse_rfc3339;
use crate::util::hex;

pub const SPOOL_DIR: &str = "spool/observations";
pub const REJECTED_DIR: &str = "spool/rejected";
pub const RECEIPT_SUFFIX: &str = ".receipt.json";
const MAX_RECEIPT_BYTES: u64 = 64 * 1024;

const MAX_LINE_BYTES: usize = 1024 * 1024;
const MAX_ID_BYTES: usize = 512;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IngestReport {
    /// Files newly committed.
    pub applied: Vec<String>,
    /// Files that had already been committed (deleted without effect).
    pub duplicates: Vec<String>,
    /// Files moved to `spool/rejected/`, with the reason.
    pub rejected: Vec<(String, String)>,
    pub observations: usize,
}

impl IngestReport {
    /// True when stored inputs changed and a new derivation is warranted.
    pub fn changed(&self) -> bool {
        !self.applied.is_empty()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FileOutcome {
    Applied(usize),
    AlreadyApplied,
    Rejected(String),
}

/// The contract checks (02 "Evidence": every limit of the observation
/// schema and the content id). Returns `received_at` as Unix seconds.
pub fn validate(obs: &Observation) -> std::result::Result<i64, String> {
    observation::validate(obs).map_err(|e| e.0)?;
    parse_rfc3339(&obs.received_at).ok_or_else(|| "received_at is not RFC 3339".to_string())
}

/// A spool line of either schema version and whether it carried a
/// withdrawal; a version 1 line is mapped to version 2 and given its
/// version 2 content id.
fn read_line(text: &str) -> std::result::Result<(Observation, bool), String> {
    let mut parsed = legacy::parse(text)?;
    if parsed.legacy {
        parsed.obs.digest = observation::content_digest(&parsed.obs).map_err(|e| e.to_string())?;
    }
    Ok((parsed.obs, parsed.withdrawn))
}

/// A sidecar line begins `{"extension_version":`.
fn is_sidecar(text: &str) -> bool {
    text.strip_prefix("{\"")
        .and_then(|r| r.strip_prefix(EXTENSION_KEY))
        .is_some_and(|r| r.starts_with("\":"))
}

/// A lookup's network-countries line begins `{"network_countries_version":`.
fn is_network_countries(text: &str) -> bool {
    text.strip_prefix("{\"")
        .and_then(|r| r.strip_prefix(NETWORK_COUNTRIES_KEY))
        .is_some_and(|r| r.starts_with("\":"))
}

fn read_sidecar(text: &str) -> std::result::Result<Extension, String> {
    let ext: Extension = serde_json::from_str(text).map_err(|e| format!("sidecar: {e}"))?;
    if ext.extension_version != EXTENSION_VERSION {
        return Err(format!(
            "unsupported extension_version {}",
            ext.extension_version
        ));
    }
    if let Facts::Weaknesses { cwes } = &ext.facts
        && !extension::weaknesses_valid(cwes)
    {
        return Err("weaknesses sidecar needs 1 to 32 distinct CWE ids".into());
    }
    if let Facts::Components { components } = &ext.facts
        && !extension::components_valid(components)
    {
        return Err("components sidecar needs 1 to 64 distinct named components".into());
    }
    if let Facts::DatabaseAliases { ids } = &ext.facts
        && !extension::database_aliases_valid(ids)
    {
        return Err("database_aliases sidecar needs 1 to 16 distinct database ids".into());
    }
    if let Facts::Ssvc(s) = &ext.facts {
        let known = ["none", "poc", "active"].contains(&s.exploitation.as_str())
            && ["yes", "no"].contains(&s.automatable.as_str())
            && ["partial", "total"].contains(&s.technical_impact.as_str());
        let bounded = [&s.version, &s.assessor]
            .iter()
            .all(|v| !v.is_empty() && v.len() <= 64 && !v.chars().any(char::is_control));
        if !known || !bounded {
            return Err("SSVC sidecar has unrecognised decision values".into());
        }
    }
    Ok(ext)
}

/// Apply one spool file inside a single transaction. Nothing is committed
/// unless every line is valid. Does not touch the file itself.
pub fn apply_file(store: &mut Store, path: &Path, now_unix: i64) -> Result<FileOutcome> {
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let file = match open_spool_file(path)? {
        Ok(file) => file,
        Err(refused) => return Ok(refused),
    };
    let mut reader = BufReader::new(file);
    let tx = store.transaction()?;
    let mut hasher = Sha256::new();
    let mut count = 0usize;
    let mut line = Vec::new();
    let mut line_no = 0usize;
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        line_no += 1;
        hasher.update(&line);
        if n > MAX_LINE_BYTES {
            return Ok(FileOutcome::Rejected(format!("line {line_no}: too long")));
        }
        let text = match std::str::from_utf8(&line) {
            Ok(t) => t.trim(),
            Err(_) => return Ok(FileOutcome::Rejected(format!("line {line_no}: not UTF-8"))),
        };
        if text.is_empty() {
            continue;
        }
        // The parser writes a sidecar's fields in declaration order, so its
        // line starts with the version key; anything else is read as an
        // observation, which refuses unknown fields.
        if is_network_countries(text) {
            let refused = match serde_json::from_str::<NetworkCountries>(text) {
                Err(e) => format!("network countries: {e}"),
                Ok(line) => match Store::upsert_network_countries(&tx, &line) {
                    Ok(()) => continue,
                    Err(crate::error::Error::Invalid(e)) => e,
                    Err(e) => return Err(e),
                },
            };
            return Ok(FileOutcome::Rejected(format!("line {line_no}: {refused}")));
        }
        if is_sidecar(text) {
            let refused = match read_sidecar(text) {
                Err(e) => e,
                Ok(ext) => match Store::upsert_extension(&tx, &ext) {
                    Ok(()) => continue,
                    Err(crate::error::Error::Invalid(e)) => e,
                    Err(e) => return Err(e),
                },
            };
            return Ok(FileOutcome::Rejected(format!("line {line_no}: {refused}")));
        }
        let (obs, withdrawn) = match read_line(text) {
            Ok(o) => o,
            Err(e) => return Ok(FileOutcome::Rejected(format!("line {line_no}: {e}"))),
        };
        let received = match validate(&obs) {
            Ok(r) => r,
            Err(e) => return Ok(FileOutcome::Rejected(format!("line {line_no}: {e}"))),
        };
        Store::upsert(&tx, &obs, received, withdrawn)?;
        count += 1;
    }
    let sha = hex(&hasher.finalize());
    if Store::file_applied(&tx, &name, &sha)? {
        // Dropping the transaction rolls back the (no-op) upserts.
        return Ok(FileOutcome::AlreadyApplied);
    }
    Store::record_file(&tx, &name, &sha, now_unix, count)?;
    tx.commit()?;
    Ok(FileOutcome::Applied(count))
}

/// Semantic checks on a receipt record; returns `retrieved_at` as Unix
/// seconds.
pub fn validate_receipt(record: &ReceiptRecord, name: &str) -> std::result::Result<i64, String> {
    if record.record_version != RECEIPT_RECORD_VERSION {
        return Err(format!(
            "unsupported record_version {}",
            record.record_version
        ));
    }
    for (field, v) in [
        ("source_id", record.source_id.as_str()),
        ("receipt_id", record.receipt_id.as_str()),
        (
            "parser_version",
            record.parser_version.as_deref().unwrap_or(""),
        ),
    ] {
        if v.is_empty() || v.len() > MAX_ID_BYTES || v.chars().any(char::is_control) {
            return Err(format!(
                "{field} is empty, oversized or has control characters"
            ));
        }
    }
    if name != format!("{}{RECEIPT_SUFFIX}", record.receipt_id) {
        return Err("file name does not match receipt_id".into());
    }
    if record.observations.is_none() {
        return Err("observations count missing".into());
    }
    parse_rfc3339(&record.retrieved_at).ok_or_else(|| "retrieved_at is not RFC 3339".into())
}

/// Store one receipt record. Idempotent on its receipt id.
pub fn apply_receipt(store: &mut Store, path: &Path, now_unix: i64) -> Result<FileOutcome> {
    let name = path
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let file = match open_spool_file(path)? {
        Ok(file) => file,
        Err(refused) => return Ok(refused),
    };
    let mut text = String::new();
    if file
        .take(MAX_RECEIPT_BYTES + 1)
        .read_to_string(&mut text)
        .is_err()
        || text.len() as u64 > MAX_RECEIPT_BYTES
    {
        return Ok(FileOutcome::Rejected("not bounded UTF-8".into()));
    }
    let record: ReceiptRecord = match serde_json::from_str(&text) {
        Ok(r) => r,
        Err(e) => return Ok(FileOutcome::Rejected(e.to_string())),
    };
    let retrieved = match validate_receipt(&record, &name) {
        Ok(t) => t,
        Err(e) => return Ok(FileOutcome::Rejected(e)),
    };
    let tx = store.transaction()?;
    Store::insert_receipt(&tx, &record, retrieved, now_unix)?;
    tx.commit()?;
    Ok(FileOutcome::Applied(0))
}

use std::io::Read as _;

/// Open a spool file through the shared no-follow, owner-checked helper. A
/// refusal (link, FIFO, foreign owner) rejects the file with its cause; an
/// I/O failure is an error.
fn open_spool_file(path: &Path) -> Result<std::result::Result<File, FileOutcome>> {
    match spool_file::open(path) {
        Ok(file) => Ok(Ok(file)),
        Err(SpoolFileError::Refused { cause, .. }) => Ok(Err(FileOutcome::Rejected(format!(
            "spool file refused: {cause}"
        )))),
        Err(e @ SpoolFileError::Io { .. }) => Err(std::io::Error::from(e).into()),
    }
}

fn spool_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Writers rename finished files into place; skip their temporaries.
        let jsonl = Path::new(&name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jsonl"));
        if name.starts_with('.') || !(jsonl || name.ends_with(RECEIPT_SUFFIX)) {
            continue;
        }
        // Links, FIFOs and the like go on to the reader, which refuses them
        // with a cause and moves them aside instead of leaving them queued.
        if !entry.file_type()?.is_dir() {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

/// Ingest every finished file in the spool, in name order (a fetch's
/// observations before its receipt record). A file is deleted only after its
/// transaction committed; an invalid file is moved aside.
pub fn ingest_spool(store: &mut Store, state: &Path, now_unix: i64) -> Result<IngestReport> {
    let mut report = IngestReport::default();
    for path in spool_files(&state.join(SPOOL_DIR))? {
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let outcome = if name.ends_with(RECEIPT_SUFFIX) {
            apply_receipt(store, &path, now_unix)?
        } else {
            apply_file(store, &path, now_unix)?
        };
        match outcome {
            FileOutcome::Applied(n) => {
                fs::remove_file(&path)?;
                report.observations += n;
                report.applied.push(name);
            }
            FileOutcome::AlreadyApplied => {
                fs::remove_file(&path)?;
                report.duplicates.push(name);
            }
            FileOutcome::Rejected(reason) => {
                let rejected = state.join(REJECTED_DIR);
                fs::create_dir_all(&rejected)?;
                fs::rename(&path, rejected.join(&name))?;
                report.rejected.push((name, reason));
            }
        }
    }
    Ok(report)
}
