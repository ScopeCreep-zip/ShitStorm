//! GitHub advisories, Radar outage annotations, GDELT timelines, dispatch.

pub mod common;

use common::{code, fixture, run, run_with};
use serde_json::{Value, json};
use station_contracts::observation::{Payload, Remediation};
use station_parsers::Limits;

fn value(name: &str) -> Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

#[test]
fn github_happy_path() {
    let out = run(
        "github_advisory",
        "affected packages",
        &fixture("github_advisories.json"),
    )
    .unwrap();
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "GHSA-abcd-1234-efgh",
            "GHSA-abcd-1234-efgh/npm/example-package/0",
            "GHSA-abcd-1234-efgh/npm/example-package/1",
            "GHSA-abcd-1234-efgh/pip/example-bindings/0",
            // the withdrawn advisory is a revision marked withdrawn
            "GHSA-wxyz-5678-mnop",
            "GHSA-wxyz-5678-mnop/go/example.org/mod/0",
            "GHSA-qrst-9012-uvwx",
            "GHSA-qrst-9012-uvwx/rust/example-crate/0",
        ]
    );
    let Payload::Advisory(a) = &out[0].payload else {
        panic!("kind")
    };
    assert_eq!(a.title, "example-package vulnerable to prototype pollution");
    assert_eq!(
        a.url.as_deref(),
        Some("https://github.com/advisories/GHSA-abcd-1234-efgh")
    );
    assert_eq!(a.cve_ids, vec!["CVE-2026-30001"]);
    assert_eq!(out[0].revision, "2026-12-09T11:30:00Z");
    assert_eq!(out[0].published_at.as_deref(), Some("2026-12-09T10:00:00Z"));

    let Payload::Vendor(f) = &out[1].payload else {
        panic!("kind")
    };
    assert_eq!(
        (f.vendor.as_str(), f.product.as_str()),
        ("npm", "example-package")
    );
    assert_eq!(f.fixed_version.as_deref(), Some("2.4.1"));
    assert_eq!(f.remediation, Remediation::VendorFix);
    assert_eq!(f.advisory_id, "GHSA-abcd-1234-efgh");
    let Payload::Vendor(f) = &out[2].payload else {
        panic!("kind")
    };
    assert_eq!(f.fixed_version.as_deref(), Some("1.9.9"));
    // No stated patched version is unknown, not "no fix".
    let Payload::Vendor(f) = &out[3].payload else {
        panic!("kind")
    };
    assert_eq!(
        (f.fixed_version.as_deref(), f.remediation),
        (None, Remediation::Unknown)
    );
    assert!(!serde_json::to_string(&out).unwrap().contains("Never read"));
    let (Payload::Advisory(w), Payload::Vendor(wf)) = (&out[4].payload, &out[5].payload) else {
        panic!("kind")
    };
    assert!(w.withdrawn && wf.withdrawn);
    assert!(!a.withdrawn && !f.withdrawn);
    assert!(out[4].revision.starts_with("withdrawn:"));
}

#[test]
fn github_malformed_duplicate_oversized_and_unknown_types() {
    assert_eq!(
        code(run(
            "github_advisory",
            "",
            b"{\"message\":\"API rate limit exceeded\"}"
        )),
        "malformed"
    );
    assert_eq!(
        code(run(
            "github_advisory",
            "",
            b"[{\"ghsa_id\":\"GHSA-abcd-1234-efgh\"}]"
        )),
        "malformed"
    );
    assert_eq!(code(run("github_advisory", "", b"[")), "malformed");

    let mut v = value("github_advisories.json");
    v[2]["ghsa_id"] = json!("GHSA-abcd-1234-efgh");
    assert_eq!(code(run("github_advisory", "", &bytes(&v))), "duplicate_id");
    for bad in [
        "GHSA-ABCD-1234-efgh",
        "GHSA-abcd-1234",
        "CVE-2026-0001",
        "GHSA-abcd-1234-efgh-ijkl",
        "GHSA-ab/d-1234-efgh",
    ] {
        let mut v = value("github_advisories.json");
        v[0]["ghsa_id"] = json!(bad);
        assert_eq!(
            code(run("github_advisory", "", &bytes(&v))),
            "invalid_field",
            "{bad}"
        );
    }
    let mut v = value("github_advisories.json");
    v[0]["cve_id"] = json!("CVE-2026-1");
    assert_eq!(
        code(run("github_advisory", "", &bytes(&v))),
        "invalid_field"
    );

    let limits = Limits {
        advisories_max: 2,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with(
            "github_advisory",
            "",
            &fixture("github_advisories.json"),
            &limits
        )),
        "too_many_records"
    );

    // Unreviewed, malware and unrecognised types are not emitted.
    for kind in ["unreviewed", "malware", "sponsored"] {
        let mut v = value("github_advisories.json");
        v[0]["type"] = json!(kind);
        let out = run("github_advisory", "", &bytes(&v)).unwrap();
        assert!(
            out.iter().all(|o| !o.record_id.starts_with("GHSA-abcd")),
            "{kind}"
        );
        // The withdrawn advisory and the third one remain, two records each.
        assert_eq!(out.len(), 4);
    }
}

#[test]
fn github_hostile_strings() {
    let mut v = value("github_advisories.json");
    v[0]["summary"] = json!(format!("\u{202e}summary\u{0008} {}", "s".repeat(1000)));
    v[0]["html_url"] = json!("javascript:alert(1)");
    v[0]["vulnerabilities"][0]["package"]["name"] = json!(format!("@scope/{}", "n".repeat(600)));
    v[0]["vulnerabilities"][0]["first_patched_version"] =
        json!(format!("1.0.0\u{202e}\n{}", "9".repeat(200)));
    v[0]["vulnerabilities"][2]["package"]["name"] = json!("\u{200f}\t");
    let out = run("github_advisory", "", &bytes(&v)).unwrap();
    let Payload::Advisory(a) = &out[0].payload else {
        panic!("kind")
    };
    assert!(a.title.starts_with("summary sss") && a.title.len() <= 300);
    assert_eq!(a.url, None);
    let Payload::Vendor(f) = &out[1].payload else {
        panic!("kind")
    };
    assert_eq!(f.product.len(), 200);
    assert!(
        f.fixed_version.as_deref().unwrap().starts_with("1.0.0 999")
            && f.fixed_version.as_deref().unwrap().len() <= 64
    );
    assert!(out[1].record_id.len() <= 256);
    // The package whose name is empty after cleaning is skipped.
    assert!(out.iter().all(|o| !o.record_id.contains("/pip/")));

    let mut v = value("github_advisories.json");
    v[0]["summary"] = json!("a\u{0}");
    assert_eq!(code(run("github_advisory", "", &bytes(&v))), "nul_byte");
}

#[test]
fn radar_happy_path_and_unknown_enums() {
    let out = run(
        "radar_outages",
        "aggregate telemetry",
        &fixture("radar_outages.json"),
    )
    .unwrap();
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    // The PLATFORM annotation names no network or location and is left out.
    assert_eq!(
        ids,
        vec!["1201:IQ", "1200:AS64500", "1200:AS64501", "1199:US"]
    );

    let Payload::Outage(o) = &out[0].payload else {
        panic!("kind")
    };
    assert_eq!(
        (
            o.entity_type.as_str(),
            o.entity_code.as_str(),
            o.entity_name.as_str()
        ),
        ("country", "IQ", "Iraq")
    );
    assert_eq!(o.scope.as_deref(), Some("nationwide"));
    assert_eq!(o.cause.as_deref(), Some("government_directed"));
    assert_eq!(o.started_at.as_deref(), Some("2026-12-09T04:00:00Z"));
    assert_eq!(o.ended_at, None);
    assert_eq!(out[0].revision, "open");
    assert_eq!(out[0].event_at.as_deref(), Some("2026-12-09T04:00:00Z"));

    let Payload::Outage(n) = &out[1].payload else {
        panic!("kind")
    };
    assert_eq!(
        (
            n.entity_type.as_str(),
            n.entity_code.as_str(),
            n.entity_name.as_str()
        ),
        ("network", "AS64500", "EXAMPLE-NET")
    );
    assert_eq!(n.cause.as_deref(), Some("cable_cut"));
    assert_eq!(n.ended_at.as_deref(), Some("2026-12-08T10:30:00Z"));
    let Payload::Outage(n2) = &out[2].payload else {
        panic!("kind")
    };
    assert_eq!(n2.entity_name, "AS64501"); // no provider name: the code stands in

    // Unknown type and cause are None, never guessed.
    let Payload::Outage(u) = &out[3].payload else {
        panic!("kind")
    };
    assert_eq!(
        (
            u.entity_type.as_str(),
            u.scope.as_deref(),
            u.cause.as_deref()
        ),
        ("region", None, None)
    );
    assert!(!serde_json::to_string(&out).unwrap().contains("Never read"));
}

#[test]
fn radar_malformed_duplicate_oversized_and_hostile() {
    assert_eq!(code(run("radar_outages", "", b"{\"success\":false,\"errors\":[{\"code\":10000,\"message\":\"Authentication error\"}]}")), "malformed");
    assert_eq!(
        code(run("radar_outages", "", b"{\"success\":true}")),
        "malformed"
    );
    assert_eq!(code(run("radar_outages", "", b"[]")), "malformed");

    let mut v = value("radar_outages.json");
    v["result"]["annotations"][1]["id"] = json!("1201");
    assert_eq!(code(run("radar_outages", "", &bytes(&v))), "duplicate_id");

    let limits = Limits {
        outages_max: 3,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with(
            "radar_outages",
            "",
            &fixture("radar_outages.json"),
            &limits
        )),
        "too_many_records"
    );

    for (path, bad) in [
        ("locations", json!(["iq"])),
        ("locations", json!(["IRQ"])),
        ("locations", json!(["../"])),
        ("endDate", json!("later")),
        ("id", json!({"a": 1})),
    ] {
        let mut v = value("radar_outages.json");
        v["result"]["annotations"][0][path] = bad;
        assert_eq!(
            code(run("radar_outages", "", &bytes(&v))),
            "invalid_field",
            "{path}"
        );
    }
    let mut v = value("radar_outages.json");
    v["result"]["annotations"][1]["asns"] = json!([0]);
    assert_eq!(code(run("radar_outages", "", &bytes(&v))), "invalid_field");

    let mut v = value("radar_outages.json");
    v["result"]["annotations"][0]["locationsDetails"][0]["name"] =
        json!(format!("\u{202e}qarI\u{7} <b>{}</b>", "x".repeat(900)));
    v["result"]["annotations"][0]["id"] = json!(1201); // numeric ids are accepted
    let out = run("radar_outages", "", &bytes(&v)).unwrap();
    let Payload::Outage(o) = &out[0].payload else {
        panic!("kind")
    };
    assert!(o.entity_name.starts_with("qarI <b>x") && o.entity_name.len() <= 200);
    assert_eq!(out[0].record_id, "1201:IQ");

    let mut v = value("radar_outages.json");
    v["result"]["annotations"][0]["locationsDetails"][0]["name"] = json!("\u{0}");
    assert_eq!(code(run("radar_outages", "", &bytes(&v))), "nul_byte");
}

#[test]
fn gdelt_happy_path_skips_zero_denominator_and_open_bin() {
    let out = run(
        "gdelt",
        "media attention",
        &fixture("gdelt_timelinevolraw.json"),
    )
    .unwrap();
    // 16:30 has norm 0; 17:00 would end at 17:15, but 18:00 retrieval closes it.
    let rows: Vec<(String, u64, u64)> = out
        .iter()
        .map(|o| match &o.payload {
            Payload::Media(m) => {
                assert_eq!(m.query_id, "src");
                (
                    format!("{}..{}", m.interval_start, m.interval_end),
                    m.matched,
                    m.total,
                )
            }
            _ => panic!("kind"),
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            (
                "2026-12-09T16:00:00Z..2026-12-09T16:15:00Z".to_string(),
                12,
                3456
            ),
            (
                "2026-12-09T16:15:00Z..2026-12-09T16:30:00Z".to_string(),
                0,
                3120
            ),
            (
                "2026-12-09T16:45:00Z..2026-12-09T17:00:00Z".to_string(),
                7,
                2890
            ),
            (
                "2026-12-09T17:00:00Z..2026-12-09T17:15:00Z".to_string(),
                3,
                911
            ),
        ]
    );
    assert_eq!(out[0].record_id, "src:2026-12-09T16:00:00Z");
    assert_eq!(out[0].observed_at.as_deref(), Some("2026-12-09T16:00:00Z"));

    // A bin whose interval had not closed at retrieval time is withheld.
    let mut v = value("gdelt_timelinevolraw.json");
    v["timeline"][0]["data"]
        .as_array_mut()
        .unwrap()
        .push(json!({"date": "20261209T174500Z", "value": 1, "norm": 5}));
    v["timeline"][0]["data"].as_array_mut().unwrap().insert(
        4,
        json!({"date": "20261209T170000Z", "value": 1, "norm": 5}),
    );
    v["timeline"][0]["data"].as_array_mut().unwrap().remove(5);
    v["timeline"][0]["data"].as_array_mut().unwrap().insert(
        5,
        json!({"date": "20261209T171500Z", "value": 1, "norm": 5}),
    );
    v["timeline"][0]["data"].as_array_mut().unwrap().insert(
        6,
        json!({"date": "20261209T173000Z", "value": 1, "norm": 5}),
    );
    v["timeline"][0]["data"]
        .as_array_mut()
        .unwrap()
        .push(json!({"date": "20261209T180000Z", "value": 9, "norm": 9}));
    let out = run("gdelt", "", &bytes(&v)).unwrap();
    assert!(
        out.iter()
            .all(|o| o.record_id != "src:2026-12-09T18:00:00Z")
    );
    assert_eq!(out.last().unwrap().record_id, "src:2026-12-09T17:45:00Z");
}

#[test]
fn gdelt_malformed_duplicate_and_oversized() {
    assert_eq!(
        code(run(
            "gdelt",
            "",
            b"Please limit requests to one every 5 seconds"
        )),
        "malformed"
    );
    assert_eq!(code(run("gdelt", "", b"{}")), "malformed");
    assert_eq!(code(run("gdelt", "", b"{\"timeline\":[]}")), "malformed");
    assert_eq!(
        code(run(
            "gdelt",
            "",
            b"{\"timeline\":[{\"data\":[{\"date\":\"20261209T160000Z\",\"value\":1,\"norm\":2}]}]}"
        )),
        "malformed"
    );

    let edit = |f: &dyn Fn(&mut Value)| {
        let mut v = value("gdelt_timelinevolraw.json");
        f(&mut v);
        code(run("gdelt", "", &bytes(&v)))
    };
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][1]["date"] = json!("20261209T160000Z")),
        "duplicate_id"
    );
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][1]["date"] = json!("20261209T162000Z")),
        "malformed"
    ); // uneven spacing
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][1]["date"] = json!("2026-12-09 16:15")),
        "invalid_field"
    );
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][0]["value"] = json!(-1)),
        "invalid_field"
    );
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][0]["value"] = json!(1.5)),
        "invalid_field"
    );
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][0]["norm"] = json!("3456")),
        "invalid_field"
    );
    assert_eq!(
        edit(&|v| v["timeline"][0]["data"][0]["value"] = json!(99999)),
        "invalid_field"
    ); // matched > total
    assert_eq!(
        edit(&|v| {
            let extra = v["timeline"][0].clone();
            v["timeline"].as_array_mut().unwrap().push(extra);
        }),
        "malformed"
    );

    let limits = Limits {
        timeline_max_bins: 4,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with(
            "gdelt",
            "",
            &fixture("gdelt_timelinevolraw.json"),
            &limits
        )),
        "too_many_records"
    );
}

#[test]
fn unknown_adapters_are_refused_with_a_reason() {
    for adapter in ["unresolved", "nvd", "osv", "ioda", "ripe", "deps", "radar"] {
        let err = run(adapter, "", b"{}").unwrap_err();
        assert_eq!(err.code, "unsupported_adapter", "{adapter}");
        assert!(err.detail.contains(adapter));
    }
}
