//! Validators wait for the parser (02 "Acquisition contracts": cursors
//! advance only after success; "Verification": a malformed body cannot
//! advance the cursor).
//!
//! A spooled fetch's `ETag`, `Last-Modified` and digest are held in
//! [`Cursor::pending`]. The parser marks each receipt
//! `spool/acks/<source_id>/<receipt_id>.accepted` or `.rejected`; on the
//! next poll the broker promotes accepted validators, and drops rejected
//! ones together with the committed validators so the body is fetched in
//! full again.

use std::path::{Path, PathBuf};

use station_contracts::observation::{CheckOutcome, RECEIPT_RECORD_VERSION, ReceiptRecord};
use time::OffsetDateTime;

use crate::config::Source;
use crate::cursor::{Cursor, Pending};
use crate::timeutil;

#[must_use]
pub fn ack_dir(state_dir: &Path, source_id: &str) -> PathBuf {
    state_dir.join("spool/acks").join(source_id)
}

/// What the parser said about the pending receipt, if anything yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Rejected,
    Waiting,
}

/// Apply the parser's verdict on `cursor.pending` to the cursor.
pub fn settle(state_dir: &Path, source_id: &str, cursor: &mut Cursor) -> Verdict {
    let Some(pending) = cursor.pending.take() else {
        return Verdict::Waiting;
    };
    let dir = ack_dir(state_dir, source_id);
    if dir
        .join(format!("{}.accepted", pending.receipt_id))
        .is_file()
    {
        cursor.etag = pending.etag;
        cursor.last_modified = pending.last_modified;
        cursor.last_sha256 = Some(pending.sha256);
        Verdict::Accepted
    } else if dir
        .join(format!("{}.rejected", pending.receipt_id))
        .is_file()
    {
        cursor.etag = None;
        cursor.last_modified = None;
        cursor.last_sha256 = None;
        Verdict::Rejected
    } else {
        cursor.pending = Some(pending);
        Verdict::Waiting
    }
}

/// True when `sha256` is the accepted body or the one awaiting a verdict.
#[must_use]
pub fn already_spooled(cursor: &Cursor, sha256: &str) -> bool {
    cursor.last_sha256.as_deref() == Some(sha256)
        || cursor.pending.as_ref().is_some_and(|p| p.sha256 == sha256)
}

/// Record the validators a 200 with known bytes carried: on the accepted
/// body they are committed, on the pending one they keep waiting with it.
pub fn refresh(
    cursor: &mut Cursor,
    sha256: &str,
    etag: Option<String>,
    last_modified: Option<String>,
) {
    match &mut cursor.pending {
        Some(p) if p.sha256 == sha256 => {
            p.etag = etag;
            p.last_modified = last_modified;
        }
        _ => {
            cursor.etag = etag;
            cursor.last_modified = last_modified;
        }
    }
}

/// Hold a newly spooled body's validators. A newer body replaces an older
/// pending one: only the newest can become the cursor.
pub fn hold(
    cursor: &mut Cursor,
    receipt_id: &str,
    sha256: &str,
    etag: Option<String>,
    last_modified: Option<String>,
) {
    cursor.pending = Some(Pending {
        receipt_id: receipt_id.to_string(),
        sha256: sha256.to_string(),
        etag,
        last_modified,
    });
}

/// The broker's copy of a check record for a fetch that spooled no body.
#[must_use]
pub fn check_record(
    source: &Source,
    endpoint: &str,
    retrieved: OffsetDateTime,
    outcome: CheckOutcome,
    sha256: Option<&str>,
) -> ReceiptRecord {
    let (http_status, label) = match outcome {
        CheckOutcome::NotModified => (304, "notmodified"),
        CheckOutcome::Unchanged => (200, "unchanged"),
        CheckOutcome::Fetched => (200, "fetched"),
    };
    let source_id = &source.id;
    ReceiptRecord {
        record_version: RECEIPT_RECORD_VERSION,
        source_id: source_id.clone(),
        receipt_id: format!(
            "{source_id}-{}-{label}{endpoint}",
            timeutil::compact(retrieved)
        ),
        retrieved_at: timeutil::rfc3339(retrieved),
        outcome,
        http_status,
        sha256: sha256.map(str::to_string),
        observations: None,
        parser_version: None,
        locator: station_contracts::locator::public_locator(&source.url),
    }
}
