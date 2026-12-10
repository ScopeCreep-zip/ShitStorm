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
fn a_package_card_gets_its_weakness_line_credited_to_owasp() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let entry = kev_from("GitLab", "CVE-2026-2000", t);
    // A package in an ecosystem: developers build with it.
    let mut rec = record("cve", "CVE-2026-2000", 8.1, t - DAY);
    if let Payload::Vulnerability(v) = &mut rec.payload {
        v.affected[0].ecosystem = Some("npm".into());
    }
    let rec = seal(rec);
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

/// A vendor product's CWE line is advice to its vendor's developers, and a
/// virtual patch fits only a server an attacker reaches directly (the
/// live board of 2026-12-10 gave injection advice to .NET Framework users
/// and a virtual patch for a local kernel race).
#[test]
fn an_enterprise_kev_card_gets_virtual_patching_only_for_a_reachable_server() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let server = kev_from("Acme", "CVE-2026-2001", t);
    let mut server_rec = record("cve", "CVE-2026-2001", 9.8, t - DAY);
    let local = kev_from("Acme", "CVE-2026-2004", t);
    let mut local_rec = record("cve", "CVE-2026-2004", 7.8, t - DAY);
    for (o, vector) in [
        (
            &mut server_rec,
            "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H",
        ),
        (
            &mut local_rec,
            "CVSS:3.1/AV:L/AC:L/PR:L/UI:N/S:U/C:H/I:H/A:H",
        ),
    ] {
        if let Payload::Vulnerability(v) = &mut o.payload {
            v.severity[0].vector = Some(vector.into());
        }
        *o = seal(o.clone());
    }
    let unscored = kev_from("Acme", "CVE-2026-2005", t);
    let gap = record("cve", "CVE-2026-2002", 6.0, t - DAY);
    let mut p = Pipeline::new("owasp-enterprise");
    p.deliver_lines(
        &[
            line(&server),
            weaknesses(&server, &["CWE-254", "CWE-89"]),
            line(&server_rec),
            line(&local),
            weaknesses(&local, &["CWE-362"]),
            line(&local_rec),
            line(&unscored),
            weaknesses(&unscored, &["CWE-89"]),
            line(&gap),
            weaknesses(&gap, &["CWE-254"]),
        ],
        t - HOUR,
    );
    let publication = p.publish(&cfg, t);
    // Network, no user action: the virtual patch, never the SQL injection
    // advice only the vendor's developers could follow.
    let (_, credit) = action(&publication, "CVE-2026-2001").unwrap();
    assert_eq!(
        credit.advisory_id.as_deref(),
        Some("Virtual Patching Cheat Sheet")
    );
    // A local flaw, a card with no vector, and a gap: no line at all.
    for cve in ["CVE-2026-2004", "CVE-2026-2005", "CVE-2026-2002"] {
        assert!(action(&publication, cve).is_none(), "{cve}");
        let card = publication
            .views
            .vulnerabilities
            .iter()
            .find(|c| c.cve_id == cve)
            .unwrap();
        assert_eq!(card.action_claim_id, None, "{cve}");
    }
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
