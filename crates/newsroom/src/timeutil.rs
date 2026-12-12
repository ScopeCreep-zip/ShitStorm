//! UTC time helpers. All stored times are seconds since the Unix epoch;
//! day-precision facts are days since the epoch (UTC calendar days).

use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime};

pub const MINUTE: i64 = 60;
pub const HOUR: i64 = 3600;
pub const DAY: i64 = 86_400;

/// Julian day number of 1970-01-01.
const EPOCH_JULIAN_DAY: i64 = 2_440_588;

/// Parse an RFC 3339 timestamp into Unix seconds.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    OffsetDateTime::parse(s, &Rfc3339)
        .ok()
        .map(time::OffsetDateTime::unix_timestamp)
}

/// Parse a strict `YYYY-MM-DD` date into days since the Unix epoch.
pub fn parse_date(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = &s[r];
        if part.bytes().all(|c| c.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let year = i32::try_from(digits(0..4)?).ok()?;
    let month = Month::try_from(u8::try_from(digits(5..7)?).ok()?).ok()?;
    let day = u8::try_from(digits(8..10)?).ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    Some(i64::from(date.to_julian_day()) - EPOCH_JULIAN_DAY)
}

/// The UTC calendar day (days since the epoch) containing `unix`.
pub fn day_of(unix: i64) -> i64 {
    unix.div_euclid(DAY)
}

/// Format days since the epoch as `YYYY-MM-DD`.
pub fn format_day(day: i64) -> String {
    let julian = day + EPOCH_JULIAN_DAY;
    let day = i32::try_from(julian)
        .ok()
        .and_then(|day| Date::from_julian_day(day).ok());
    match day {
        Some(d) => format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day()),
        None => String::from("0000-00-00"),
    }
}

/// Year and month of days since the epoch.
pub fn year_month(day: i64) -> Option<(i32, u8)> {
    let date = Date::from_julian_day(i32::try_from(day + EPOCH_JULIAN_DAY).ok()?).ok()?;
    Some((date.year(), u8::from(date.month())))
}

/// Days since the epoch of the first day of `month` (1-12) in `year`.
pub fn month_start(year: i32, month: u8) -> Option<i64> {
    let date = Date::from_calendar_date(year, Month::try_from(month).ok()?, 1).ok()?;
    Some(i64::from(date.to_julian_day()) - EPOCH_JULIAN_DAY)
}

/// Format Unix seconds as an RFC 3339 UTC timestamp.
pub fn format_rfc3339(unix: i64) -> String {
    OffsetDateTime::from_unix_timestamp(unix)
        .ok()
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_else(|| String::from("1970-01-01T00:00:00Z"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        assert_eq!(
            parse_date("2026-12-09").map(format_day).as_deref(),
            Some("2026-12-09")
        );
        assert_eq!(parse_date("2026-02-30"), None);
        assert_eq!(parse_date("2026-2-3"), None);
        assert_eq!(parse_rfc3339("1970-01-02T00:00:00Z"), Some(DAY));
        assert_eq!(parse_rfc3339("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(format_rfc3339(DAY), "1970-01-02T00:00:00Z");
        assert_eq!(day_of(-1), -1);
    }
}
