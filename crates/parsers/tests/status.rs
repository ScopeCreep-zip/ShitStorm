//! Statuspage v2 and Google Cloud incident feeds.

pub mod common;

use common::{code, fixture, run, run_with};
use serde_json::{Value, json};
use station_contracts::observation::{
    IncidentImpact as Impact, IncidentStatus as Status, Payload, ServiceStatus,
};
use station_parsers::Limits;
use station_parsers::adapters::{gcp, statuspage};

fn status_of(o: &station_contracts::observation::Observation) -> &ServiceStatus {
    match &o.payload {
        Payload::ServiceStatus(s) => s,
        _ => panic!("kind"),
    }
}

#[test]
fn statuspage_summary_happy_path() {
    let out = run(
        "statuspage",
        "service impact",
        &fixture("statuspage_summary.json"),
    )
    .unwrap();
    // Two unresolved incidents; the scheduled maintenance is never an incident.
    assert_eq!(out.len(), 2);
    let o = &out[0];
    assert_eq!(o.record_id, "9xk2m1v0c3bq");
    assert_eq!(o.revision, "2026-12-09T17:52:44Z");
    assert_eq!(o.event_at.as_deref(), Some("2026-12-09T17:25:00Z"));
    assert_eq!(o.published_at.as_deref(), Some("2026-12-09T17:31:10Z"));
    assert_eq!(o.observed_at.as_deref(), Some("2026-12-09T17:52:44Z"));
    let s = status_of(o);
    assert_eq!(s.name, "Elevated API error rates");
    assert_eq!((s.status, s.impact), (Status::Identified, Impact::Major));
    assert_eq!(s.components, vec!["API Requests", "Webhooks"]);
    assert_eq!(s.resolved_at, None);

    let s = status_of(&out[1]);
    assert_eq!((s.status, s.impact), (Status::Monitoring, Impact::Minor));
    // Offsets are normalised to UTC.
    assert_eq!(s.started_at.as_deref(), Some("2026-12-09T17:00:00Z"));
    assert!(out.iter().all(|o| o.record_id != "m4int3nanc3x"));
}

#[test]
fn statuspage_incidents_shape_recent_window_and_unknown_enums() {
    let out = run(
        "statuspage",
        "service impact",
        &fixture("statuspage_incidents.json"),
    )
    .unwrap();
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    // The October incident is resolved and outside the 7-day window.
    assert_eq!(
        ids,
        vec![
            "aaaa1111bbbb",
            "cccc2222dddd",
            "eeee3333ffff",
            "iiii5555jjjj"
        ]
    );
    assert_eq!(
        (status_of(&out[0]).status, status_of(&out[0]).impact),
        (Status::Investigating, Impact::Critical)
    );
    assert_eq!(
        (status_of(&out[1]).status, status_of(&out[1]).impact),
        (Status::Resolved, Impact::None)
    );
    assert_eq!(
        status_of(&out[1]).resolved_at.as_deref(),
        Some("2026-12-07T12:00:00Z")
    );
    assert_eq!(status_of(&out[2]).status, Status::Resolved); // postmortem
    // Values outside the documented enumerations are Unknown, never guessed.
    assert_eq!(
        (status_of(&out[3]).status, status_of(&out[3]).impact),
        (Status::Unknown, Impact::Unknown)
    );
    assert_eq!(
        status_of(&out[3]).started_at.as_deref(),
        Some("2026-12-09T16:00:00Z")
    ); // falls back to created_at
}

#[test]
fn statuspage_enum_mapping_is_exact() {
    for (s, expected) in [
        ("investigating", Status::Investigating),
        ("identified", Status::Identified),
        ("monitoring", Status::Monitoring),
        ("resolved", Status::Resolved),
        ("postmortem", Status::Resolved),
        ("scheduled", Status::Unknown),
        ("in_progress", Status::Unknown),
        ("Investigating", Status::Unknown),
        ("", Status::Unknown),
    ] {
        assert_eq!(statuspage::map_status(Some(s)), expected, "{s}");
    }
    assert_eq!(statuspage::map_status(None), Status::Unknown);
    for (s, expected) in [
        ("none", Impact::None),
        ("maintenance", Impact::Maintenance),
        ("minor", Impact::Minor),
        ("major", Impact::Major),
        ("critical", Impact::Critical),
        ("MAJOR", Impact::Unknown),
        ("catastrophic", Impact::Unknown),
    ] {
        assert_eq!(statuspage::map_impact(Some(s)), expected, "{s}");
    }
    assert_eq!(statuspage::map_impact(None), Impact::Unknown);
}

fn summary() -> Value {
    serde_json::from_slice(&fixture("statuspage_summary.json")).unwrap()
}

#[test]
fn statuspage_malformed_duplicate_and_oversized() {
    assert_eq!(code(run("statuspage", "", b"[]")), "malformed");
    assert_eq!(code(run("statuspage", "", b"{\"page\":{}}")), "malformed"); // no incidents array
    assert_eq!(
        code(run("statuspage", "", b"{\"incidents\":[{\"id\":\"x\"}]}")),
        "malformed"
    ); // no name
    assert_eq!(
        code(run("statuspage", "", b"{\"incidents\": [")),
        "malformed"
    );

    let mut v = summary();
    v["incidents"][1]["id"] = json!("9xk2m1v0c3bq");
    assert_eq!(
        code(run("statuspage", "", &serde_json::to_vec(&v).unwrap())),
        "duplicate_id"
    );

    for bad in ["", "../../etc/passwd", "id with spaces", &"a".repeat(65)] {
        let mut v = summary();
        v["incidents"][0]["id"] = json!(bad);
        assert_eq!(
            code(run("statuspage", "", &serde_json::to_vec(&v).unwrap())),
            "invalid_field",
            "{bad:?}"
        );
    }

    let limits = Limits {
        incidents_max: 1,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with(
            "statuspage",
            "",
            &fixture("statuspage_summary.json"),
            &limits
        )),
        "too_many_records"
    );
}

#[test]
fn statuspage_hostile_strings_and_bounds() {
    let mut v = summary();
    v["incidents"][0]["name"] = json!(format!(
        "\u{202e}Outage\u{0007} <img src=x onerror=alert(1)> {}",
        "A".repeat(4000)
    ));
    v["incidents"][0]["updated_at"] = json!("not a time");
    let many: Vec<Value> = (0..500).map(|i| json!({"id": format!("c{i}"), "name": format!("Component\u{2067} {i}\t{}", "x".repeat(500))})).collect();
    v["incidents"][0]["components"] = json!(many);
    let out = run("statuspage", "", &serde_json::to_vec(&v).unwrap()).unwrap();
    let s = status_of(&out[0]);
    assert!(s.name.starts_with("Outage <img src=x"));
    assert_eq!(s.name.len(), 300);
    assert_eq!(s.components.len(), 64);
    assert!(
        s.components
            .iter()
            .all(|c| c.len() <= 200 && c.starts_with("Component "))
    );
    // An unreadable timestamp is unknown, not invented.
    assert_eq!(s.updated_at, None);
    assert_eq!(out[0].observed_at, None);

    let mut v = summary();
    v["incidents"][0]["name"] = json!("a\u{0}b");
    assert_eq!(
        code(run("statuspage", "", &serde_json::to_vec(&v).unwrap())),
        "nul_byte"
    );
    let mut v = summary();
    v["incidents"][0]["name"] = json!("\u{202e}\u{200f} \t");
    assert_eq!(
        code(run("statuspage", "", &serde_json::to_vec(&v).unwrap())),
        "invalid_field"
    );
}

#[test]
fn gcp_happy_path_and_recent_window() {
    let out = run(
        "gcp_incidents",
        "service impact",
        &fixture("gcp_incidents.json"),
    )
    .unwrap();
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    // The February incident is resolved and old.
    assert_eq!(
        ids,
        vec!["Zx9Qk3LmT2", "Ab1Cd2Ef3G", "Info000001", "Odd0000001"]
    );

    let open = status_of(&out[0]);
    assert_eq!(
        (open.status, open.impact),
        (Status::Identified, Impact::Critical)
    );
    assert_eq!(
        open.name,
        "Elevated error rates for Example Compute in us-central1"
    );
    assert_eq!(
        open.components,
        vec!["Example Compute", "Example Networking"]
    );
    assert_eq!(open.started_at.as_deref(), Some("2026-12-09T15:10:00Z"));
    assert_eq!(open.updated_at.as_deref(), Some("2026-12-09T17:45:02Z"));
    assert_eq!(open.resolved_at, None);
    assert_eq!(out[0].revision, "2026-12-09T17:45:02Z");

    let closed = status_of(&out[1]);
    assert_eq!(
        (closed.status, closed.impact),
        (Status::Resolved, Impact::Minor)
    );
    assert_eq!(closed.resolved_at.as_deref(), Some("2026-12-08T03:30:00Z"));

    // SERVICE_INFORMATION is never a disruption.
    assert_eq!(status_of(&out[2]).impact, Impact::None);
    // Unobserved enum values map to Unknown.
    assert_eq!(
        (status_of(&out[3]).status, status_of(&out[3]).impact),
        (Status::Unknown, Impact::Unknown)
    );
}

#[test]
fn gcp_mapping_table() {
    use Impact::*;
    for (si, sev, expected) in [
        ("SERVICE_INFORMATION", "low", None),
        ("SERVICE_INFORMATION", "high", None),
        ("SERVICE_DISRUPTION", "low", Minor),
        ("SERVICE_DISRUPTION", "medium", Minor),
        ("SERVICE_DISRUPTION", "high", Major),
        ("SERVICE_OUTAGE", "low", Major),
        ("SERVICE_OUTAGE", "medium", Major),
        ("SERVICE_OUTAGE", "high", Critical),
        ("SERVICE_OUTAGE", "HIGH", Unknown),
        ("AVAILABLE", "high", Unknown),
        ("service_outage", "high", Unknown),
    ] {
        assert_eq!(gcp::map_impact(Some(si), Some(sev)), expected, "{si}/{sev}");
    }
    assert_eq!(gcp::map_impact(Option::None, Some("high")), Unknown);
    assert_eq!(
        gcp::map_impact(Some("SERVICE_OUTAGE"), Option::None),
        Unknown
    );

    assert_eq!(
        gcp::map_status(true, Some("SERVICE_OUTAGE")),
        Status::Resolved
    );
    assert_eq!(gcp::map_status(false, Some("AVAILABLE")), Status::Resolved);
    assert_eq!(
        gcp::map_status(false, Some("SERVICE_DISRUPTION")),
        Status::Identified
    );
    assert_eq!(
        gcp::map_status(false, Some("SOMETHING_ELSE")),
        Status::Unknown
    );
    assert_eq!(gcp::map_status(false, Option::None), Status::Unknown);
}

#[test]
fn gcp_malformed_duplicate_oversized_and_hostile() {
    assert_eq!(
        code(run("gcp_incidents", "", b"{\"incidents\":[]}")),
        "malformed"
    );
    assert_eq!(
        code(run("gcp_incidents", "", b"[{\"id\":\"x\"}]")),
        "malformed"
    ); // no external_desc
    assert_eq!(
        code(run("gcp_incidents", "", b"[{\"id\":\"x\",")),
        "malformed"
    );

    let base: Value = serde_json::from_slice(&fixture("gcp_incidents.json")).unwrap();
    let mut v = base.clone();
    v[1]["id"] = json!("Zx9Qk3LmT2");
    assert_eq!(
        code(run("gcp_incidents", "", &serde_json::to_vec(&v).unwrap())),
        "duplicate_id"
    );

    let limits = Limits {
        incidents_max: 4,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with(
            "gcp_incidents",
            "",
            &fixture("gcp_incidents.json"),
            &limits
        )),
        "too_many_records"
    );

    let mut v = base.clone();
    v[0]["external_desc"] = json!(format!(
        "\u{2066}\u{202e}desrever\u{2069} <a href=\"javascript:x\">click</a>\u{9}{}",
        "汉".repeat(2000)
    ));
    v[0]["affected_products"] =
        json!([{"title": "Prod\u{1b}]0;title\u{7}uct"}, {"title": "\u{202e}"}]);
    let out = run("gcp_incidents", "", &serde_json::to_vec(&v).unwrap()).unwrap();
    let s = status_of(&out[0]);
    assert!(s.name.starts_with("desrever <a href="));
    assert!(s.name.len() <= 300 && s.name.ends_with('汉'));
    assert_eq!(s.components, vec!["Prod]0;titleuct"]);

    let mut v = base;
    v[0]["external_desc"] = json!("x\u{0}");
    assert_eq!(
        code(run("gcp_incidents", "", &serde_json::to_vec(&v).unwrap())),
        "nul_byte"
    );
}
