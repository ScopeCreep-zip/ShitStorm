//! Statuspage component ids and update history; the receipt record's locator.

pub mod common;

use common::{receipt_for, run};
use serde_json::json;
use station_contracts::observation::{IncidentStatus, Payload};
use station_parsers::record;

fn doc(updates: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"incidents": [{
        "id": "inc1", "name": "API errors", "status": "monitoring", "impact": "major",
        "created_at": "2026-12-09T16:00:00Z", "updated_at": "2026-12-09T17:30:00Z",
        "components": [{"id": "cmp-a", "name": "API"}, {"id": "cmp-b", "name": "Web"},
                       {"id": "cmp-a", "name": "API"}],
        "incident_updates": updates
    }]}))
    .unwrap()
}

#[test]
fn component_ids_and_out_of_order_updates_are_preserved() {
    let out = run(
        "statuspage",
        "service impact",
        &doc(&json!([
            {"id": "u3", "status": "monitoring", "display_at": "2026-12-09T17:30:00Z"},
            {"id": "u1", "status": "investigating", "created_at": "2026-12-09T16:00:00Z"},
            {"id": "u2", "status": "identified", "display_at": "2026-12-09T16:40:00Z"}
        ])),
    )
    .unwrap();
    let Payload::ServiceStatus(s) = &out[0].payload else {
        panic!("kind")
    };
    assert_eq!(s.component_ids, vec!["cmp-a", "cmp-b"]);
    let history: Vec<(&str, IncidentStatus)> = s
        .updates
        .iter()
        .map(|u| (u.update_id.as_str(), u.status))
        .collect();
    assert_eq!(
        history,
        vec![
            ("u1", IncidentStatus::Investigating),
            ("u2", IncidentStatus::Identified),
            ("u3", IncidentStatus::Monitoring),
        ]
    );
    assert_eq!(s.updates[0].at.as_deref(), Some("2026-12-09T16:00:00Z"));

    let dup = doc(&json!([{"id": "u1"}, {"id": "u1"}]));
    assert_eq!(
        run("statuspage", "service impact", &dup).unwrap_err().code,
        "duplicate_id"
    );
    let hostile = doc(&json!([{"id": "u1/../x"}]));
    assert_eq!(
        run("statuspage", "service impact", &hostile)
            .unwrap_err()
            .code,
        "invalid_field"
    );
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
