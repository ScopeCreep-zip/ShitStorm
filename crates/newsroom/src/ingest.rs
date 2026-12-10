//! Spool ingestion: `spool/observations/*.jsonl` -> SQLite, one transaction
//! per file, all-or-nothing, idempotent.

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use station_contracts::observation::{
    OBSERVATION_SCHEMA_VERSION, Observation, Payload, RECEIPT_RECORD_VERSION, ReceiptRecord,
};

use crate::error::Result;
use crate::store::Store;
use crate::timeutil::{parse_date, parse_rfc3339};
use crate::util::{hex, is_cve_id};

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

fn ts(field: &str, value: Option<&str>) -> std::result::Result<(), String> {
    match value {
        Some(v) if parse_rfc3339(v).is_none() => Err(format!("{field} is not RFC 3339")),
        _ => Ok(()),
    }
}

fn date(field: &str, value: &str) -> std::result::Result<(), String> {
    parse_date(value)
        .map(|_| ())
        .ok_or_else(|| format!("{field} is not YYYY-MM-DD"))
}

fn cve(value: &str) -> std::result::Result<(), String> {
    if is_cve_id(&value.to_uppercase()) {
        Ok(())
    } else {
        Err("malformed CVE id".into())
    }
}

/// Semantic checks the JSON shape cannot express. Returns `received_at` as
/// Unix seconds.
pub fn validate(obs: &Observation) -> std::result::Result<i64, String> {
    if obs.schema_version != OBSERVATION_SCHEMA_VERSION {
        return Err(format!("unsupported schema_version {}", obs.schema_version));
    }
    for (name, v) in [("source_id", &obs.source_id), ("record_id", &obs.record_id)] {
        if v.is_empty() || v.len() > MAX_ID_BYTES || v.chars().any(char::is_control) {
            return Err(format!(
                "{name} is empty, oversized or has control characters"
            ));
        }
    }
    if obs.revision.len() > MAX_ID_BYTES {
        return Err("revision is oversized".into());
    }
    if obs.digest.len() != 64
        || !obs
            .digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("digest is not lowercase hex SHA-256".into());
    }
    let received =
        parse_rfc3339(&obs.received_at).ok_or_else(|| "received_at is not RFC 3339".to_string())?;
    ts("event_at", obs.event_at.as_deref())?;
    ts("published_at", obs.published_at.as_deref())?;
    ts("observed_at", obs.observed_at.as_deref())?;
    if let Some(d) = &obs.effective_date {
        date("effective_date", d)?;
    }
    match &obs.payload {
        Payload::Kev(k) => {
            cve(&k.cve_id)?;
            date("date_added", &k.date_added)?;
            if let Some(d) = &k.due_date {
                date("due_date", d)?;
            }
        }
        Payload::Vulnerability(v) => {
            cve(&v.cve_id)?;
            if let Some(c) = &v.cvss
                && !(0.0..=10.0).contains(&c.base_score)
            {
                return Err("cvss base_score out of range".into());
            }
        }
        Payload::Epss(e) => {
            cve(&e.cve_id)?;
            date("score_date", &e.score_date)?;
            if !(0.0..=1.0).contains(&e.probability) || !(0.0..=1.0).contains(&e.percentile) {
                return Err("epss value out of range".into());
            }
        }
        Payload::Vendor(_) | Payload::Advisory(_) | Payload::News(_) => {}
        Payload::ServiceStatus(s) => {
            ts("started_at", s.started_at.as_deref())?;
            ts("updated_at", s.updated_at.as_deref())?;
            ts("resolved_at", s.resolved_at.as_deref())?;
        }
        Payload::Outage(o) => {
            ts("started_at", o.started_at.as_deref())?;
            ts("ended_at", o.ended_at.as_deref())?;
        }
        Payload::Media(m) => {
            let start = parse_rfc3339(&m.interval_start);
            let end = parse_rfc3339(&m.interval_end);
            match (start, end) {
                (Some(s), Some(e)) if s < e => {}
                _ => return Err("media interval is not a valid [start, end)".into()),
            }
            if m.matched > m.total {
                return Err("media matched exceeds total".into());
            }
        }
    }
    Ok(received)
}

/// Apply one spool file inside a single transaction. Nothing is committed
/// unless every line is valid. Does not touch the file itself.
pub fn apply_file(store: &mut Store, path: &Path, now_unix: i64) -> Result<FileOutcome> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut reader = BufReader::new(File::open(path)?);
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
        let obs: Observation = match serde_json::from_str(text) {
            Ok(o) => o,
            Err(e) => return Ok(FileOutcome::Rejected(format!("line {line_no}: {e}"))),
        };
        let received = match validate(&obs) {
            Ok(r) => r,
            Err(e) => return Ok(FileOutcome::Rejected(format!("line {line_no}: {e}"))),
        };
        Store::upsert_observation(&tx, &obs, received)?;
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
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut text = String::new();
    if File::open(path)?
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
        if entry.file_type()?.is_file() {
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
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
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
