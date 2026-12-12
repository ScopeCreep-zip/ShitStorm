//! Broker-to-parser handoff: `spool/raw/<source_id>/<receipt_id>.body` and
//! `.receipt.json`. Both are written under a `.tmp` name and renamed; the
//! receipt is renamed last, so a visible receipt always has its body.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use station_contracts::observation::ReceiptRecord;

pub const RECEIPT_VERSION: u32 = 1;

/// Mirrors `station_parsers::Receipt`; `receipt_version` guards the pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_field_names,
    reason = "receipt_version and receipt_id are public fields in the spool receipt schema"
)]
pub struct Receipt {
    pub receipt_version: u32,
    pub source_id: String,
    pub adapter: String,
    pub role: String,
    pub receipt_id: String,
    /// Where the body was actually read from. Query strings are dropped for
    /// any origin other than the source's own (CDN URLs carry signed,
    /// expiring parameters).
    pub url: String,
    pub retrieved_at: String,
    pub http_status: u16,
    pub content_type: Option<String>,
    pub sha256: String,
    pub bytes: u64,
}

#[must_use]
pub fn source_dir(state_dir: &Path, source_id: &str) -> PathBuf {
    state_dir.join("spool/raw").join(source_id)
}

/// Unconsumed fetches allowed to wait per source. Beyond this the broker
/// stops fetching that source until the parser catches up, so a stopped
/// parser cannot fill the disk.
pub const BACKLOG_MAX: usize = 8;

/// Create the source's spool directory, drop what an interrupted run left
/// behind (temp files, and bodies whose receipt was never published), and
/// report how many complete fetches are still waiting for the parser.
///
/// The broker holds the state-directory lock and runs one job per source, so
/// nothing else is writing here. The parser removes a receipt before its
/// body and tolerates the body already being gone.
pub fn prepare(state_dir: &Path, source_id: &str) -> io::Result<(PathBuf, usize)> {
    let dir = source_dir(state_dir, source_id);
    fs::create_dir_all(&dir)?;
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(&dir)? {
        if let Some(name) = entry?.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    let mut waiting = 0;
    for name in &names {
        if name.as_bytes().ends_with(b".tmp") {
            let _ = fs::remove_file(dir.join(name));
        } else if let Some(stem) = name.strip_suffix(".body") {
            if !names.contains(&format!("{stem}.receipt.json")) {
                let _ = fs::remove_file(dir.join(name));
            }
        } else if name.ends_with(".receipt.json") {
            waiting += 1;
        }
    }
    Ok((dir, waiting))
}

#[must_use]
pub fn receipt_id(source_id: &str, compact_time: &str, sha256: &str) -> String {
    format!(
        "{source_id}-{compact_time}-{}",
        &sha256[..16.min(sha256.len())]
    )
}

/// Move a fully written temp body into place and publish its receipt.
pub fn commit(dir: &Path, tmp_body: &Path, receipt: &Receipt) -> io::Result<()> {
    let body = dir.join(format!("{}.body", receipt.receipt_id));
    let receipt_path = dir.join(format!("{}.receipt.json", receipt.receipt_id));
    let receipt_tmp = dir.join(format!("{}.receipt.json.tmp", receipt.receipt_id));
    fs::rename(tmp_body, &body)?;
    let mut f = File::create(&receipt_tmp)?;
    serde_json::to_writer_pretty(&mut f, receipt).map_err(io::Error::from)?;
    f.write_all(b"\n")?;
    f.sync_all()?;
    fs::rename(&receipt_tmp, &receipt_path)?;
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

pub const CHECK_SUFFIX: &str = ".check.json";

/// Unconsumed check records that may wait per source. A stopped parser
/// means nobody downstream can use a newer one, so the broker stops writing
/// them rather than fill the directory.
pub const CHECK_BACKLOG_MAX: usize = 8;

/// Publish a check record (a 304 or an unchanged body) for the parser to
/// pass on, unless [`CHECK_BACKLOG_MAX`] are already waiting. Returns
/// whether it was written.
pub fn write_check(dir: &Path, record: &ReceiptRecord) -> io::Result<bool> {
    let mut waiting = 0;
    for entry in fs::read_dir(dir)? {
        if entry?
            .file_name()
            .to_str()
            .is_some_and(|n| n.ends_with(CHECK_SUFFIX))
        {
            waiting += 1;
        }
    }
    if waiting >= CHECK_BACKLOG_MAX {
        return Ok(false);
    }
    let path = dir.join(format!("{}{CHECK_SUFFIX}", record.receipt_id));
    let tmp = dir.join(format!("{}{CHECK_SUFFIX}.tmp", record.receipt_id));
    let mut f = File::create(&tmp)?;
    serde_json::to_writer(&mut f, record).map_err(io::Error::from)?;
    f.write_all(b"\n")?;
    f.sync_all()?;
    fs::rename(&tmp, &path)?;
    Ok(true)
}
