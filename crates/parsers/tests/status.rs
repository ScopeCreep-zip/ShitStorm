//! Statuspage v2 and Google Cloud incident feeds.

pub mod common;

use common::{code, fixture, run, run_with};
use serde_json::{Value, json};
use station_contracts::observation::{IncidentState as State, Outage, Payload};
use station_parsers::Limits;
use station_parsers::adapters::{gcp, statuspage};

fn outage(o: &station_contracts::observation::Observation) -> &Outage {
    match &o.payload {
        Payload::Outage(s) => s,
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
    let s = outage(o);
    assert_eq!(s.title, "Elevated API error rates");
    assert_eq!(s.provider, "Example");
    assert_eq!(s.state, State::Identified);
    assert_eq!(s.update_at, "2026-12-09T17:52:44Z");
    assert_eq!(s.components, vec!["API Requests", "Webhooks"]);
    assert_eq!(s.url.as_deref(), Some("https://stspg.io/abc123"));
    // The provider's own rating is carried as its label; no cause is stated.
    assert_eq!(
        (s.observed_impact.as_deref(), s.cause.as_deref()),
        (Some("major"), None)
    );
    assert_eq!(s.region_ids, Vec::<String>::new());

    let s = outage(&out[1]);
    assert_eq!(s.state, State::Monitoring);
    // Offsets are normalised to UTC.
    assert_eq!(out[1].event_at.as_deref(), Some("2026-12-09T17:00:00Z"));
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
    assert_eq!(outage(&out[0]).state, State::Investigating);
    assert_eq!(outage(&out[1]).state, State::Resolved);
    assert_eq!(outage(&out[1]).update_at, "2026-12-07T12:00:00Z");
    assert_eq!(outage(&out[2]).state, State::Resolved); // postmortem
    // Values outside the documented enumeration are Unknown, never guessed.
    assert_eq!(outage(&out[3]).state, State::Unknown);
    // The start falls back to created_at.
    assert_eq!(out[3].event_at.as_deref(), Some("2026-12-09T16:00:00Z"));
    // Ratings outside minor/major/critical ("none", "severe") stay null.
    let ratings: Vec<Option<&str>> = out
        .iter()
        .map(|o| outage(o).observed_impact.as_deref())
        .collect();
    assert_eq!(ratings, vec![Some("critical"), None, Some("major"), None]);
}

#[test]
fn statuspage_enum_mapping_is_exact() {
    for (s, expected) in [
        ("investigating", State::Investigating),
        ("identified", State::Identified),
        ("monitoring", State::Monitoring),
        ("resolved", State::Resolved),
        ("postmortem", State::Resolved),
        ("scheduled", State::Scheduled),
        ("in_progress", State::Unknown),
        ("Investigating", State::Unknown),
        ("", State::Unknown),
    ] {
        assert_eq!(statuspage::map_status(Some(s)), expected, "{s}");
    }
    assert_eq!(statuspage::map_status(None), State::Unknown);
}

fn summary() -> Value {
    serde_json::from_slice(&fixture("statuspage_summary.json")).unwrap()
}

#[test]
fn statuspage_malformed_duplicate_and_oversized() {
    assert_eq!(code(run("statuspage", "", b"[]")), "malformed");
    assert_eq!(
        code(run("statuspage", "", b"{\"page\":{\"name\":\"P\"}}")),
        "malformed"
    ); // no incidents array
    assert_eq!(
        code(run("statuspage", "", b"{\"incidents\":[]}")),
        "malformed"
    ); // no page name
    assert_eq!(
        code(run(
            "statuspage",
            "",
            b"{\"page\":{\"name\":\"P\"},\"incidents\":[{\"id\":\"x\"}]}"
        )),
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
    let s = outage(&out[0]);
    assert!(s.title.starts_with("Outage <img src=x"));
    assert_eq!(s.title.len(), 300);
    assert_eq!(s.components.len(), 64);
    assert!(
        s.components
            .iter()
            .all(|c| c.len() <= 200 && c.starts_with("Component "))
    );
    // An unreadable update time is not used: the latest readable provider
    // time (creation) stands in its place, never a guess.
    assert_eq!(s.update_at, "2026-12-09T17:31:10Z");
    // An incident with no readable time at all cannot be placed.
    let mut v = summary();
    for key in ["updated_at", "created_at", "started_at"] {
        v["incidents"][0][key] = json!("not a time");
    }
    assert_eq!(
        code(run("statuspage", "", &serde_json::to_vec(&v).unwrap())),
        "invalid_field"
    );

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

    let open = outage(&out[0]);
    assert_eq!(open.state, State::Identified);
    assert_eq!(open.provider, "Google Cloud");
    assert_eq!(
        open.title,
        "Elevated error rates for Example Compute in us-central1"
    );
    assert_eq!(
        open.components,
        vec!["Example Compute", "Example Networking"]
    );
    assert_eq!(out[0].event_at.as_deref(), Some("2026-12-09T15:10:00Z"));
    assert_eq!(open.update_at, "2026-12-09T17:45:02Z");
    assert_eq!(out[0].revision, "2026-12-09T17:45:02Z");

    let closed = outage(&out[1]);
    assert_eq!(closed.state, State::Resolved);
    assert_eq!(closed.update_at, "2026-12-08T03:40:00Z");
    // Unobserved enum values map to Unknown.
    assert_eq!(outage(&out[3]).state, State::Unknown);
}

#[test]
fn gcp_state_mapping() {
    assert_eq!(
        gcp::map_status(true, Some("SERVICE_OUTAGE")),
        State::Resolved
    );
    assert_eq!(gcp::map_status(false, Some("AVAILABLE")), State::Resolved);
    assert_eq!(
        gcp::map_status(false, Some("SERVICE_DISRUPTION")),
        State::Identified
    );
    assert_eq!(
        gcp::map_status(false, Some("SOMETHING_ELSE")),
        State::Unknown
    );
    assert_eq!(gcp::map_status(false, Option::None), State::Unknown);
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
    let s = outage(&out[0]);
    assert!(s.title.starts_with("desrever <a href="));
    assert!(s.title.len() <= 300 && s.title.ends_with('汉'));
    assert_eq!(s.components, vec!["Prod]0;titleuct"]);

    let mut v = base;
    v[0]["external_desc"] = json!("x\u{0}");
    assert_eq!(
        code(run("gcp_incidents", "", &serde_json::to_vec(&v).unwrap())),
        "nul_byte"
    );
}

/// Cloudflare's unresolved incidents as served on 2026-12-10: each
/// incident's components carry their live status. Every one was degraded
/// performance, which the station must not turn into an outage.
#[test]
fn statuspage_component_status_travels_in_a_sidecar() {
    use station_contracts::extension::{ComponentStatus, Facts};
    use station_parsers::Output;

    let body = fixture("statuspage_unresolved_cloudflare.json");
    let mut receipt =
        common::receipt_for("cloudflare_status", "statuspage", "service impact", &body);
    receipt.retrieved_at = "2026-12-10T15:01:00Z".into();
    let out = station_parsers::parse_outputs(&body, &receipt, &Limits::default()).unwrap();
    let mut pairs = Vec::new();
    let mut last = None;
    for o in out {
        match o {
            Output::Observation(obs) => last = Some(obs),
            Output::Extension(ext) => {
                let obs = last.as_ref().expect("a sidecar follows its observation");
                assert_eq!((&ext.record_id, &ext.digest), (&obs.record_id, &obs.digest));
                let Facts::Components { components } = ext.facts else {
                    panic!("kind");
                };
                pairs.push((obs.record_id.clone(), components));
            }
            Output::NetworkCountries(_) => panic!("a status page answers no network lookup"),
        }
    }
    let beirut = &pairs.iter().find(|(id, _)| id == "fcxza02y1yhq").unwrap().1;
    assert_eq!(beirut.len(), 1);
    assert_eq!(beirut[0].name, "Beirut, Lebanon - (BEY)");
    assert_eq!(beirut[0].status, ComponentStatus::DegradedPerformance);
    assert_eq!(pairs.len(), 3);
    assert!(
        pairs
            .iter()
            .flat_map(|(_, c)| c)
            .all(|c| !c.status.is_outage())
    );

    // A status outside the documented set is not carried; with none left
    // there is no sidecar at all.
    let mut v: Value = serde_json::from_slice(&body).unwrap();
    for inc in v["incidents"].as_array_mut().unwrap() {
        for c in inc["components"].as_array_mut().unwrap() {
            c["status"] = json!("on_fire");
        }
    }
    let body = serde_json::to_vec(&v).unwrap();
    let out = station_parsers::parse_outputs(&body, &receipt, &Limits::default()).unwrap();
    assert!(out.iter().all(|o| matches!(o, Output::Observation(_))));
    assert_eq!(out.len(), 3);
}
