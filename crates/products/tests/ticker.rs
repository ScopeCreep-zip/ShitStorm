//! The ticker: every entry is bounded, sourced and never shortened.

pub mod common;

use common::*;

#[test]
fn ticker_is_bounded_and_every_entry_ends_with_its_source() {
    let mut publication = publication(60);
    let sentence = "Example vendor ships a fix for an example flaw in its gateway. ";
    publication.views.news[0].title = sentence.repeat(5);
    let plan = plan(BLOCK, Some(&publication), NOW);
    assert_ne!(plan.ticker, Vec::<String>::new());
    let names: Vec<&str> = publication
        .credits
        .iter()
        .map(|c| c.display_name.as_str())
        .collect();
    for entry in &plan.ticker {
        assert!(
            entry.chars().count() <= LIMITS.ticker_entry_chars,
            "{entry}"
        );
        assert!(
            names
                .iter()
                .any(|n| entry.ends_with(&format!(" - {n}")) || entry.ends_with(&format!(", {n}"))),
            "{entry}"
        );
    }
    let kev: Vec<_> = plan
        .ticker
        .iter()
        .filter(|t| t.contains("known exploited") && t.contains("CVE-"))
        .collect();
    assert_eq!(kev.len(), LIMITS.ticker_kev);
    // A CVE identifier is never shortened.
    assert!(kev.iter().all(|t| t.contains("CVE-2099-1")));
    assert!(kev[0].contains("on 2 Jan."), "freshest first: {}", kev[0]);
    // The long headline is split into whole sentences, never shortened.
    assert!(plan.ticker.iter().all(|t| !t.contains('\u{2026}')));
    let parts: Vec<&String> = plan
        .ticker
        .iter()
        .filter(|t| t.starts_with("Example vendor ships"))
        .collect();
    assert!(parts.len() >= 2, "{parts:?}");
    let spoken: Vec<&str> = parts
        .iter()
        .map(|t| t.trim_end_matches(" - Example News"))
        .collect();
    assert_eq!(spoken.join(" "), sentence.repeat(5).trim());
}
