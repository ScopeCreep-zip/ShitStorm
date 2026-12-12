//! Receipt records and acknowledgements the parser writes beside its output.
//!
//! * `spool/observations/<receipt_id>.receipt.json`: a [`ReceiptRecord`] for
//!   every accepted body and every broker check, carrying the parser version,
//!   so the newsroom can store the receipt and a source's last successful
//!   check even when a fetch yields no observations.
//! * `spool/acks/<source_id>/<receipt_id>.accepted` or `.rejected`: empty
//!   markers the broker reads before it promotes a fetch's validators.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use station_contracts::observation::{CheckOutcome, RECEIPT_RECORD_VERSION, ReceiptRecord};

use crate::receipt::is_safe_id;
use crate::{PARSER_VERSION, ParseError, Receipt, SOURCE_ID_MAX, timefmt};

pub const RECORD_SUFFIX: &str = ".receipt.json";
pub const CHECK_SUFFIX: &str = ".check.json";
/// Acknowledgements kept per source. The broker waits on at most one fetch
/// per source at a time, so this only bounds the directory.
pub const ACK_KEEP: usize = 32;

/// The record for a body the parser accepted.
#[must_use]
pub fn accepted(receipt: &Receipt, observations: u64) -> ReceiptRecord {
    ReceiptRecord {
        record_version: RECEIPT_RECORD_VERSION,
        source_id: receipt.source_id.clone(),
        receipt_id: receipt.receipt_id.clone(),
        retrieved_at: receipt.retrieved_at.clone(),
        outcome: CheckOutcome::Fetched,
        http_status: receipt.http_status,
        sha256: Some(receipt.sha256.clone()),
        observations: Some(observations),
        parser_version: Some(PARSER_VERSION.to_string()),
        locator: station_contracts::locator::public_locator(&receipt.url),
    }
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Validate a broker check file found at `spool/raw/<source_id>/<stem>.check.json`
/// and return the record to pass on.
pub fn check(text: &str, source_id: &str, stem: &str) -> Result<ReceiptRecord, ParseError> {
    let bad = |what: &str| ParseError::new("bad_check", what.to_string());
    let record: ReceiptRecord =
        serde_json::from_str(text).map_err(|e| bad(&format!("check JSON: {e}")))?;
    if record.record_version != RECEIPT_RECORD_VERSION {
        return Err(bad("unsupported record version"));
    }
    if record.source_id != source_id || record.receipt_id != stem {
        return Err(bad("check does not match its location in the spool"));
    }
    if !is_safe_id(&record.source_id, SOURCE_ID_MAX) || !is_safe_id(&record.receipt_id, 200) {
        return Err(bad("identifier is not bounded"));
    }
    if record.outcome == CheckOutcome::Fetched {
        return Err(bad("a check cannot report a fetched body"));
    }
    if record.observations.is_some() || record.parser_version.is_some() {
        return Err(bad("the broker's copy carries no parser fields"));
    }
    if record.sha256.as_deref().is_some_and(|s| !is_sha256(s)) {
        return Err(bad("sha256 is not lowercase hex"));
    }
    match timefmt::normalize(&record.retrieved_at) {
        Some(n) if n == record.retrieved_at => {}
        _ => return Err(bad("retrieved_at is not canonical RFC 3339 UTC")),
    }
    Ok(ReceiptRecord {
        observations: Some(0),
        parser_version: Some(PARSER_VERSION.to_string()),
        ..record
    })
}

/// Write JSON to `<path>.tmp`, sync, rename.
pub fn write_json(path: &Path, record: &ReceiptRecord) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    let mut f = File::create(tmp)?;
    serde_json::to_writer(&mut f, record).map_err(io::Error::from)?;
    f.write_all(b"\n")?;
    f.sync_all()?;
    fs::rename(tmp, path)
}

/// Mark a receipt accepted or rejected for the broker, then keep only the
/// newest [`ACK_KEEP`] markers for the source (receipt ids sort by time).
pub fn acknowledge(acks: &Path, source_id: &str, stem: &str, accepted: bool) -> io::Result<()> {
    let dir = acks.join(source_id);
    fs::create_dir_all(&dir)?;
    let (keep, drop) = if accepted {
        ("accepted", "rejected")
    } else {
        ("rejected", "accepted")
    };
    match fs::remove_file(dir.join(format!("{stem}.{drop}"))) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    File::create(dir.join(format!("{stem}.{keep}")))?.sync_all()?;
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&dir)? {
        if let Some(name) = entry?.file_name().to_str()
            && (name.ends_with(".accepted") || name.ends_with(".rejected"))
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    let excess = names.len().saturating_sub(ACK_KEEP);
    for name in &names[..excess] {
        match fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
