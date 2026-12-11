//! The guard every aired string passes, on pages, the correction strip,
//! the ticker and in speech (design report "Four rules decide every
//! page"): no raw CVSS vector airs (it stays in the record), and no count
//! stands where names fit ("2 OUTLETS", "OVER 3 AUDIENCES", "4 US FEDERAL
//! DEADLINES", "AND 3 OTHER SOURCES"), nor trails the names as "+3"
//! ("SECURE EMAIL GATEWAY +3"; owner review, docs/08 "Names, not counts"),
//! nor is the rest of a list waved at in words ("AND MORE", "AND OTHERS",
//! "AND 1 OTHER PRODUCT"): a list that airs is complete. A string that
//! fails is refused by name, never shortened into shape.

/// Words after a count that make it a count of things that have names.
const NAMED_THINGS: [&str; 12] = [
    "source",
    "sources",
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

/// Word pairs that stand for names left out of a list.
const UNNAMED_REST: [[&str; 2]; 6] = [
    ["and", "more"],
    ["and", "others"],
    ["other", "product"],
    ["other", "products"],
    ["other", "source"],
    ["other", "sources"],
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
    // A count, then the thing counted, past "US FEDERAL" and "OTHER" ("4
    // US FEDERAL DEADLINES", "3 OTHER SOURCES").
    let counted = words.iter().enumerate().any(|(at, word)| {
        word.chars().all(|c| c.is_ascii_digit())
            && words[at + 1..]
                .iter()
                .find(|w| !matches!(**w, "us" | "federal" | "other"))
                .is_some_and(|w| NAMED_THINGS.contains(w))
    });
    if counted {
        return Some(format!("a count stands where names fit: `{text}`"));
    }
    if words
        .windows(2)
        .any(|pair| UNNAMED_REST.iter().any(|rest| pair == rest))
    {
        return Some(format!("a list leaves names out: `{text}`"));
    }
    // "+3" after the names: how many were left unnamed.
    let tail = words.last().and_then(|w| w.strip_prefix('+'));
    tail.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .then(|| format!("a count trails the names: `{text}`"))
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
        assert!(
            refusal("based on observations from Cloudflare, Stripe and 3 other sources.").is_some()
        );
        // A count trailing names is refused; a figure inside a line airs.
        assert!(refusal("US DUE: SECURE EMAIL GATEWAY +3").is_some());
        assert!(refusal("ENTERPRISE, DEVELOPERS +2.").is_some());
        assert_eq!(refusal("CVE-2026-1 +2 MORE"), None);
        // The rest of a list waved at in words is refused.
        assert!(refusal("US DUE: SECURE EMAIL GATEWAY AND MORE").is_some());
        assert!(refusal("ENTERPRISE AND MORE").is_some());
        assert!(refusal("based on observations from GitHub, CISA, Stripe and others.").is_some());
        assert!(refusal("Microsoft, Cisco, F5 and 2 other products").is_some());
        assert!(refusal("A deadline for Microsoft Windows and 1 other product.").is_some());
        assert!(refusal("Cloudflare and other sources report").is_some());
        // "More" and "other" in a sentence air.
        assert_eq!(refusal("More exploited listings than last week."), None);
        assert_eq!(refusal("Patch Windows and other affected hosts."), None);
        // Scores, counts of defined metrics and dates air.
        assert_eq!(refusal("CVE-2026-147577 · CVSS 9.6"), None);
        assert_eq!(refusal("CVSS 3.1 BASE 9.8"), None);
        assert_eq!(refusal("11 KEV LISTINGS THIS WEEK"), None);
        assert_eq!(refusal("48 OF 8,031 ARTICLES"), None);
    }
}
