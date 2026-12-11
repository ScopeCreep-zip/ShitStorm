//! One module per registry `adapter` name.

pub mod cve_baseline;
pub mod cve_release;
pub mod epss;
pub mod gcp;
pub mod gdelt;
pub mod gdelt_gkg;
pub mod github_advisory;
pub mod ioda;
pub mod ioda_entities;
pub mod kev;
pub mod nvd;
pub mod osv;
pub mod radar;
pub mod status_feed;
pub mod statuspage;
pub mod syndication;

use crate::ParseError;

pub(crate) const TITLE_MAX: usize = 300;
pub(crate) const NAME_MAX: usize = 200;
pub(crate) const LONG_TEXT_MAX: usize = 1000;
/// Longest feed summary kept as an excerpt, in bytes (the contract's limit
/// is 4096 characters).
pub(crate) const EXCERPT_MAX: usize = 4096;
/// Most CVE ids one record carries (the contract's array bound).
pub(crate) const CVES_MAX: usize = 128;

/// An inert `https://` locator, or `None`: the contract admits no other
/// scheme.
pub(crate) fn https_url(s: &str) -> Option<String> {
    crate::sanitize::safe_url(s).filter(|u| u.starts_with("https://"))
}

/// Deserialize JSON, refusing NUL bytes and non-UTF-8 input up front.
pub(crate) fn json<'a, T: serde::Deserialize<'a>>(body: &'a [u8]) -> Result<T, ParseError> {
    let text = std::str::from_utf8(body).map_err(|_| ParseError::malformed("body is not UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text).map_err(|e| ParseError::malformed(format!("JSON: {e}")))
}

/// A provider identifier: bounded, ASCII, no separators that could be
/// mistaken for structure.
pub(crate) fn provider_id(s: &str, max: usize, what: &str) -> Result<String, ParseError> {
    let ok = !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'));
    if ok {
        Ok(s.to_string())
    } else {
        Err(ParseError::new(
            "invalid_field",
            format!("{what} is not a bounded identifier"),
        ))
    }
}
