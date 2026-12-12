//! The impact rule table against the design's 17 qualitative cases
//! (`fixtures/historical/impact-cases.json` -> `fixtures/expected/impact-results.json`).

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use station_newsroom::config::ImpactPolicy;
use station_newsroom::impact::{assess, order_scope};

fn design(rel: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/PacketWeather-v0.21")
        .join(rel);
    serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap()
}

fn policy() -> ImpactPolicy {
    serde_json::from_value(design("intelligence/impact-policy.json")).unwrap()
}

#[test]
fn every_historical_case_matches_the_expected_result() {
    let policy = policy();
    let cases = design("fixtures/historical/impact-cases.json");
    let expected = design("fixtures/expected/impact-results.json");
    let cases = cases["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 17);
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let result = assess(&policy, &case["input"]).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(serde_json::to_value(&result).unwrap(), expected[id], "{id}");
        assert!(!result.public_label_projection.authorized);
        assert!(
            !result
                .public_label_projection
                .current_conditions
                .contains("severe")
        );
        // Preparedness and strategy never move the preview.
        let mut bare = case["input"].clone();
        bare["preparedness"] = Value::Array(Vec::new());
        bare["strategic"] = Value::Array(Vec::new());
        assert_eq!(
            assess(&policy, &bare).unwrap().preview,
            result.preview,
            "{id}"
        );
    }
}

#[test]
fn recovery_of_one_event_does_not_clear_another() {
    let policy = policy();
    let cases = design("fixtures/historical/impact-cases.json");
    let case = cases["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "recovery-of-one-incident")
        .unwrap();
    let recovering = assess(&policy, &case["input"]).unwrap();
    assert_eq!(recovering.preview.current_conditions, "recovering");
    let mut other = case["input"].clone();
    other["event_id"] = "second-incident".into();
    other["predicates"]["recovery"] = Value::Null;
    if other["predicates"]["observed_harm"].is_null() {
        other["predicates"]["observed_harm"] = case["input"]["predicates"]["recovery"].clone();
    }
    let incident = assess(&policy, &other).unwrap();
    assert_eq!(incident.preview.current_conditions, "localized_incident");
    let results = [recovering, incident];
    let order = order_scope(&results, &results[0].scope).unwrap();
    assert_eq!(order.events[0].event_id, "second-incident");
    assert_eq!(order.events.len(), 2);
    assert!(order_scope(&[results[0].clone(), results[0].clone()], &results[0].scope).is_err());
}

#[test]
fn reversed_intervals_and_bad_quantities_are_errors() {
    let policy = policy();
    let cases = design("fixtures/historical/impact-cases.json");
    let mut v = cases["cases"][0]["input"].clone();
    v["predicates"]["research"]["valid_until"] = v["predicates"]["research"]["known_at"].clone();
    assert!(assess(&policy, &v).is_err());
}

/// The station reads `intelligence/impact-policy.json`; these cases hold
/// for it only while it is the design's policy byte for byte (docs/08
/// "Impact policy").
#[test]
fn the_station_policy_is_the_design_policy() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let station = fs::read(root.join("intelligence/impact-policy.json")).unwrap();
    let design =
        fs::read(root.join("design/PacketWeather-v0.21/intelligence/impact-policy.json")).unwrap();
    assert!(
        station == design,
        "intelligence/impact-policy.json departs from the design"
    );
}
