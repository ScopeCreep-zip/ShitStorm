//! The file queue between broker, parser and newsroom.
//!
//! ```text
//! spool/raw/<source_id>/<receipt_id>.receipt.json + .body   (input)
//! spool/raw/<source_id>/<receipt_id>.check.json              (input: 304 or unchanged)
//! spool/observations/<receipt_id>.jsonl                      (output)
//! spool/observations/<receipt_id>.receipt.json               (output: receipt record)
//! spool/acks/<source_id>/<receipt_id>.{accepted,rejected}    (output, for the broker)
//! spool/rejected/<source_id>/<receipt_id>.{receipt.json,body,reason.txt}
//! ```
//!
//! Output is written to `<name>.tmp`, synced and renamed, so a reader never
//! sees a partial file. The raw pair is removed only after the output is in
//! place; if the process dies in between, the next pass sees the finished
//! output and just removes the pair. A body that fails any check is moved to
//! `rejected/` with a reason file and produces no observations.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek as _, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use station_contracts::spool_file::{self, SpoolFileError};

use crate::receipt::is_safe_id;
use crate::record::{self, CHECK_SUFFIX, RECORD_SUFFIX};
use crate::{Limits, ParseError, Receipt, SOURCE_ID_MAX, sanitize};

const RECEIPT_SUFFIX: &str = ".receipt.json";
const RECEIPT_MAX_BYTES: u64 = 64 * 1024;
/// Rejected fetches kept per source for diagnosis; older ones are deleted so
/// a persistently broken source cannot fill the disk.
pub const REJECTED_KEEP: usize = 20;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    pub accepted: usize,
    pub rejected: usize,
    pub observations: u64,
    /// Broker checks (304 or unchanged body) passed on.
    pub checks: usize,
}

pub struct Spool {
    raw: PathBuf,
    observations: PathBuf,
    rejected: PathBuf,
    acks: PathBuf,
}

/// Hash an open body file and rewind it for the parser, so the bytes hashed
/// are the bytes parsed.
fn hash_file(file: &mut File) -> io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    file.seek(io::SeekFrom::Start(0))?;
    let hex = station_contracts::observation::lower_hex(&hasher.finalize());
    Ok((hex, total))
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

impl Spool {
    #[must_use]
    pub fn new(state_dir: &Path) -> Self {
        let spool = state_dir.join("spool");
        Spool {
            raw: spool.join("raw"),
            observations: spool.join("observations"),
            rejected: spool.join("rejected"),
            acks: spool.join("acks"),
        }
    }

    /// Process everything currently waiting. I/O errors on the spool itself
    /// are returned; a bad body is a rejection, not an error.
    pub fn process_once(&self, limits: &Limits) -> io::Result<Summary> {
        let mut summary = Summary::default();
        if !self.raw.is_dir() {
            return Ok(summary);
        }
        fs::create_dir_all(&self.observations)?;
        let mut sources: Vec<PathBuf> = Vec::new();
        for entry in fs::read_dir(&self.raw)? {
            let entry = entry?;
            let name = entry.file_name();
            let safe = name.to_str().is_some_and(|n| is_safe_id(n, SOURCE_ID_MAX));
            if safe && fs::symlink_metadata(entry.path())?.file_type().is_dir() {
                sources.push(entry.path());
            }
        }
        sources.sort();
        for dir in sources {
            let mut receipts: Vec<String> = Vec::new();
            let mut checks: Vec<String> = Vec::new();
            for entry in fs::read_dir(&dir)? {
                let name = entry?.file_name();
                let Some(name) = name.to_str() else { continue };
                if let Some(stem) = name.strip_suffix(RECEIPT_SUFFIX)
                    && is_safe_id(stem, 200)
                {
                    receipts.push(stem.to_string());
                } else if let Some(stem) = name.strip_suffix(CHECK_SUFFIX)
                    && is_safe_id(stem, 200)
                {
                    checks.push(stem.to_string());
                }
            }
            receipts.sort();
            checks.sort();
            let source_id = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            for stem in receipts {
                self.process_one(&dir, &source_id, &stem, limits, &mut summary)?;
            }
            for stem in checks {
                self.process_check(&dir, &source_id, &stem, &mut summary)?;
            }
        }
        Ok(summary)
    }

    fn process_one(
        &self,
        dir: &Path,
        source_id: &str,
        stem: &str,
        limits: &Limits,
        summary: &mut Summary,
    ) -> io::Result<()> {
        let receipt_path = dir.join(format!("{stem}{RECEIPT_SUFFIX}"));
        let body_path = dir.join(format!("{stem}.body"));
        let output = self.observations.join(format!("{stem}.jsonl"));

        let committed = match spool_file::open(&output) {
            Ok(file) => Some(file),
            Err(e) if e.is_not_found() => None,
            Err(e) => return Err(e.into()),
        };
        if let Some(mut committed) = committed {
            // Already committed by an earlier pass that died before cleanup;
            // finish what that pass would have written after the output.
            if let Ok(receipt) = read_receipt(&receipt_path) {
                let record_path = self.observations.join(format!("{stem}{RECORD_SUFFIX}"));
                if fs::symlink_metadata(&record_path).is_err() {
                    let mut text = String::new();
                    committed.read_to_string(&mut text)?;
                    let count = text.lines().count();
                    record::write_json(&record_path, &record::accepted(&receipt, count as u64))?;
                }
            }
            record::acknowledge(&self.acks, source_id, stem, true)?;
            remove_pair(&receipt_path, &body_path)?;
            return Ok(());
        }
        match self.convert(&receipt_path, &body_path, source_id, stem, &output, limits) {
            Ok((receipt, count)) => {
                record::write_json(
                    &self.observations.join(format!("{stem}{RECORD_SUFFIX}")),
                    &record::accepted(&receipt, count),
                )?;
                sync_dir(&self.observations);
                record::acknowledge(&self.acks, source_id, stem, true)?;
                remove_pair(&receipt_path, &body_path)?;
                summary.accepted += 1;
                summary.observations += count;
                eprintln!(
                    "station-parser: accepted source={source_id} receipt={stem} observations={count}"
                );
            }
            Err(Outcome::Io(e)) => return Err(e),
            Err(Outcome::Rejected(reason)) => {
                self.reject(&receipt_path, &body_path, source_id, stem, &reason)?;
                record::acknowledge(&self.acks, source_id, stem, false)?;
                summary.rejected += 1;
                eprintln!(
                    "station-parser: rejected source={source_id} receipt={stem} reason={}",
                    reason.code
                );
            }
        }
        Ok(())
    }

    /// Pass a broker check (304 or unchanged body) on to the newsroom.
    fn process_check(
        &self,
        dir: &Path,
        source_id: &str,
        stem: &str,
        summary: &mut Summary,
    ) -> io::Result<()> {
        let check_path = dir.join(format!("{stem}{CHECK_SUFFIX}"));
        let parsed = read_bounded(&check_path)
            .and_then(|text| record::check(&text, source_id, stem).map_err(Outcome::from));
        match parsed {
            Ok(rec) => {
                record::write_json(
                    &self.observations.join(format!("{stem}{RECORD_SUFFIX}")),
                    &rec,
                )?;
                sync_dir(&self.observations);
                fs::remove_file(&check_path)?;
                summary.checks += 1;
            }
            Err(Outcome::Io(e)) => return Err(e),
            Err(Outcome::Rejected(reason)) => {
                let rejected = self.rejected.join(source_id);
                fs::create_dir_all(&rejected)?;
                fs::write(
                    rejected.join(format!("{stem}.reason.txt")),
                    format!(
                        "{}\n{}\n",
                        reason.code,
                        sanitize::clean_lossy(&reason.detail, 512)
                    ),
                )?;
                fs::rename(&check_path, rejected.join(format!("{stem}{CHECK_SUFFIX}")))?;
                prune_rejected(&rejected)?;
                summary.rejected += 1;
                eprintln!(
                    "station-parser: rejected source={source_id} check={stem} reason={}",
                    reason.code
                );
            }
        }
        Ok(())
    }

    fn convert(
        &self,
        receipt_path: &Path,
        body_path: &Path,
        source_id: &str,
        stem: &str,
        output: &Path,
        limits: &Limits,
    ) -> Result<(Receipt, u64), Outcome> {
        let receipt = read_receipt(receipt_path)?;
        receipt.validate()?;
        if receipt.source_id != source_id || receipt.receipt_id != stem {
            return Err(ParseError::new(
                "bad_receipt",
                "receipt does not match its location in the spool",
            )
            .into());
        }
        let mut body = match spool_file::open(body_path) {
            Ok(file) => file,
            Err(e) if e.is_not_found() => {
                return Err(
                    ParseError::new("missing_body", "no body file beside the receipt").into(),
                );
            }
            Err(e) => return Err(unsafe_file(e)),
        };
        let (sha256, bytes) = hash_file(&mut body)?;
        if bytes != receipt.bytes || sha256 != receipt.sha256 {
            return Err(ParseError::new(
                "digest_mismatch",
                "body does not match the receipt's size and SHA-256",
            )
            .into());
        }

        let tmp = output.with_extension("jsonl.tmp");
        let result = (|| -> Result<u64, Outcome> {
            let mut writer = BufWriter::new(File::create(&tmp)?);
            let mut count = 0u64;
            let mut io_error: Option<io::Error> = None;
            let parsed = crate::parse_open_file(body, body_path, &receipt, limits, &mut |line| {
                let written = serde_json::to_writer(&mut writer, &line)
                    .map_err(io::Error::from)
                    .and_then(|()| writer.write_all(b"\n"));
                match written {
                    Ok(()) => {
                        if matches!(line, crate::Output::Observation(_)) {
                            count += 1;
                        }
                        Ok(())
                    }
                    Err(e) => {
                        io_error = Some(e);
                        Err(ParseError::new("io", "could not write observations"))
                    }
                }
            });
            if let Some(e) = io_error {
                return Err(Outcome::Io(e));
            }
            parsed?;
            let file = writer
                .into_inner()
                .map_err(|e| Outcome::Io(e.into_error()))?;
            file.sync_all()?;
            Ok(count)
        })();
        match result {
            Ok(count) => {
                fs::rename(&tmp, output)?;
                sync_dir(&self.observations);
                Ok((receipt, count))
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    fn reject(
        &self,
        receipt_path: &Path,
        body_path: &Path,
        source_id: &str,
        stem: &str,
        reason: &ParseError,
    ) -> io::Result<()> {
        let dir = self.rejected.join(source_id);
        fs::create_dir_all(&dir)?;
        let reason_path = dir.join(format!("{stem}.reason.txt"));
        let tmp = dir.join(format!("{stem}.reason.txt.tmp"));
        let text = format!(
            "{}\n{}\n",
            reason.code,
            sanitize::clean_lossy(&reason.detail, 512)
        );
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &reason_path)?;
        if fs::symlink_metadata(body_path).is_ok() {
            fs::rename(body_path, dir.join(format!("{stem}.body")))?;
        }
        fs::rename(receipt_path, dir.join(format!("{stem}{RECEIPT_SUFFIX}")))?;
        prune_rejected(&dir)?;
        sync_dir(&dir);
        Ok(())
    }
}

/// Keep the newest [`REJECTED_KEEP`] rejections. Receipt ids begin with the
/// source id and a UTC timestamp, so name order is age order.
fn prune_rejected(dir: &Path) -> io::Result<()> {
    let mut stems: Vec<String> = Vec::new();
    for entry in fs::read_dir(dir)? {
        if let Some(stem) = entry?
            .file_name()
            .to_str()
            .and_then(|n| n.strip_suffix(".reason.txt"))
        {
            stems.push(stem.to_string());
        }
    }
    stems.sort();
    let excess = stems.len().saturating_sub(REJECTED_KEEP);
    for stem in &stems[..excess] {
        for suffix in [".body", RECEIPT_SUFFIX, CHECK_SUFFIX, ".reason.txt"] {
            match fs::remove_file(dir.join(format!("{stem}{suffix}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    Ok(())
}

fn remove_pair(receipt_path: &Path, body_path: &Path) -> io::Result<()> {
    // Receipt first: a body without a receipt is never picked up again.
    fs::remove_file(receipt_path)?;
    match fs::remove_file(body_path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A spool metadata file, at most 64 KiB of UTF-8.
fn read_bounded(path: &Path) -> Result<String, Outcome> {
    let file = match spool_file::open(path) {
        Ok(file) => file,
        Err(e) if e.is_not_found() => {
            return Err(ParseError::new("bad_receipt", "receipt file is missing").into());
        }
        Err(e) => return Err(unsafe_file(e)),
    };
    let mut text = String::new();
    file.take(RECEIPT_MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|_| ParseError::new("bad_receipt", "receipt is not UTF-8"))?;
    if text.len() as u64 > RECEIPT_MAX_BYTES {
        return Err(ParseError::new("bad_receipt", "receipt larger than 64 KiB").into());
    }
    Ok(text)
}

fn read_receipt(path: &Path) -> Result<Receipt, Outcome> {
    let text = read_bounded(path)?;
    serde_json::from_str(&text)
        .map_err(|e| ParseError::new("bad_receipt", format!("receipt JSON: {e}")).into())
}

/// A spool entry that is not a file its writer left (link, FIFO, foreign
/// owner) is rejected with the cause; any other I/O failure stays an error.
fn unsafe_file(e: SpoolFileError) -> Outcome {
    match e {
        SpoolFileError::Refused { cause, .. } => {
            ParseError::new("unsafe_file", format!("spool file refused: {cause}")).into()
        }
        SpoolFileError::Io { error, .. } => Outcome::Io(error),
    }
}

enum Outcome {
    Rejected(ParseError),
    Io(io::Error),
}

impl From<ParseError> for Outcome {
    fn from(e: ParseError) -> Self {
        Outcome::Rejected(e)
    }
}

impl From<io::Error> for Outcome {
    fn from(e: io::Error) -> Self {
        Outcome::Io(e)
    }
}
