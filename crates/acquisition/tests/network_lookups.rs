//! The countries IODA relates a network to, asked for by AS number. The
//! radar listed network outages it could not place although IODA relates
//! most of them to one country; the newsroom names those networks in
//! `spool/lookups/networks.json`, and the broker asks IODA's entity query
//! for each, one request per spacing (docs/08 "Network outages placed by
//! country").

pub mod support;

use serde_json::json;
use station_acquisition::broker::Outcome;
use station_acquisition::timeutil;
use station_contracts::lookups::NETWORK_LOOKUPS_PATH;
use support::*;

#[test]
fn each_wanted_network_is_asked_for_by_number_one_per_spacing() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |r| {
        if r.path() == "/v2/entities/query" {
            Reply::json(&format!(
                r#"{{"type":"entities.lookup","requestParameters":{{"relatedTo":"{}"}},"data":[]}}"#,
                r.target.rsplit('=').next().unwrap_or_default()
            ))
        } else {
            Reply::status(404)
        }
    });
    let src = with(
        source("ioda_asn", &server, "/v2/outages/summary?entityType=asn"),
        &json!({
            "adapter": "ioda",
            "poll_minutes": 5,
            "role": "connectivity impact",
            "lookup": {
                "url": server.url("/v2/entities/query?entityType=country&relatedTo=asn/{id}"),
                "allowed_origin": server.origin,
                "adapter": "ioda_entities",
                "accept": ["application/json"],
                "spacing_seconds": 5
            }
        }),
    );
    let state = TempDir::new("network-lookups");
    let broker = broker_with(&pki, &state, &[src], budgets(), None);
    let wanted = state.0.join(NETWORK_LOOKUPS_PATH);
    std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
    std::fs::write(
        &wanted,
        json!({"version": 1, "asns": ["327934", "AS61317", "1&x=2", "61317"]}).to_string(),
    )
    .unwrap();

    let t = timeutil::parse_rfc3339("2026-12-11T19:00:00Z").unwrap();
    let first = broker.run_lookups(t);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(matches!(first[0].outcome, Outcome::Fetched { .. }));
    assert_eq!(first[0].source_id, "ioda_asn#327934");
    assert_eq!(broker.run_lookups(t + time::Duration::seconds(2)).len(), 0);
    assert_eq!(broker.run_lookups(t + time::Duration::seconds(5)).len(), 1);
    // Both asked; neither again within the source's poll interval.
    assert_eq!(broker.run_lookups(t + time::Duration::seconds(10)).len(), 0);
    let targets: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    assert_eq!(
        targets,
        [
            "/v2/entities/query?entityType=country&relatedTo=asn/327934",
            "/v2/entities/query?entityType=country&relatedTo=asn/61317"
        ]
    );
    let receipts: Vec<String> = spooled(&state, "ioda_asn")
        .into_iter()
        .filter(|f| f.ends_with(".receipt.json"))
        .collect();
    assert_eq!(receipts.len(), 2);
    for r in &receipts {
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(state.0.join(r)).unwrap()).unwrap();
        assert_eq!(
            (v["source_id"].as_str(), v["adapter"].as_str()),
            (Some("ioda_asn"), Some("ioda_entities"))
        );
    }
}

#[test]
fn a_lookup_url_may_carry_fixed_parameters_but_never_lets_the_id_add_one() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::status(404));
    let lookup = |url: &str| {
        with(
            source("ioda_asn", &server, "/v2/outages/summary?entityType=asn"),
            &json!({
                "adapter": "ioda",
                "role": "connectivity impact",
                "lookup": {
                    "url": server.url(url),
                    "allowed_origin": server.origin,
                    "adapter": "ioda_entities",
                    "accept": ["application/json"]
                }
            }),
        )
    };
    let registry_error = |source: &serde_json::Value| {
        station_acquisition::config::Registry::from_json(
            &json!({"version": "test", "sources": [source]}).to_string(),
        )
        .err()
    };
    assert_eq!(
        registry_error(&lookup("/q?entityType=country&relatedTo=asn/{id}")),
        None
    );
    for refused in [
        "/q?relatedTo=asn/{id}&entityType=country",
        "/q?entityType=&relatedTo={id}",
        "/q?entityType=a.b&relatedTo={id}",
        "/q?relatedTo={id}{id}",
    ] {
        assert!(registry_error(&lookup(refused)).is_some(), "{refused}");
    }
}
