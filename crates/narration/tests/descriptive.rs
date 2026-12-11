//! Item lines say what is affected (owner review, 11 December 2026): a
//! line that names a bare CVE id, or a coverage page that says "calm",
//! tells a viewer nothing they can act on. Each case is the live line it
//! replaces.

pub mod common;

use common::*;
use station_contracts::scene::{PageBody, SourceRow, SourceState};

/// "SecurityWeek and The Hacker News are reporting on CVE-2026-0342."
#[test]
fn a_story_names_the_product_and_that_the_catalog_lists_it() {
    let said = |page_credits: &[&str]| {
        let mut story = news("headline", &["CVE-2026-0342"], &["wire", "daily"]);
        story.product = Some("Palo Alto Networks PAN-OS".into());
        let body = PageBody::News { items: vec![story] };
        captions(&run(&env(), vec![scene("news", 0, 60, body, page_credits)]))
    };
    assert_eq!(
        said(&["wire", "daily", "kev"])[1],
        "Example Wire and Example Daily are reporting on CVE-2026-0342, a Palo Alto Networks PAN-OS flaw that CISA lists as exploited."
    );
    // Without the catalog's credit on the page, exploitation is not said.
    assert_eq!(
        said(&["wire", "daily"])[1],
        "Example Wire and Example Daily are reporting on CVE-2026-0342, a flaw in Palo Alto Networks PAN-OS."
    );
}

/// "An exploitation watch on CVE-2026-52910: CISA added it to the known
/// exploited list on December 9." in Security on the 8s, while the
/// vulnerability board said "for Linux Kernel".
#[test]
fn the_briefing_board_names_the_product_when_it_shortens_a_lead() {
    let cards = ["CVE-2026-52910", "CVE-2026-145693", "CVE-2026-80325"]
        .map(card)
        .to_vec();
    let body = PageBody::Vulnerabilities { cards };
    let text = captions(&run(
        &env(),
        vec![scene("briefing", 0, 25, body, &["kev", "epss", "nvd"])],
    ));
    let leads: Vec<&String> = text
        .iter()
        .filter(|t| t.starts_with("An exploitation watch"))
        .collect();
    assert!(!leads.is_empty(), "{text:?}");
    assert!(
        leads.iter().all(|t| t.contains("Acme Router OS")),
        "{text:?}"
    );
}

/// The page about news coverage volume said it was calm, with no new
/// reports for this segment, which is a risk statement it cannot make.
#[test]
fn the_media_page_without_figures_says_so_plainly() {
    let row = |state| SourceRow {
        source_id: "gdelt".into(),
        display_name: "GDELT".into(),
        state,
        last_success_unix: None,
    };
    let said = |states: &[SourceState]| {
        let body = PageBody::SourceStatus {
            product_title: "Media outlook".into(),
            sources: states.iter().map(|s| row(*s)).collect(),
        };
        let mut s = scene("media", 0, 30, body, &[]);
        s.fallback = Some(station_contracts::Fallback::SourceStatus);
        captions(&run(&env(), vec![s]))
    };
    assert_eq!(
        said(&[SourceState::Ok, SourceState::Ok]),
        ["There are no new coverage figures to report; every monitored source is up to date."]
    );
    assert_eq!(
        said(&[SourceState::Ok, SourceState::Stale]),
        ["Current coverage figures are unavailable: 1 of 2 monitored sources are reporting."]
    );
    for text in said(&[SourceState::Ok]) {
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("calm") && !lower.contains("visibility"),
            "{text}"
        );
    }
}
