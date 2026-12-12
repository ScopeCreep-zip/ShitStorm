//! CVE records asked for by id. CVE-2026-145693 aired with no CVSS score
//! although its CNA (Microsoft) scored it 9.3: the station held no record,
//! because the hourly delta release never carried the CVE. The newsroom
//! names such CVEs in `spool/lookups/cve-records.json`; the broker fetches
//! each record from the lookup's own origin, without the source's token.

pub mod support;

use serde_json::json;
use station_acquisition::broker::Outcome;
use station_acquisition::timeutil;
use station_contracts::lookups::CVE_LOOKUPS_PATH;
use support::*;

#[test]
fn wanted_records_are_fetched_once_per_interval_without_the_token() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |r| match r.path() {
        p if p.starts_with("/api/cve/CVE-") => Reply::json(&format!(
            r#"{{"dataType":"CVE_RECORD","cveMetadata":{{"cveId":"{}"}}}}"#,
            &p["/api/cve/".len()..]
        )),
        _ => Reply::status(404),
    });
    let src = with(
        source("cve", &server, "/releases/latest"),
        &json!({
            "adapter": "cve_release",
            "poll_minutes": 60,
            "role": "vulnerability identity",
            "credential": {"required": false, "header": "Authorization", "prefix": "Bearer "},
            "lookup": {
                "url": server.url("/api/cve/{id}"),
                "allowed_origin": server.origin,
                "adapter": "cve_record",
                "accept": ["application/json"]
            }
        }),
    );
    let state = TempDir::new("cve-lookups");
    let creds = TempDir::new("cve-lookups-creds");
    std::fs::write(creds.0.join("cve"), "ghp_token_for_github_only\n").unwrap();
    let broker = broker_with(&pki, &state, &[src], budgets(), Some(&creds.0));
    let wanted = state.0.join(CVE_LOOKUPS_PATH);
    std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
    std::fs::write(
        &wanted,
        json!({"version": 1, "cve_ids": ["CVE-2026-145693", "CVE-2026-80325", "../../x"]})
            .to_string(),
    )
    .unwrap();

    let t = timeutil::parse_rfc3339("2026-12-10T06:00:00Z").unwrap();
    let reports = broker.run_lookups(t);
    assert_eq!(reports.len(), 2, "{reports:?}");
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Fetched { .. })),
        "{reports:?}"
    );
    let paths: Vec<String> = server
        .requests()
        .iter()
        .map(|r| r.path().to_string())
        .collect();
    assert_eq!(
        paths,
        ["/api/cve/CVE-2026-145693", "/api/cve/CVE-2026-80325"]
    );
    assert!(
        server
            .requests()
            .iter()
            .all(|r| r.header("authorization").is_none()),
        "the source's token goes to its own origin's release API only"
    );
    // Spooled under the owning source, for the record parser.
    let receipts: Vec<String> = spooled(&state, "cve")
        .into_iter()
        .filter(|f| f.ends_with(".receipt.json"))
        .collect();
    assert_eq!(receipts.len(), 2);
    for r in &receipts {
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(state.0.join(r)).unwrap()).unwrap();
        assert_eq!(
            (v["source_id"].as_str(), v["adapter"].as_str()),
            (Some("cve"), Some("cve_record"))
        );
    }

    // Within the source's poll interval nothing is asked again; after it,
    // a record still wanted is.
    assert_eq!(
        broker.run_lookups(t + time::Duration::minutes(5)),
        [] as [station_acquisition::broker::SourceReport; 0]
    );
    std::fs::write(
        &wanted,
        json!({"version": 1, "cve_ids": ["CVE-2026-80325"]}).to_string(),
    )
    .unwrap();
    let later = broker.run_lookups(t + time::Duration::minutes(61));
    assert_eq!(later.len(), 1);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn enrichment_lookups_ask_for_every_card_by_query_and_keep_their_spacing() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |r| {
        if r.target.ends_with("CVE-2025-3248") {
            Reply::status(404)
        } else if r.path().starts_with("/rest/json/cves/2.0") {
            Reply::json(r#"{"format":"NVD_CVE","vulnerabilities":[]}"#)
        } else {
            Reply::status(404)
        }
    });
    let src = with(
        source("nvd", &server, "/rest/json/cves/2.0"),
        &json!({
            "adapter": "nvd",
            "poll_minutes": 120,
            "role": "severity enrichment",
            "endpoint_status": "needs_parameters",
            "lookup": {
                "url": server.url("/rest/json/cves/2.0?cveId={id}"),
                "allowed_origin": server.origin,
                "adapter": "nvd",
                "accept": ["application/json"],
                "spacing_seconds": 6
            }
        }),
    );
    let state = TempDir::new("nvd-lookups");
    let broker = broker_with(&pki, &state, &[src], budgets(), None);
    let wanted = state.0.join(CVE_LOOKUPS_PATH);
    std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
    std::fs::write(
        &wanted,
        json!({"version": 1, "cve_ids": [],
               "enrich_ids": ["CVE-2026-144435", "CVE-2025-3248"]})
        .to_string(),
    )
    .unwrap();

    let t = timeutil::parse_rfc3339("2026-12-11T02:00:00Z").unwrap();
    // The source's own URL needs parameters and is never polled; its
    // lookup is, one record per spacing.
    assert_eq!(
        broker
            .run_cycle(t, None)
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Fetched { .. }))
            .count(),
        0
    );
    assert_eq!(broker.run_lookups(t).len(), 1);
    assert_eq!(broker.run_lookups(t + time::Duration::seconds(3)).len(), 0);
    // A record the provider does not hold is an answer, not a failure.
    let missing = broker.run_lookups(t + time::Duration::seconds(6));
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].outcome, Outcome::NotHeld);
    assert_eq!(
        broker.run_lookups(t + time::Duration::seconds(12)).len(),
        0,
        "both asked"
    );
    let paths: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    assert_eq!(
        paths,
        [
            "/rest/json/cves/2.0?cveId=CVE-2026-144435",
            "/rest/json/cves/2.0?cveId=CVE-2025-3248"
        ]
    );
}

#[test]
fn osv_is_asked_for_each_card_and_its_aliases_and_nvd_for_the_card_only() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let enrich = |id: &str, path: &str, url: &str| {
        with(
            source(id, &server, path),
            &json!({
                "adapter": id,
                "poll_minutes": 1440,
                "role": "affected packages",
                "endpoint_status": "needs_parameters",
                "lookup": {
                    "url": server.url(url),
                    "allowed_origin": server.origin,
                    "adapter": id,
                    "accept": ["application/json"]
                }
            }),
        )
    };
    let sources = [
        enrich("osv", "/v1/vulns", "/v1/vulns/{id}"),
        enrich(
            "nvd",
            "/rest/json/cves/2.0",
            "/rest/json/cves/2.0?cveId={id}",
        ),
    ];
    let state = TempDir::new("osv-aliases");
    let broker = broker_with(&pki, &state, &sources, budgets(), None);
    let wanted = state.0.join(CVE_LOOKUPS_PATH);
    std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
    std::fs::write(
        &wanted,
        json!({"version": 1, "cve_ids": [],
               "enrich_ids": ["CVE-2025-3248"],
               "osv_alias_ids": ["GHSA-rvqx-wpfh-mfx7", "PYSEC-2025-36", "../admin"]})
        .to_string(),
    )
    .unwrap();
    broker.run_lookups(timeutil::parse_rfc3339("2026-12-11T02:00:00Z").unwrap());
    let mut paths: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "/rest/json/cves/2.0?cveId=CVE-2025-3248",
            "/v1/vulns/CVE-2025-3248",
            "/v1/vulns/GHSA-rvqx-wpfh-mfx7",
            "/v1/vulns/PYSEC-2025-36",
        ]
    );
}
