//! RFC 3339 UTC timestamps for receipts and cursors, and `Retry-After`.

use std::time::Duration;

use time::format_description::well_known::{Rfc2822, Rfc3339};
use time::{OffsetDateTime, UtcOffset};

#[must_use]
pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

/// `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn rfc3339(t: OffsetDateTime) -> String {
    let t = t.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// `YYYYMMDDTHHMMSSZ`, for file names.
#[must_use]
pub fn compact(t: OffsetDateTime) -> String {
    let t = t.to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

#[must_use]
pub fn parse_rfc3339(s: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(s, &Rfc3339).ok()
}

/// `Retry-After`: delay-seconds or an HTTP-date. `None` if unreadable or in
/// the past.
pub fn retry_after(value: &str, now: OffsetDateTime) -> Option<Duration> {
    let v = value.trim();
    if v.is_empty() || v.len() > 64 {
        return None;
    }
    if v.bytes().all(|b| b.is_ascii_digit()) {
        return v.parse::<u64>().ok().map(Duration::from_secs);
    }
    let normalised = match v.strip_suffix(" GMT") {
        Some(head) => format!("{head} +0000"),
        None => v.to_string(),
    };
    let when = OffsetDateTime::parse(&normalised, &Rfc2822).ok()?;
    let seconds = u64::try_from((when - now).whole_seconds()).ok()?;
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_round_trip() {
        let t = parse_rfc3339("2026-12-09T17:20:06.5+01:00").unwrap();
        assert_eq!(rfc3339(t), "2026-12-09T16:20:06Z");
        assert_eq!(compact(t), "20261209T162006Z");
        assert_eq!(
            parse_rfc3339(&rfc3339(t)).unwrap().unix_timestamp(),
            t.unix_timestamp()
        );
    }

    #[test]
    fn retry_after_forms() {
        let now = parse_rfc3339("2026-12-09T12:00:00Z").unwrap();
        assert_eq!(retry_after("120", now), Some(Duration::from_secs(120)));
        assert_eq!(retry_after(" 0 ", now), Some(Duration::ZERO));
        assert_eq!(
            retry_after("Wed, 09 Dec 2026 12:05:00 GMT", now),
            Some(Duration::from_secs(300))
        );
        assert_eq!(retry_after("Wed, 09 Dec 2026 11:00:00 GMT", now), None);
        assert_eq!(retry_after("soon", now), None);
        assert_eq!(retry_after("-5", now), None);
        assert_eq!(retry_after("1.5", now), None);
    }
}
