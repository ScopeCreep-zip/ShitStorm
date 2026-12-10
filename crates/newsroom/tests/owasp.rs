//! OWASP guidance on air (docs/08 "OWASP guidance"): the CWE ids a record
//! names reach the card as one credited action line; a consumer page about
//! a mobile product adds the mobile consumer action.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
#[expect(
    dead_code,
    reason = "these tests deliver raw lines with sidecars; typed delivery serves others"
)]
mod pipeline;

use common::*;
use pipeline::Pipeline;
use station_contracts::extension::{EXTENSION_VERSION, Extension, Facts};
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::ingest;
use station_newsroom::timeutil::{DAY, HOUR};

fn line<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

fn weaknesses(o: &Observation, cwes: &[&str]) -> String {
    line(&Extension {
        extension_version: EXTENSION_VERSION,
        source_id: o.source_id.clone(),
        record_id: o.record_id.clone(),
        digest: o.digest.clone(),
        facts: Facts::Weaknesses {
            cwes: cwes.iter().map(|c| (*c).to_string()).collect(),
        },
    })
}

fn kev_from(vendor: &str, cve: &str, t: i64) -> Observation {
    let mut o = kev(cve, t - DAY, t - HOUR, None);
    if let Payload::Kev(k) = &mut o.payload {
        k.vendor = vendor.into();
    }
    seal(o)
}

/// The card's action claim and its single credit.
fn action<'p>(p: &'p Publication, cve: &str) -> Option<(&'p PublishedClaim, &'p Credit)> {
    let card = p.views.vulnerabilities.iter().find(|c| c.cve_id == cve)?;
    let claim = p.claim(card.action_claim_id.as_deref()?)?;
    let credit = p.credit(claim.credit_ids.first()?)?;
    Some((claim, credit))
}

#[test]
fn a_developer_tool_card_gets_its_weakness_line_credited_to_owasp() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let entry = kev_from("GitLab", "CVE-2026-2000", t);
    let rec = record("cve", "CVE-2026-2000", 8.1, t - DAY);
    let mut p = Pipeline::new("owasp-developer");
    p.deliver_lines(
        &[
            line(&entry),
            // A gap first: skipped, never filled with a generic line.
            weaknesses(&entry, &["CWE-254"]),
            line(&rec),
            weaknesses(&rec, &["CWE-89"]),
        ],
        t - HOUR,
    );
    let publication = p.publish(&cfg, t);
    let (claim, credit) = action(&publication, "CVE-2026-2000").unwrap();
    assert_eq!(claim.kind, "local");
    assert!(
        claim.text.ends_with(&format!(" {}.", credit.display_name)),
        "{}",
        claim.text
    );
    assert!(claim.text.contains("Guidance: OWASP"), "{}", claim.text);
    assert_eq!(credit.source_id, "owasp_guidance");
    assert_eq!(credit.spoken_name, "OWASP");
    assert!(credit.id.starts_with("owasp:"), "{}", credit.id);
    assert!(
        credit
            .public_url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://")),
        "{credit:?}"
    );
    assert!(
        publication.policy_version.contains("+owasp-"),
        "{}",
        publication.policy_version
    );
}

#[test]
fn an_enterprise_kev_card_gets_its_weakness_line_or_the_catalog_category_and_gaps_get_nothing() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let entry = kev_from("Acme", "CVE-2026-2001", t);
    let gap_only = kev_from("Acme", "CVE-2026-2004", t);
    let rec = record("cve", "CVE-2026-2002", 6.0, t - DAY);
    let mut p = Pipeline::new("owasp-enterprise");
    p.deliver_lines(
        &[
            line(&entry),
            weaknesses(&entry, &["CWE-254", "CWE-89"]),
            line(&gap_only),
            weaknesses(&gap_only, &["CWE-254"]),
            line(&rec),
            weaknesses(&rec, &["CWE-254"]),
        ],
        t - HOUR,
    );
    let publication = p.publish(&cfg, t);
    // The first CWE with guidance gives its line, although the card's scope
    // is enterprise and the entry's audience developer.
    let (_, credit) = action(&publication, "CVE-2026-2001").unwrap();
    assert_eq!(
        credit.advisory_id.as_deref(),
        Some("SQL Injection Prevention Cheat Sheet")
    );
    // No CWE with guidance: the known-exploited category's line.
    let (_, credit) = action(&publication, "CVE-2026-2004").unwrap();
    assert_eq!(
        credit.advisory_id.as_deref(),
        Some("Virtual Patching Cheat Sheet")
    );
    // Only a gap, no category: no action line at all.
    assert!(action(&publication, "CVE-2026-2002").is_none());
    let card = publication
        .views
        .vulnerabilities
        .iter()
        .find(|c| c.cve_id == "CVE-2026-2002")
        .unwrap();
    assert_eq!(card.action_claim_id, None);
}

#[test]
fn a_weaknesses_sidecar_must_name_cwe_ids() {
    let t = now();
    let entry = kev_from("Acme", "CVE-2026-2003", t);
    let mut p = Pipeline::new("owasp-bad-sidecar");
    let spool = p.state.join(ingest::SPOOL_DIR);
    let text = [line(&entry), weaknesses(&entry, &["XSS"])].join("\n") + "\n";
    std::fs::write(spool.join("0001.jsonl"), text).unwrap();
    let report = ingest::ingest_spool(&mut p.store, &p.state, t).unwrap();
    assert_eq!(report.rejected.len(), 1, "{report:?}");
}

#[test]
fn a_mobile_consumer_page_adds_the_mobile_consumer_action() {
    let t = now();
    let cfg = config(&["msrc"]);
    let mut p = Pipeline::new("owasp-consumer");
    let advisory = |id: &str, title: &str, cve: &str| {
        serde_json::json!({
            "schema_version": 1, "source_id": "msrc", "record_id": id,
            "revision": id, "received_at": station_newsroom::timeutil::format_rfc3339(t - HOUR),
            "event_at": null, "published_at": station_newsroom::timeutil::format_rfc3339(t - HOUR),
            "observed_at": null, "effective_date": null, "digest": "0".repeat(64), "kind": "advisory",
            "payload": {"advisory_id": id, "title": title, "cve_ids": [cve],
                        "summary": null, "url": null,
                        "updated_at": station_newsroom::timeutil::format_rfc3339(t - HOUR),
                        "withdrawn": false}
        })
        .to_string()
    };
    p.deliver_lines(
        &[
            advisory(
                "MS-26-010",
                "Microsoft Edge for Android Spoofing Vulnerability",
                "CVE-2026-0001",
            ),
            advisory(
                "MS-26-011",
                "Windows Graphics Component Remote Code Execution Vulnerability",
                "CVE-2026-0002",
            ),
        ],
        t,
    );
    let publication = p.publish(&cfg, t);
    let page = |id: &str| {
        publication
            .views
            .consumer_advisories
            .iter()
            .find(|a| a.advisory_id == id)
            .unwrap()
    };
    let mobile = page("MS-26-010");
    assert_eq!(mobile.action_claim_ids.len(), 2);
    let claim = publication.claim(&mobile.action_claim_ids[1]).unwrap();
    let credit = publication.credit(&claim.credit_ids[0]).unwrap();
    assert!(
        credit
            .advisory_id
            .as_deref()
            .is_some_and(|t| t.starts_with("MASVS-CODE-1")),
        "{credit:?}"
    );
    assert_eq!(page("MS-26-011").action_claim_ids.len(), 1);
}
