//! Slot values: validation of free text and the dedicated spoken formatters
//! for identifiers, numbers, percentages and dates (en-US).

/// A slot value in its two forms. The caption never receives the spoken form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub display: String,
    pub spoken: String,
}

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

#[expect(
    clippy::cast_possible_truncation,
    reason = "The ones-table index is less than 20 and the tens-table index is less than 10"
)]
fn below_hundred(n: u64) -> String {
    if n < 20 {
        ONES[n as usize].to_string()
    } else if n.is_multiple_of(10) {
        TENS[(n / 10) as usize].to_string()
    } else {
        format!("{}-{}", TENS[(n / 10) as usize], ONES[(n % 10) as usize])
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The hundreds-table index is a single digit because the input is below 1000"
)]
fn below_thousand(n: u64) -> String {
    match (n / 100, n % 100) {
        (0, r) => below_hundred(r),
        (h, 0) => format!("{} hundred", ONES[h as usize]),
        (h, r) => format!("{} hundred {}", ONES[h as usize], below_hundred(r)),
    }
}

/// Cardinal number in words ("one thousand two hundred thirty-four").
#[must_use]
pub fn number_words(n: u64) -> String {
    if n == 0 {
        return "zero".into();
    }
    const SCALES: [(u64, &str); 6] = [
        (1_000_000_000_000_000_000, "quintillion"),
        (1_000_000_000_000_000, "quadrillion"),
        (1_000_000_000_000, "trillion"),
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1_000, "thousand"),
    ];
    let mut parts = Vec::new();
    let mut rest = n;
    for (scale, name) in SCALES {
        if rest >= scale {
            parts.push(format!("{} {name}", below_thousand(rest / scale)));
            rest %= scale;
        }
    }
    if rest > 0 {
        parts.push(below_thousand(rest));
    }
    parts.join(" ")
}

/// Day-of-month ordinal ("second", "twenty-first").
#[must_use]
pub fn ordinal_words(n: u32) -> Option<String> {
    const FIRST: [&str; 20] = [
        "",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    Some(match n {
        1..=19 => FIRST[n as usize].to_string(),
        20 => "twentieth".into(),
        21..=29 => format!("twenty-{}", FIRST[(n - 20) as usize]),
        30 => "thirtieth".into(),
        31 => "thirty-first".into(),
        _ => return None,
    })
}

/// A calendar year as it is read aloud ("twenty twenty-six").
#[must_use]
pub fn year_words(y: u32) -> String {
    let (hi, lo) = (y / 100, y % 100);
    match y {
        1100..=1999 | 2010..=2099 => match lo {
            0 => format!("{} hundred", below_hundred(u64::from(hi))),
            1..=9 => format!("{} oh {}", below_hundred(u64::from(hi)), ONES[lo as usize]),
            _ => format!(
                "{} {}",
                below_hundred(u64::from(hi)),
                below_hundred(u64::from(lo))
            ),
        },
        _ => number_words(u64::from(y)),
    }
}

fn digits_spoken(digits: &str) -> String {
    digits
        .bytes()
        .map(|b| ONES[(b - b'0') as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse `CVE-YYYY-NNNN…` (four to ten sequence digits). Returns the year
/// and the sequence digits.
#[must_use]
pub fn parse_cve(id: &str) -> Option<(u32, &str)> {
    let rest = id.strip_prefix("CVE-")?;
    let (year, seq) = rest.split_once('-')?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !(4..=10).contains(&seq.len()) || !seq.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y: u32 = year.parse().ok()?;
    (1999..=2099).contains(&y).then_some((y, seq))
}

/// The one spoken rule for CVE identifiers: the letters, the year read as a
/// year, a pause, then every sequence digit on its own.
/// `CVE-2026-12345` -> "C V E twenty twenty-six, one two three four five".
#[must_use]
pub fn cve_spoken(id: &str) -> Option<String> {
    let (year, seq) = parse_cve(id)?;
    Some(format!(
        "C V E {}, {}",
        year_words(year),
        digits_spoken(seq)
    ))
}

#[must_use]
pub fn cve(id: &str) -> Option<Slot> {
    Some(Slot {
        display: id.to_string(),
        spoken: cve_spoken(id)?,
    })
}

#[must_use]
pub fn count(n: u64) -> Slot {
    Slot {
        display: n.to_string(),
        spoken: number_words(n),
    }
}

/// A non-negative decimal already rendered as digits ("3.2", "0.05", "10").
fn decimal_spoken(text: &str) -> Option<String> {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let whole: u64 = int.parse().ok()?;
    if frac.is_empty() {
        Some(number_words(whole))
    } else if frac.bytes().all(|b| b.is_ascii_digit()) {
        Some(format!(
            "{} point {}",
            number_words(whole),
            digits_spoken(frac)
        ))
    } else {
        None
    }
}

fn decimal(value: f64, places: usize) -> Option<Slot> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let mut display = format!("{value:.places$}");
    if display.contains('.') {
        display = display
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }
    let spoken = decimal_spoken(&display)?;
    Some(Slot { display, spoken })
}

/// A probability or share in 0.0..=1.0 as a percentage figure (the template
/// supplies the word "percent"): one decimal place, two below one percent.
/// 0.032 -> "3.2" / "three point two".
#[must_use]
pub fn percent(fraction: f64) -> Option<Slot> {
    if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
        return None;
    }
    let pct = fraction * 100.0;
    decimal(pct, if pct < 0.995 { 2 } else { 1 })
}

/// A CVSS-style score in 0.0..=10.0 with one decimal place.
#[must_use]
pub fn score(value: f64) -> Option<Slot> {
    if !value.is_finite() || !(0.0..=10.0).contains(&value) {
        return None;
    }
    decimal(value, 1)
}

/// A release version made of dot-separated numbers ("2.31.0"), read number
/// by number ("two point thirty-one point zero"). Anything else (suffixes,
/// letters, ranges) is not spoken.
#[must_use]
pub fn version(text: &str) -> Option<Slot> {
    let parts: Vec<&str> = text.split('.').collect();
    if text.len() > 24
        || parts.len() > 4
        || parts
            .iter()
            .any(|p| p.is_empty() || p.len() > 6 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let words: Vec<String> = parts
        .iter()
        .map(|p| p.parse().map(number_words))
        .collect::<Result<_, _>>()
        .ok()?;
    Some(Slot {
        display: text.to_string(),
        spoken: words.join(" point "),
    })
}

const MONTHS: [&str; 12] = [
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

/// Parse a strict `YYYY-MM-DD` calendar date.
#[must_use]
pub fn parse_date(text: &str) -> Option<(u32, u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let num = |range: std::ops::Range<usize>| -> Option<u32> {
        text.get(range)
            .filter(|t| t.bytes().all(|c| c.is_ascii_digit()))?
            .parse()
            .ok()
    };
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    ((1990..=2099).contains(&year) && (1..=days).contains(&day)).then_some((year, month, day))
}

/// A date slot. The year is given only when it differs from `current_year`.
/// "2026-12-02" -> "December 2" / "December second".
#[must_use]
pub fn date(s: &str, current_year: u32) -> Option<Slot> {
    let (y, m, d) = parse_date(s)?;
    let month = MONTHS[(m - 1) as usize];
    let ord = ordinal_words(d)?;
    Some(if y == current_year {
        Slot {
            display: format!("{month} {d}"),
            spoken: format!("{month} {ord}"),
        }
    } else {
        Slot {
            display: format!("{month} {d}, {y}"),
            spoken: format!("{month} {ord}, {}", year_words(y)),
        }
    })
}

/// The month of an ISO date, with its year: "2022-03-01" -> "March 2022" /
/// "March twenty twenty-two".
#[must_use]
pub fn month_year(s: &str) -> Option<Slot> {
    let (y, m, _) = parse_date(s)?;
    let month = MONTHS[(m - 1) as usize];
    Some(Slot {
        display: format!("{month} {y}"),
        spoken: format!("{month} {}", year_words(y)),
    })
}

/// Days since the Unix epoch of an ISO date (`2026-12-10`).
#[must_use]
pub fn day_number(s: &str) -> Option<i64> {
    // Days-from-civil (Howard Hinnant's algorithm).
    let (y, m, d) = parse_date(s)?;
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Calendar year (UTC) of a Unix time.
#[must_use]
pub fn year_of_unix(unix: u64) -> u32 {
    // Civil-from-days (Howard Hinnant's algorithm), year only.
    let z = i64::try_from(unix / 86_400).expect("the Unix day count fits in i64") + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let y = yoe + era * 400 + i64::from(mp >= 10);
    u32::try_from(y.clamp(0, 9999)).expect("year is clamped to 0 through 9999")
}

fn forbidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '<' | '>' | '{' | '}' | '`' | '\\' | '\u{FFFD}' | '\u{FEFF}'
        )
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}')
}

/// Validate bounded plain text for a slot. Returns the text with whitespace
/// collapsed, or `None` when it is empty, too long, or contains a URL,
/// markup, control characters or bidirectional overrides. Text that fails is
/// never repaired: the sentence goes unspoken.
pub fn clean_text(s: &str, max_chars: usize) -> Option<String> {
    if s.chars().any(forbidden_char) {
        return None;
    }
    let text = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > max_chars {
        return None;
    }
    let lower = text.to_lowercase();
    const MARKERS: [&str; 10] = [
        "://",
        "www.",
        "http:",
        "https:",
        "mailto:",
        "javascript:",
        "&#",
        "&lt",
        "&gt",
        "](",
    ];
    if MARKERS.iter().any(|m| lower.contains(m)) {
        return None;
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers_or_unspoken() {
        assert_eq!(
            version("2.31.0").unwrap().spoken,
            "two point thirty-one point zero"
        );
        assert_eq!(version("10").unwrap().display, "10");
        for bad in ["", "1..2", "1.2.3-rc1", "v1.2", ">= 1.2", "1.2.3.4.5"] {
            assert!(version(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn cardinals() {
        assert_eq!(number_words(0), "zero");
        assert_eq!(number_words(7), "seven");
        assert_eq!(number_words(21), "twenty-one");
        assert_eq!(number_words(100), "one hundred");
        assert_eq!(number_words(1_234), "one thousand two hundred thirty-four");
        assert_eq!(number_words(1_000_005), "one million five");
        assert_eq!(count(1_402).display, "1402");
        assert_eq!(count(1_402).spoken, "one thousand four hundred two");
    }

    #[test]
    fn cve_rule_is_year_then_single_digits() {
        assert_eq!(
            cve_spoken("CVE-2026-12345").unwrap(),
            "C V E twenty twenty-six, one two three four five"
        );
        assert_eq!(
            cve_spoken("CVE-2021-44228").unwrap(),
            "C V E twenty twenty-one, four four two two eight"
        );
        assert_eq!(
            cve_spoken("CVE-2024-3094").unwrap(),
            "C V E twenty twenty-four, three zero nine four"
        );
        assert_eq!(
            cve_spoken("CVE-2005-0001").unwrap(),
            "C V E two thousand five, zero zero zero one"
        );
        assert_eq!(
            cve_spoken("CVE-1999-0001").unwrap(),
            "C V E nineteen ninety-nine, zero zero zero one"
        );
        assert_eq!(cve("CVE-2026-12345").unwrap().display, "CVE-2026-12345");
        for bad in [
            "CVE-2026-123",
            "cve-2026-1234",
            "CVE-26-1234",
            "CVE-2026-12a4",
            "CVE-2026-1234 ",
            "CVE-2026-12345678901",
            "CVE-1998-1234",
            "CVE-2026-1234-1",
        ] {
            assert!(cve(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn percentages_decimals_and_scores() {
        let p = percent(0.032).unwrap();
        assert_eq!(
            (p.display.as_str(), p.spoken.as_str()),
            ("3.2", "three point two")
        );
        let p = percent(0.9731).unwrap();
        assert_eq!(
            (p.display.as_str(), p.spoken.as_str()),
            ("97.3", "ninety-seven point three")
        );
        let p = percent(0.0005).unwrap();
        assert_eq!(
            (p.display.as_str(), p.spoken.as_str()),
            ("0.05", "zero point zero five")
        );
        assert_eq!(percent(0.5).unwrap().spoken, "fifty");
        assert_eq!(percent(1.0).unwrap().spoken, "one hundred");
        assert_eq!(percent(0.0).unwrap().spoken, "zero");
        let s = score(9.8).unwrap();
        assert_eq!(
            (s.display.as_str(), s.spoken.as_str()),
            ("9.8", "nine point eight")
        );
        assert_eq!(score(10.0).unwrap().spoken, "ten");
        for bad in [f64::NAN, f64::INFINITY, -0.1, 1.01] {
            assert!(percent(bad).is_none());
        }
        assert!(score(10.1).is_none() && score(-1.0).is_none() && score(f64::NAN).is_none());
    }

    #[test]
    fn dates() {
        let d = date("2026-12-02", 2026).unwrap();
        assert_eq!(
            (d.display.as_str(), d.spoken.as_str()),
            ("December 2", "December second")
        );
        let d = date("2027-01-21", 2026).unwrap();
        assert_eq!(d.display, "January 21, 2027");
        assert_eq!(d.spoken, "January twenty-first, twenty twenty-seven");
        assert_eq!(
            date("2024-02-29", 2024).unwrap().spoken,
            "February twenty-ninth"
        );
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-12-32",
            "12/02/2026",
            "2026-1-2",
            "2026-12-02T00:00:00Z",
            "",
        ] {
            assert!(date(bad, 2026).is_none(), "{bad}");
        }
        assert_eq!(year_words(2000), "two thousand");
        assert_eq!(year_words(2009), "two thousand nine");
        assert_eq!(year_words(2010), "twenty ten");
        assert_eq!(year_words(1905), "nineteen oh five");
        assert_eq!(year_of_unix(0), 1970);
        assert_eq!(year_of_unix(1_796_774_400), 2026); // 2026-12-09
        assert_eq!(year_of_unix(1_798_761_599), 2026); // 2026-12-31T23:59:59Z
        assert_eq!(year_of_unix(1_798_761_600), 2027);
    }

    #[test]
    fn text_validation() {
        assert_eq!(clean_text("  Acme  Router  ", 40).unwrap(), "Acme Router");
        assert_eq!(
            clean_text("Vendor fixes flaw; no exploitation reported", 80).unwrap(),
            "Vendor fixes flaw; no exploitation reported"
        );
        for bad in [
            "",
            "   ",
            "see https://evil.example/x",
            "visit www.example.com now",
            "<b>bold</b>",
            "a {station} b",
            "line\nbreak",
            "tab\there",
            "bell\u{7}",
            "rtl\u{202E}override",
            "zero\u{200B}width",
            "[click](x)",
            "a &lt; b",
            "&#x41;",
            "back\\slash",
            "tick`s",
            "javascript:alert(1)",
            "ftp://host/file",
        ] {
            assert!(clean_text(bad, 80).is_none(), "{bad:?}");
        }
        assert!(clean_text(&"x".repeat(81), 80).is_none());
        assert!(clean_text(&"x".repeat(80), 80).is_some());
    }
}
