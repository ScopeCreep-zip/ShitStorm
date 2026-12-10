//! Statuspage revisions carry the latest state only; the receipt record's
//! locator.

pub mod common;

use common::{receipt_for, run};
use serde_json::json;
use station_contracts::observation::{IncidentState, Payload};
use station_parsers::record;

fn doc(updates: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"page": {"name": "Example"}, "incidents": [{
        "id": "inc1", "name": "API errors", "status": "monitoring", "impact": "major",
        "created_at": "2026-12-09T16:00:00Z", "updated_at": "2026-12-09T17:30:00Z",
        "components": [{"id": "cmp-a", "name": "API"}, {"id": "cmp-b", "name": "Web"},
                       {"id": "cmp-a", "name": "API"}],
        "incident_updates": updates
    }]}))
    .unwrap()
}

#[test]
fn the_latest_explicit_state_and_time_are_the_record() {
    let out = run(
        "statuspage",
        "service impact",
        &doc(&json!([
            {"id": "u3", "status": "monitoring", "display_at": "2026-12-09T17:30:00Z"},
            {"id": "u1", "status": "investigating", "created_at": "2026-12-09T16:00:00Z"}
        ])),
    )
    .unwrap();
    let Payload::Outage(s) = &out[0].payload else {
        panic!("kind")
    };
    // The outage contract has one state and one update time per revision;
    // component names are kept once each, the update history is not read.
    assert_eq!(s.state, IncidentState::Monitoring);
    assert_eq!(s.update_at, "2026-12-09T17:30:00Z");
    assert_eq!(s.components, vec!["API", "Web"]);
    let without = run("statuspage", "service impact", &doc(&json!([]))).unwrap();
    assert_eq!(without[0].digest, out[0].digest);
}

#[test]
fn receipt_record_keeps_a_public_locator_only() {
    let mut receipt = receipt_for("src", "statuspage", "service impact", b"{}");
    receipt.url = "https://status.example.com/api/v2/summary.json?token=abc".into();
    assert_eq!(
        record::accepted(&receipt, 1).locator.as_deref(),
        Some("https://status.example.com/api/v2/summary.json")
    );
    receipt.url = "http://status.example.com/api".into();
    assert_eq!(record::accepted(&receipt, 1).locator, None);
}
