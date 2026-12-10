//! The claim store (02 "Identity and evidence"): claims are committed with
//! the publication that carries them, a changed statement supersedes the
//! earlier claim, disagreement between origin families is recorded as
//! contested, and each claim names the rule that produced it.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use common::*;
use pipeline::Pipeline;
use station_contracts::observation::*;
use station_newsroom::claims::ClaimKind;
use station_newsroom::timeutil::{DAY, MINUTE, format_rfc3339};
use station_newsroom::{DATABASE_PATH, Store, ingest};

#[test]
fn claims_are_committed_with_their_publication_and_superseded_on_change() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let mut p = Pipeline::new("claims-supersede");
    p.deliver(
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            record("cve", "CVE-2026-0001", 9.8, t - 2 * DAY),
        ],
        t,
    );
    let first = p.publish(&cfg, t);
    let claims = p.store.publication_claims(first.revision).unwrap();
    let card = |claims: &[station_newsroom::claims::ClaimRecord]| {
        claims
            .iter()
            .find(|c| c.subject == "CVE-2026-0001" && c.predicate == "vulnerability_card")
            .unwrap()
            .clone()
    };
    let before = card(&claims);
    assert_eq!(before.kind, ClaimKind::External);
    assert_eq!(before.value["cvss_score"], 9.8);
    assert_ne!(before.evidence_ids, Vec::<String>::new());
    assert!(
        before.rule.ends_with(":vulnerability_card"),
        "{}",
        before.rule
    );
    assert_eq!(before.supersedes, None);
    let assessment = claims
        .iter()
        .find(|c| c.predicate == "cicm_assessment" && c.kind == ClaimKind::Derived)
        .unwrap();
    assert!(
        assessment
            .derived_by
            .as_deref()
            .unwrap()
            .contains("PacketWeather CICM")
    );

    // The same evidence again: the same claims, nothing superseded.
    let again = p.publish(&cfg, t + MINUTE);
    assert_eq!(
        card(&p.store.publication_claims(again.revision).unwrap()),
        before
    );

    p.deliver(
        &[record("cve", "CVE-2026-0001", 7.5, t + 5 * MINUTE)],
        t + 10 * MINUTE,
    );
    let revised = p.publish(&cfg, t + 11 * MINUTE);
    let after = card(&p.store.publication_claims(revised.revision).unwrap());
    assert_eq!(after.value["cvss_score"], 7.5);
    assert_eq!(after.supersedes.as_deref(), Some(before.claim_id.as_str()));
    // The earlier revision still answers for what it said.
    assert_eq!(
        card(&p.store.publication_claims(first.revision).unwrap()),
        before
    );
}

#[test]
fn disagreeing_origin_families_make_a_contested_claim_with_alternatives() {
    let cfg = config(&["kev", "cve", "nvd"]);
    let t = now();
    let mut p = Pipeline::new("claims-contested");
    p.deliver(
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            record("cve", "CVE-2026-0001", 9.8, t - 2 * DAY),
            record("nvd", "CVE-2026-0001", 7.5, t - 2 * DAY),
        ],
        t,
    );
    let publication = p.publish(&cfg, t);
    let claims = p.store.publication_claims(publication.revision).unwrap();
    let contested = claims.iter().find(|c| c.predicate == "cvss_score").unwrap();
    assert!(contested.contested);
    assert_eq!(contested.verification, "disputed");
    assert_eq!(contested.origins, 2, "{contested:?}");
    assert_eq!(contested.value["alternatives"].as_array().unwrap().len(), 2);
    assert!(
        contested.text.contains("CVE Program") && contested.text.contains("NIST NVD"),
        "{}",
        contested.text
    );
    // The card itself airs without the disputed value.
    assert_eq!(publication.views.vulnerabilities[0].cvss_score, None);
}

#[test]
fn a_receipt_keeps_its_public_locator_only() {
    let t = now();
    let state = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("claims-receipt");
    let _ = std::fs::remove_dir_all(&state);
    std::fs::create_dir_all(state.join(ingest::SPOOL_DIR)).unwrap();
    let mut store = Store::open(&state.join(DATABASE_PATH)).unwrap();
    for (id, locator) in [
        ("r1", "https://example.org/feed.json?token=abc#x"),
        ("r2", "http://example.org/feed.json"),
    ] {
        let record = ReceiptRecord {
            record_version: RECEIPT_RECORD_VERSION,
            source_id: "kev".into(),
            receipt_id: id.into(),
            retrieved_at: format_rfc3339(t),
            outcome: CheckOutcome::Fetched,
            http_status: 200,
            sha256: None,
            observations: Some(0),
            parser_version: Some("station-parsers/test".into()),
            locator: Some(locator.into()),
        };
        let path = state
            .join(ingest::SPOOL_DIR)
            .join(format!("{id}{}", ingest::RECEIPT_SUFFIX));
        std::fs::write(path, serde_json::to_string(&record).unwrap()).unwrap();
    }
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(
        store.receipt_locator("r1").unwrap().as_deref(),
        Some("https://example.org/feed.json")
    );
    assert_eq!(store.receipt_locator("r2").unwrap(), None);
}
