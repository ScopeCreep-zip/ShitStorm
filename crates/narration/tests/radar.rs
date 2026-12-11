//! The radar's measured signals (IODA): on a calm radar they stay on
//! screen and the calm is said; beside a reported outage each is said as
//! measured connectivity.

pub mod common;

use common::*;
use station_contracts::publication::OutageItem;
use station_contracts::scene::PageBody;

fn outage(name: &str, measured: bool) -> OutageItem {
    OutageItem {
        event_id: name.into(),
        entity_type: "country".into(),
        entity_code: "XX".into(),
        entity_name: name.into(),
        scope: None,
        cause: None,
        ongoing: true,
        started_unix: None,
        ended_unix: None,
        credit_ids: ids(&["ioda"]),
        overflow_credit_ids: vec![],
        coverage: None,
        units: None,
        measured_by: measured.then(|| "IODA".to_string()),
        window_start_unix: None,
        window_end_unix: None,
        countries: Vec::new(),
    }
}

/// The captions of a radar page of `items` credited to `credits`.
fn said_with(items: Vec<OutageItem>, credits: &[&str]) -> Vec<String> {
    let e = env();
    let scenes = vec![scene("radar", 0, 60, PageBody::Outages { items }, credits)];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

/// A calm radar: the monitors that report nothing credit the page beside
/// the measurement.
fn said(items: Vec<OutageItem>) -> Vec<String> {
    said_with(items, &["status", "ioda"])
}

#[test]
fn a_calm_radar_with_measured_drops_says_the_calm_only() {
    let text = said(vec![outage("Freedonia", true), outage("Sylvania", true)]);
    assert!(
        text.iter().any(|t| t.starts_with("Calm on the radar")),
        "{text:?}"
    );
    assert!(!text.iter().any(|t| t.contains("Freedonia")), "{text:?}");
}

#[test]
fn beside_a_reported_outage_a_measured_drop_is_said() {
    let text = said(vec![outage("Freedonia", false), outage("Sylvania", true)]);
    assert!(
        !text.iter().any(|t| t.starts_with("Calm on the radar")),
        "{text:?}"
    );
    assert!(text.iter().any(|t| t.contains("Sylvania")), "{text:?}");
}

#[test]
fn a_page_credited_to_the_measurement_alone_says_what_it_measures() {
    // Beside provider incidents on their own page, no monitor states calm.
    let text = said_with(vec![outage("Freedonia", true)], &["ioda"]);
    assert!(
        !text.iter().any(|t| t.starts_with("Calm on the radar")),
        "{text:?}"
    );
    assert!(text.iter().any(|t| t.contains("Freedonia")), "{text:?}");
}

#[test]
fn a_zoom_to_places_already_said_is_silent_and_a_new_place_is_said_once() {
    let e = env();
    let (a, b) = (outage("Freedonia", false), outage("United States", false));
    let credits: &[&str] = &["ioda"];
    let wide = (
        PageBody::Outages {
            items: vec![a.clone(), b.clone()],
        },
        credits,
    );
    let zoom = (PageBody::Outages { items: vec![b] }, credits);
    let more = (
        PageBody::Outages {
            items: vec![a, outage("Sylvania", false)],
        },
        credits,
    );
    let scenes = vec![multi_page("radar", 90, vec![wide, zoom, more])];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    let text = captions(&cues);
    let count = |name: &str| text.iter().filter(|t| t.contains(name)).count();
    assert_eq!(count("Freedonia"), 1, "{text:?}");
    assert_eq!(count("in the United States"), 1, "{text:?}");
    assert_eq!(count("Sylvania"), 1, "{text:?}");
}
