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
    }
}

fn said(items: Vec<OutageItem>) -> Vec<String> {
    let e = env();
    let scenes = vec![scene(
        "radar",
        0,
        60,
        PageBody::Outages { items },
        &["ioda"],
    )];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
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
