//! The acquisition receipt written by `station-broker` beside every body.
//! The broker crate carries an identical definition; `receipt_version`
//! guards the pair.

use serde::{Deserialize, Serialize};

use crate::{ParseError, SOURCE_ID_MAX, timefmt};

pub const RECEIPT_VERSION: u32 = 1;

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
    /// The registry entry's `role`, e.g. "advisory discovery" or
    /// "media discovery"; the syndication adapter chooses its output kind
    /// from it.
    pub role: String,
    pub receipt_id: String,
    /// The URL the body was actually read from, after approved redirects.
    pub url: String,
    /// RFC 3339 UTC.
    pub retrieved_at: String,
    pub http_status: u16,
    pub content_type: Option<String>,
    /// Lowercase hex SHA-256 of the body file.
    pub sha256: String,
    pub bytes: u64,
}

#[must_use]
pub fn is_safe_id(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

impl Receipt {
    pub fn validate(&self) -> Result<(), ParseError> {
        let bad = |what: &str| Err(ParseError::new("bad_receipt", what.to_string()));
        if self.receipt_version != RECEIPT_VERSION {
            return bad("unsupported receipt version");
        }
        if !is_safe_id(&self.source_id, SOURCE_ID_MAX) {
            return bad("source id is not a bounded identifier");
        }
        if !is_safe_id(&self.receipt_id, 200) {
            return bad("receipt id is not a bounded identifier");
        }
        if !is_safe_id(&self.adapter, 64) {
            return bad("adapter is not a bounded identifier");
        }
        if self.role.len() > 80 || self.role.chars().any(char::is_control) {
            return bad("role is not bounded text");
        }
        if self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return bad("sha256 is not lowercase hex");
        }
        match timefmt::normalize(&self.retrieved_at) {
            Some(n) if n == self.retrieved_at => Ok(()),
            _ => bad("retrieved_at is not canonical RFC 3339 UTC"),
        }
    }
}
