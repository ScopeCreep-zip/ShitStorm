//! Timestamp handling. Provider timestamps are normalised to
//! `YYYY-MM-DDTHH:MM:SSZ`; anything unparseable becomes `None`, never a guess.

use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

const INPUT_MAX: usize = 64;

#[must_use]
pub fn format_utc(t: OffsetDateTime) -> String {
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

/// Parse RFC 3339, W3C date-time without seconds, or RFC 2822 / RFC 822.
#[must_use]
pub fn parse(input: &str) -> Option<OffsetDateTime> {
    let s = input.trim();
    if s.is_empty() || s.len() > INPUT_MAX || !s.is_ascii() {
        return None;
    }
    let parsed = OffsetDateTime::parse(s, &Rfc3339)
        .ok()
        .or_else(|| w3c_without_seconds(s))
        .or_else(|| rfc822(s))?;
    (1970..=9999).contains(&parsed.year()).then_some(parsed)
}

pub fn normalize(input: &str) -> Option<String> {
    parse(input).map(format_utc)
}

pub fn normalize_opt(input: Option<&str>) -> Option<String> {
    input.and_then(normalize)
}

/// `2026-12-09T15:00+09:00` (W3CDTF minute precision, used by RDF feeds).
fn w3c_without_seconds(s: &str) -> Option<OffsetDateTime> {
    let b = s.as_bytes();
    if b.len() < 17 || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    if !matches!(b[16], b'Z' | b'+' | b'-') {
        return None;
    }
    let fixed = format!("{}:00{}", &s[..16], &s[16..]);
    OffsetDateTime::parse(&fixed, &Rfc3339).ok()
}

/// RFC 822 / RFC 2822 dates as feeds actually write them:
/// `[Wed, ]09 Dec 2026 17:20[:06] +0000`, two-digit years, and the zone names
/// RFC 822 defines, plus CET and CEST. An unrecognised zone is refused, not
/// assumed to be UTC.
fn rfc822(s: &str) -> Option<OffsetDateTime> {
    let s = match s.split_once(',') {
        Some((day, rest)) if day.len() == 3 && day.bytes().all(|b| b.is_ascii_alphabetic()) => rest,
        Some(_) => return None,
        None => s,
    };
    let mut parts = s.split_ascii_whitespace();
    let (day, month, year, clock, zone) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() {
        return None;
    }
    fn digits<T: std::str::FromStr>(t: &str, min: usize, max: usize) -> Option<T> {
        ((min..=max).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()))
            .then(|| t.parse().ok())
            .flatten()
    }
    let month = match month.to_ascii_lowercase().as_str() {
        "jan" => Month::January,
        "feb" => Month::February,
        "mar" => Month::March,
        "apr" => Month::April,
        "may" => Month::May,
        "jun" => Month::June,
        "jul" => Month::July,
        "aug" => Month::August,
        "sep" => Month::September,
        "oct" => Month::October,
        "nov" => Month::November,
        "dec" => Month::December,
        _ => return None,
    };
    let year = match year.len() {
        4 => digits(year, 4, 4)?,
        // RFC 2822 section 4.3: 00-49 are 2000-2049, 50-99 are 1950-1999.
        2 => {
            let y: i32 = digits(year, 2, 2)?;
            if y < 50 { 2000 + y } else { 1900 + y }
        }
        _ => return None,
    };
    let date = Date::from_calendar_date(year, month, digits(day, 1, 2)?).ok()?;
    let mut hms = clock.split(':');
    let (h, m) = (digits(hms.next()?, 2, 2)?, digits(hms.next()?, 2, 2)?);
    let sec = match hms.next() {
        Some(t) => digits(t, 2, 2)?,
        None => 0,
    };
    if hms.next().is_some() {
        return None;
    }
    let time = Time::from_hms(h, m, sec).ok()?;
    let offset_minutes: i32 = match zone {
        "GMT" | "UT" | "UTC" | "Z" => 0,
        "EST" | "CDT" => -5 * 60,
        "EDT" => -4 * 60,
        "CST" | "MDT" => -6 * 60,
        "MST" | "PDT" => -7 * 60,
        "PST" => -8 * 60,
        // Not RFC 822 names, but unambiguous and written by CERT-EU.
        "CET" => 60,
        "CEST" => 2 * 60,
        z if z.len() == 5 && (z.starts_with('+') || z.starts_with('-')) => {
            let (hh, mm): (i32, i32) = (digits(&z[1..3], 2, 2)?, digits(&z[3..5], 2, 2)?);
            if hh > 14 || mm > 59 {
                return None;
            }
            let total = hh * 60 + mm;
            if z.starts_with('-') { -total } else { total }
        }
        _ => return None,
    };
    let offset = UtcOffset::from_whole_seconds(offset_minutes * 60).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_offset(offset))
}

/// `YYYY-MM-DD`, a real calendar date.
#[must_use]
pub fn is_date(s: &str) -> bool {
    parse_date(s).is_some()
}

#[must_use]
pub fn parse_date(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = date_digits(&s[0..4])?;
    let month = Month::try_from(date_digits::<u8>(&s[5..7])?).ok()?;
    let day = date_digits(&s[8..10])?;
    Date::from_calendar_date(year, month, day).ok()
}

fn date_digits<T: std::str::FromStr>(part: &str) -> Option<T> {
    part.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| part.parse().ok())
        .flatten()
}

/// GDELT's compact form `YYYYMMDDTHHMMSSZ`.
#[must_use]
pub fn parse_compact(s: &str) -> Option<OffsetDateTime> {
    let bytes = s.as_bytes();
    if bytes.len() != 16 || bytes[8] != b'T' || bytes[15] != b'Z' {
        return None;
    }
    let date = Date::from_calendar_date(
        date_digits(&s[0..4])?,
        Month::try_from(date_digits::<u8>(&s[4..6])?).ok()?,
        date_digits(&s[6..8])?,
    )
    .ok()?;
    let time = Time::from_hms(
        date_digits(&s[9..11])?,
        date_digits(&s[11..13])?,
        date_digits(&s[13..15])?,
    )
    .ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_common_forms() {
        assert_eq!(
            normalize("2026-12-09T17:20:06.000Z").as_deref(),
            Some("2026-12-09T17:20:06Z")
        );
        assert_eq!(
            normalize("2026-12-09T09:20:06-08:00").as_deref(),
            Some("2026-12-09T17:20:06Z")
        );
        assert_eq!(
            normalize("2026-12-09T15:00+09:00").as_deref(),
            Some("2026-12-09T06:00:00Z")
        );
        assert_eq!(
            normalize("Wed, 09 Dec 2026 17:20:06 GMT").as_deref(),
            Some("2026-12-09T17:20:06Z")
        );
        assert_eq!(
            normalize("Wed, 09 Dec 2026 17:20:06 +0100").as_deref(),
            Some("2026-12-09T16:20:06Z")
        );
        assert_eq!(
            normalize("09 Dec 2026 17:20:06 UT").as_deref(),
            Some("2026-12-09T17:20:06Z")
        );
        assert_eq!(
            normalize("Tue, 08 Dec 26 12:00:00 +0000").as_deref(),
            Some("2026-12-08T12:00:00Z")
        );
        assert_eq!(
            normalize("Wed, 09 Dec 2026 12:00:00 EST").as_deref(),
            Some("2026-12-09T17:00:00Z")
        );
        assert_eq!(
            normalize("Wed, 9 Dec 2026 12:00 GMT").as_deref(),
            Some("2026-12-09T12:00:00Z")
        );
        // CERT-EU's advisory feed.
        assert_eq!(
            normalize("Wed, 09 Dec 2026 10:16:02 CET").as_deref(),
            Some("2026-12-09T09:16:02Z")
        );
        assert_eq!(
            normalize("Wed, 01 Jul 2026 10:00:00 CEST").as_deref(),
            Some("2026-07-01T08:00:00Z")
        );
    }

    #[test]
    fn refuses_rather_than_guesses() {
        for bad in [
            "",
            "yesterday",
            "Wed, 09 Dec 2026 12:00:00 XYZ",
            "Wed, 32 Dec 2026 12:00:00 GMT",
            "09 Dec 2026 25:00:00 GMT",
            "2026-13-01T00:00:00Z",
            "2026-12-09",
            "0001-01-01T00:00:00Z",
            // Ubuntu notices.json `published`: no zone, so no instant.
            "2026-12-10T03:46:37.068801",
            "١٢",
        ] {
            assert_eq!(normalize(bad), None, "{bad}");
        }
    }

    #[test]
    fn dates_and_compact() {
        assert!(is_date("2026-02-28"));
        assert!(!is_date("2026-02-30"));
        assert!(!is_date("2026-2-3"));
        assert_eq!(
            parse_compact("20261208T001500Z").map(format_utc).as_deref(),
            Some("2026-12-08T00:15:00Z")
        );
        assert_eq!(parse_compact("20261308T001500Z"), None);
    }
}
