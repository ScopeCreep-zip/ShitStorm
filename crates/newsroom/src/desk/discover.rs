//! News discovery and candidate links (02 "news is discovery"; the design's
//! `newsroom_reference.discover`). Each qualified report becomes a
//! discovery item with the exact CVE ids its text names; two items are candidate-linked when they
//! were reported within 48 hours of each other and share a CVE id or have
//! title-and-excerpt token Jaccard similarity of at least 0.65. Links are
//! pairs: there is no transitive merge. Discovery sets no claim. The
//! reference's unscoped negation-or-uncertainty flag is replaced by the
//! scoped cue check in `hedges`.

use std::collections::BTreeSet;

use crate::util::normalize_cves;

const LINK_WINDOW: i64 = 48 * 3600;
const JACCARD_MIN: f64 = 0.65;
/// The reference's text bound, in characters.
const TEXT_MAX: usize = 4096;
const STOPWORDS: [&str; 12] = [
    "the", "and", "with", "from", "that", "this", "for", "has", "was", "are", "not", "no",
];

#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub at: i64,
    pub ids: Vec<String>,
    tokens: BTreeSet<String>,
}

/// Control and format characters become spaces; the text is bounded.
fn clean(s: &str) -> String {
    s.chars()
        .take(TEXT_MAX)
        .map(|c| {
            if c.is_control() || is_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Unicode format characters that can hide or reorder text (bidi controls,
/// zero-width characters, the byte-order mark).
fn is_format(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{ad}')
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(str::to_ascii_lowercase)
}

/// Exact CVE tokens in `text`.
fn cve_ids(text: &str) -> Vec<String> {
    let upper = text.to_ascii_uppercase();
    let found: Vec<String> = upper
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| crate::util::is_cve_id(w))
        .map(str::to_string)
        .collect();
    normalize_cves(&found)
}

impl Item {
    pub fn new(title: &str, excerpt: &str, at: i64) -> Self {
        let text = clean(&format!("{title} {excerpt}"));
        Item {
            at,
            ids: cve_ids(&text),
            tokens: words(&text)
                .filter(|w| !STOPWORDS.contains(&w.as_str()))
                .collect(),
        }
    }

    fn jaccard(&self, other: &Item) -> f64 {
        let union = self.tokens.union(&other.tokens).count();
        if union == 0 {
            return 0.0;
        }
        let shared = self.tokens.intersection(&other.tokens).count();
        // Token counts are bounded by the 4096-character text.
        #[expect(clippy::cast_precision_loss, reason = "token counts are below 4096")]
        let ratio = shared as f64 / union as f64;
        ratio
    }

    pub fn linked(&self, other: &Item) -> bool {
        (self.at - other.at).abs() <= LINK_WINDOW
            && (self.ids.iter().any(|i| other.ids.contains(i))
                || self.jaccard(other) >= JACCARD_MIN)
    }
}

/// Candidate links as index pairs `(i, j)`, `i < j`.
pub(crate) fn candidate_links(items: &[Item]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, a) in items.iter().enumerate() {
        for (j, b) in items.iter().enumerate().skip(i + 1) {
            if a.linked(b) {
                out.push((i, j));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3600;

    #[test]
    fn links_need_a_shared_cve_or_near_identical_text_within_two_days() {
        let report = Item::new("Exchange flaw CVE-2026-1234 patched", "", 0);
        let reply = Item::new("Microsoft fixes cve-2026-1234", "", 10 * H);
        let late = Item::new("Exchange flaw CVE-2026-1234 patched", "", 49 * H);
        let wordy = Item::new("Exchange server flaw patched by Microsoft today", "", 0);
        let close = Item::new("Exchange server flaw patched by Microsoft", "", H);
        assert_eq!(report.ids, vec!["CVE-2026-1234"]);
        assert!(report.linked(&reply));
        assert!(!report.linked(&late), "outside 48 hours");
        assert!(wordy.linked(&close));
        assert!(!report.linked(&wordy), "no shared id, Jaccard below 0.65");
    }

    #[test]
    fn links_are_pairs_without_transitive_merge() {
        let items = [
            Item::new("Router maker patches CVE-2026-0001", "", 0),
            Item::new("CVE-2026-0001 and CVE-2026-0002 fixed", "", H),
            Item::new("Browser update addresses CVE-2026-0002", "", 2 * H),
        ];
        assert_eq!(candidate_links(&items), vec![(0, 1), (1, 2)]);
    }

    #[test]
    fn hidden_characters_are_removed() {
        let hidden = Item::new("CVE\u{200b}-2026-0001 \u{202e}fixed", "", 0);
        assert_eq!(hidden.ids, Vec::<String>::new());
    }
}
