//! IODA outage summaries (`ioda`), from the live response of 2026-12-10
//! (country entities, one-hour window), trimmed to six countries: two with
//! overlapping datasources, four with one datasource each.

pub mod common;

use common::{code, fixture, run};
use serde_json::Value;
use station_contracts::observation::{IncidentState, Observation, Outage, Payload};

fn outage(o: &Observation) -> &Outage {
    match &o.payload {
        Payload::Outage(s) => s,
        _ => panic!("kind"),
    }
}

fn parse(v: &Value) -> Result<Vec<Observation>, station_parsers::ParseError> {
    run(
        "ioda",
        "connectivity impact",
        &serde_json::to_vec(v).unwrap(),
    )
}

fn summary() -> Value {
    serde_json::from_slice(&fixture("ioda_summary.json")).unwrap()
}

fn codes(out: &[Observation]) -> Vec<&str> {
    out.iter()
        .map(|o| outage(o).region_ids[0].as_str())
        .collect()
}

#[test]
fn one_record_per_country_whose_drop_two_datasources_saw_with_iodas_own_figures() {
    let out = parse(&summary()).unwrap();
    // Tunisia and Paraguay: BGP and active probing overlapped, so overall
    // is above the sum of the datasource scores. Egypt, French Polynesia,
    // Israel and Botswana each had one datasource's events (overall equals
    // the sum), however large: not stored.
    assert_eq!(codes(&out), ["TN", "PY"]);

    let tunisia = &out[0];
    assert_eq!(tunisia.record_id, "country:TN");
    // The window's end, from the echoed `until`.
    assert_eq!(tunisia.revision, "2026-12-10T10:17:44Z");
    assert_eq!(tunisia.observed_at.as_deref(), Some("2026-12-10T10:17:44Z"));
    // The summary states no start.
    assert_eq!(tunisia.event_at, None);
    let s = outage(tunisia);
    assert_eq!(s.provider, "IODA");
    assert_eq!(s.title, "Tunisia");
    assert_eq!(s.incident_id, "country:TN");
    assert_eq!(s.update_at, "2026-12-10T10:17:44Z");
    // Neither ongoing nor ended is stated.
    assert_eq!(s.state, IncidentState::Unknown);
    assert_eq!(
        s.observed_impact.as_deref(),
        Some(
            "IODA overall score 478350959.53600174; bgp.median 7048.377059928214; \
             ping-slash24.median 67866.82316636358; 2 outage events; \
             window 2026-12-10T09:17:44Z to 2026-12-10T10:17:44Z"
        )
    );
    assert_eq!((s.cause.as_deref(), s.url.as_deref()), (None, None));
}

#[test]
fn the_overlap_test_is_overall_above_the_datasource_sum() {
    // Israel: one datasource, one event. Overall equal to its score is a
    // lone datasource; above it, IODA merged overlapping events.
    let mut v = summary();
    v["data"][4]["scores"]["overall"] = 89_688.275_862_069_1.into();
    assert_eq!(codes(&parse(&v).unwrap()), ["TN", "PY"]);
    v["data"][4]["scores"]["overall"] = 90_000.0.into();
    let out = parse(&v).unwrap();
    assert_eq!(codes(&out), ["TN", "PY", "IL"]);
    assert_eq!(
        outage(&out[2]).observed_impact.as_deref(),
        Some(
            "IODA overall score 90000; merit-nt.median 89688.27586206897; \
             1 outage event; window 2026-12-10T09:17:44Z to 2026-12-10T10:17:44Z"
        )
    );
}

#[test]
fn an_empty_summary_is_an_accepted_document() {
    let mut v = summary();
    v["data"] = Value::Array(Vec::new());
    assert_eq!(parse(&v).unwrap(), []);
}

#[test]
fn provider_errors_and_unexpected_shapes_are_refused_whole() {
    let mut v = summary();
    v["error"] = "'from' timestamp must be set".into();
    v["data"] = Value::Null;
    assert_eq!(code(parse(&v)), "malformed");

    let mut v = summary();
    v["type"] = "outages.events".into();
    assert_eq!(code(parse(&v)), "malformed");

    let mut v = summary();
    v["data"][1]["entity"]["type"] = "asn".into();
    assert_eq!(code(parse(&v)), "invalid_field");

    let mut v = summary();
    v["data"][1]["entity"]["code"] = "Tunisia".into();
    assert_eq!(code(parse(&v)), "invalid_field");

    let mut v = summary();
    v["data"][1]["entity"]["code"] = "TN".into();
    assert_eq!(code(parse(&v)), "duplicate_id");

    let mut v = summary();
    v["data"][0]["scores"]
        .as_object_mut()
        .unwrap()
        .remove("overall");
    assert_eq!(code(parse(&v)), "invalid_field");

    let mut v = summary();
    v["data"][0]["scores"]["overall"] = "high".into();
    assert_eq!(code(parse(&v)), "invalid_field");

    let mut v = summary();
    v["requestParameters"]["until"] = v["requestParameters"]["from"].clone();
    assert_eq!(code(parse(&v)), "invalid_field");

    let mut v = summary();
    v["requestParameters"]["from"] = Value::Null;
    assert_eq!(code(parse(&v)), "invalid_field");
}

#[test]
fn network_summaries_give_one_record_per_network_two_datasources_saw() {
    // The live ASN summary of 11 December 2026, trimmed to four networks:
    // Tunisie Telecom and PureVoltage with overlapping datasources, two
    // with BGP alone.
    let asn: Value = serde_json::from_slice(&fixture("ioda_summary_asn.json")).unwrap();
    let out = parse(&asn).unwrap();
    assert_eq!(codes(&out), ["AS327934", "AS26548"]);
    assert_eq!(out[0].record_id, "asn:327934");
    assert_eq!(outage(&out[0]).title, "AS327934 (Tunisie-Telecom)");

    // One body is one entity type, and an ASN is digits.
    let mut mixed = asn.clone();
    mixed["data"][1] = summary()["data"][0].clone();
    assert_eq!(code(parse(&mixed)), "invalid_field");
    let mut bad = asn;
    bad["data"][0]["entity"]["code"] = "AS327934".into();
    assert_eq!(code(parse(&bad)), "invalid_field");
}
