//! Calendar arithmetic on Unix seconds. Every time the station states is
//! UTC and labelled as such, except the on-air clock, which shows the
//! configured zone (04 "Static clock from UTC wall clock converted to
//! configured timezone") through `Zone`. Media timing never uses either.

/// The configured on-air time zone, from the bundled IANA database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    tz: jiff::tz::TimeZone,
}

impl Zone {
    /// The zone named in `config/station.json`. An unknown name is an
    /// error; it is never shown as UTC.
    pub fn named(name: &str) -> Result<Self, String> {
        jiff::tz::TimeZone::get(name)
            .map(|tz| Self { tz })
            .map_err(|err| format!("timezone `{name}`: {err}"))
    }

    /// Local wall-clock seconds (to format with the UTC helpers here) and
    /// the zone abbreviation in force at `unix`, such as `EST` or `CET`.
    #[must_use]
    pub fn local(&self, unix: i64) -> (i64, String) {
        match jiff::Timestamp::from_second(unix) {
            Ok(ts) => {
                let info = self.tz.to_offset_info(ts);
                (
                    unix + i64::from(info.offset().seconds()),
                    info.abbreviation().to_string(),
                )
            }
            // Outside jiff's range (beyond year 9999): no rule applies.
            Err(_) => (unix, "UTC".to_string()),
        }
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Proleptic Gregorian (year, month 1..=12, day 1..=31) of a Unix time.
#[must_use]
pub fn ymd(unix: i64) -> (i64, u32, u32) {
    let days = unix.div_euclid(86_400);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The civil-from-days calculation yields a day of month in 1 through 31"
    )]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The civil-from-days calculation yields a month in 1 through 12"
    )]
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// (hour, minute, second) of the UTC day.
#[must_use]
pub fn hms(unix: i64) -> (u32, u32, u32) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Euclidean remainder gives seconds since midnight in 0 through 86399"
    )]
    let s = unix.rem_euclid(86_400) as u32;
    (s / 3600, s / 60 % 60, s % 60)
}

/// `YYYY-MM-DD`, comparable as a string with other ISO dates.
#[must_use]
pub fn iso_date(unix: i64) -> String {
    let (y, m, d) = ymd(unix);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `14:05 UTC`
#[must_use]
pub fn clock_hm(unix: i64) -> String {
    let (h, m, _) = hms(unix);
    format!("{h:02}:{m:02} UTC")
}

/// `14:05:09`
#[must_use]
pub fn clock_hms(unix: i64) -> String {
    let (h, m, s) = hms(unix);
    format!("{h:02}:{m:02}:{s:02}")
}

/// `2 Jan 2099`
#[must_use]
pub fn day_month_year(unix: i64) -> String {
    let (y, m, d) = ymd(unix);
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}

/// `9 Dec` from `2026-12-09`, as the text pages date things; `None` for a
/// malformed date.
#[must_use]
pub fn day_month(iso: &str) -> Option<String> {
    let (_, m, d) = ymd(iso_day(iso)? * 86_400);
    Some(format!("{d} {}", MONTHS[(m - 1) as usize]))
}

/// `14:05 UTC 2 Jan`
#[must_use]
pub fn stamp(unix: i64) -> String {
    let (_, m, d) = ymd(unix);
    format!("{} {d} {}", clock_hm(unix), MONTHS[(m - 1) as usize])
}

/// `December 12, 2026` from `2026-12-12`; the input unchanged if malformed.
#[must_use]
pub fn long_date(iso: &str) -> String {
    const FULL: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    if !is_iso_date(iso) {
        return iso.to_string();
    }
    let month: usize = iso[5..7].parse().unwrap_or(0);
    let day: u32 = iso[8..10].parse().unwrap_or(0);
    match FULL.get(month.wrapping_sub(1)) {
        Some(name) if (1..=31).contains(&day) => format!("{name} {day}, {}", &iso[..4]),
        _ => iso.to_string(),
    }
}

/// Days since 1970-01-01 of a valid `YYYY-MM-DD` date; `None` otherwise.
#[must_use]
pub fn iso_day(text: &str) -> Option<i64> {
    if !is_iso_date(text) {
        return None;
    }
    let year: i64 = text[..4].parse().ok()?;
    let month: i64 = text[5..7].parse().ok()?;
    let day: i64 = text[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    // Howard Hinnant's days-from-civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    // Reject day numbers past the month's end by the round trip.
    (iso_date(days * 86_400) == text).then_some(days)
}

/// True for a well-formed `YYYY-MM-DD` string.
#[must_use]
pub fn is_iso_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_matches_known_dates() {
        assert_eq!(ymd(0), (1970, 1, 1));
        assert_eq!(ymd(951_782_400), (2000, 2, 29));
        assert_eq!(ymd(4_070_908_800), (2099, 1, 1));
        assert_eq!(ymd(4_102_444_799), (2099, 12, 31));
        assert_eq!(ymd(-1), (1969, 12, 31));
        assert_eq!(iso_date(4_070_908_800 + 86_400), "2099-01-02");
        assert_eq!(
            clock_hm(4_070_908_800 + 14 * 3600 + 5 * 60 + 9),
            "14:05 UTC"
        );
        assert_eq!(stamp(4_070_908_800 + 3600), "01:00 UTC 1 Jan");
        assert!(is_iso_date("2099-01-23"));
        assert!(!is_iso_date("2099-1-23"));
        assert!(!is_iso_date("soon"));
        assert_eq!(iso_day("1970-01-01"), Some(0));
        assert_eq!(iso_day("2099-01-02"), Some(4_070_908_800 / 86_400 + 1));
        assert_eq!(iso_day("2000-02-29"), Some(951_782_400 / 86_400));
        assert_eq!(iso_day("2099-02-29"), None);
        assert_eq!(iso_day("2099-13-01"), None);
    }
}

#[cfg(test)]
mod zone_tests {
    use super::*;

    #[test]
    fn configured_zone_converts_with_daylight_saving_and_its_abbreviation() {
        let utc = Zone::named("UTC").unwrap();
        assert_eq!(utc.local(1_000), (1_000, "UTC".to_string()));
        let new_york = Zone::named("America/New_York").unwrap();
        // 2026-01-15 17:00 UTC is 12:00 EST; 2026-07-15 16:00 UTC is 12:00 EDT.
        let (winter, abbreviation) = new_york.local(1_768_496_400);
        assert_eq!(
            (clock_hms(winter), abbreviation.as_str()),
            ("12:00:00".into(), "EST")
        );
        let (summer, abbreviation) = new_york.local(1_784_131_200);
        assert_eq!(
            (clock_hms(summer), abbreviation.as_str()),
            ("12:00:00".into(), "EDT")
        );
        assert!(Zone::named("Mars/Olympus_Mons").is_err());
    }
}
