//! Resolver contract steps the derivation tests cannot reach directly:
//! firsthand proximity in the ranking, and rejection of withdrawn and
//! out-of-scope evidence (02 "Resolver contract").

use std::fs;
use std::path::Path;

use station_contracts::observation::*;
use station_newsroom::Config;
use station_newsroom::resolver::{Candidate, Domain, Rejection, resolve, resolve_for};
use station_newsroom::store::StoredObservation;
use station_newsroom::timeutil::{HOUR, MINUTE, format_rfc3339, parse_rfc3339};
use station_newsroom::util::sha256_hex;

fn cfg() -> Config {
    let source = |id: &str, role: &str, group: &str| {
        serde_json::json!({"id": id, "role": role, "poll_minutes": 30, "live_enabled": true,
            "attribution": {"display_name": id, "spoken_name": id, "publisher_group": group}})
    };
    let registry = serde_json::json!({"version": "test", "sources": [
        source("vendor", "advisory discovery", "vendor"),
        source("osv", "affected packages", "osv"),
        source("press", "media discovery", "press"),
    ]})
    .to_string();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |rel: &str| fs::read_to_string(root.join(rel)).unwrap();
    Config::from_json(
        &registry,
        &read("intelligence/impact-policy.json"),
        &read("intelligence/provenance-policy.json"),
        &read("config/runtime-profile.json"),
    )
    .unwrap()
}

fn fix(id: i64, source: &str, cve: &str, published: i64, withdrawn: bool) -> StoredObservation {
    let payload = Payload::Vulnerability(Vulnerability {
        id: format!("{source}-1"),
        aliases: vec![cve.into()],
        state: if withdrawn {
            RecordState::Withdrawn
        } else {
            RecordState::Published
        },
        description: None,
        affected: vec![Affected {
            ecosystem: None,
            vendor: Some("Acme".into()),
            product: "Thing".into(),
            version_text: None,
            status: AffectedStatus::Affected,
            fixed_version: Some("1.2.3".into()),
        }],
        severity: Vec::new(),
        references: Vec::new(),
    });
    StoredObservation {
        id,
        first_received: published + MINUTE,
        last_received: published + MINUTE,
        superseded: false,
        tombstone: false,
        facts: Vec::new(),
        obs: Observation {
            schema_version: OBSERVATION_SCHEMA_VERSION,
            source_id: source.into(),
            record_id: format!("{source}-1"),
            revision: "1".into(),
            received_at: format_rfc3339(published + MINUTE),
            event_at: None,
            published_at: Some(format_rfc3339(published)),
            observed_at: None,
            effective_date: None,
            digest: sha256_hex(&serde_json::to_vec(&payload).unwrap()),
            payload,
        },
    }
}

fn candidates(rows: &[StoredObservation]) -> Vec<Candidate<'_>> {
    rows.iter()
        .map(|obs| Candidate {
            priority: 0,
            domain: Domain::Attributed,
            obs,
        })
        .collect()
}

fn t() -> i64 {
    parse_rfc3339("2026-12-09T12:00:00Z").unwrap()
}

#[test]
fn firsthand_evidence_outranks_newer_restatements() {
    let cfg = cfg();
    let rows = [
        fix(1, "press", "CVE-2026-0001", t() - 10 * MINUTE, false),
        fix(2, "osv", "CVE-2026-0001", t() - 20 * MINUTE, false),
        fix(3, "vendor", "CVE-2026-0001", t() - HOUR, false),
    ];
    let r = resolve(&cfg, &candidates(&rows), t(), 3);
    // Two are displayed (max_display_credits); the third is overflow.
    let order: Vec<&str> = r
        .credits
        .iter()
        .chain(&r.overflow)
        .map(|c| c.source_id.as_str())
        .collect();
    assert_eq!(order, ["vendor", "osv", "press"]);
    assert_eq!(r.origins, 3);
}

#[test]
fn withdrawn_and_out_of_scope_evidence_is_rejected_with_its_reason() {
    let cfg = cfg();
    let rows = [
        fix(1, "vendor", "CVE-2026-0001", t() - HOUR, true),
        fix(2, "osv", "CVE-2026-0002", t() - HOUR, false),
        fix(3, "press", "CVE-2026-0001", t() - HOUR, false),
    ];
    let r = resolve_for(&cfg, &candidates(&rows), Some("CVE-2026-0001"), t(), 2);
    let credited: Vec<&str> = r.credits.iter().map(|c| c.source_id.as_str()).collect();
    assert_eq!(credited, ["press"]);
    let mut reasons: Vec<Rejection> = r.rejected.iter().map(|(_, why)| *why).collect();
    reasons.sort_by_key(|r| r.code());
    assert_eq!(reasons, [Rejection::OutOfScope, Rejection::Withdrawn]);
    assert_eq!(Rejection::OutOfScope.code(), "outside_scope");
    assert_eq!(r.eligible, [3]);
}
