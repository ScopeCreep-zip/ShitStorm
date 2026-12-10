//! The guard every aired string passes, on pages, the correction strip,
//! the ticker and in speech (design report "Four rules decide every
//! page"): no raw CVSS vector airs (it stays in the record), and no count
//! stands alone where names fit ("2 OUTLETS", "OVER 3 AUDIENCES", "4 US
//! FEDERAL DEADLINES"). A count beside names ("EXCHANGE, TEAMCITY +2")
//! may air (user review, docs/08 "Names, not counts"). A string that fails
//! is refused by name, never shortened into shape.

/// Words after a count that make it a count of things that have names.
const NAMED_THINGS: [&str; 10] = [
    "outlet",
    "outlets",
    "provider",
    "providers",
    "audience",
    "audiences",
    "advisory",
    "advisories",
    "deadline",
    "deadlines",
];

/// Why `text` may not air, or `None` when it may.
#[must_use]
pub fn refusal(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let vector = lower.match_indices("cvss:").any(|(at, m)| {
        lower[at + m.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    });
    if vector {
        return Some(format!("a raw CVSS vector would air: `{text}`"));
    }
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c == ',' || c == '.')
        .filter(|w| !w.is_empty())
        .collect();
    // A count, then the thing counted, past "US FEDERAL" ("4 US FEDERAL
    // DEADLINES").
    let counted = words.iter().enumerate().any(|(at, word)| {
        word.chars().all(|c| c.is_ascii_digit())
            && words[at + 1..]
                .iter()
                .find(|w| !matches!(**w, "us" | "federal"))
                .is_some_and(|w| NAMED_THINGS.contains(w))
    });
    counted.then(|| format!("a count stands where names fit: `{text}`"))
}

#[cfg(test)]
mod tests {
    use super::refusal;

    #[test]
    fn vectors_and_counted_names_are_refused() {
        assert!(refusal("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:N").is_some());
        assert!(refusal("was cvss:4.0/AV:N").is_some());
        assert!(refusal("REPORTED BY 2 OUTLETS").is_some());
        assert!(refusal("2 PROVIDERS").is_some());
        assert!(refusal("OVER 3 AUDIENCES").is_some());
        assert!(refusal("4 US FEDERAL DEADLINES").is_some());
        assert!(refusal("1 US federal deadline").is_some());
        // A count beside names airs.
        assert_eq!(refusal("US DUE: SECURE EMAIL GATEWAY +3"), None);
        assert_eq!(refusal("Microsoft, Cisco, F5 and 2 other products"), None);
        // Scores, counts of defined metrics and dates air.
        assert_eq!(refusal("CVE-2026-147577 · CVSS 9.6"), None);
        assert_eq!(refusal("CVSS 3.1 BASE 9.8"), None);
        assert_eq!(refusal("11 KEV LISTINGS THIS WEEK"), None);
        assert_eq!(refusal("48 OF 8,031 ARTICLES"), None);
    }
}
