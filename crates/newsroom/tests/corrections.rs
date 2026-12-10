//! Corrections beyond KEV and incidents (02 "Corrections and as-aired
//! evidence ledger"): a rejected CVE record, a revised CVSS or EPSS score on
//! an aired card, a vendor record whose fixed version changed or that was
//! withdrawn, and a withdrawn advisory.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use common::*;
use pipeline::Pipeline;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339};

/// Publish `before`, then deliver `after` and publish again; the second
/// publication's new corrections.
fn corrected(
    name: &str,
    live: &[&str],
    before: &[Observation],
    after: &[Observation],
) -> Vec<CorrectionItem> {
    let cfg = config(live);
    let t = now();
    let mut p = Pipeline::new(name);
    p.deliver(before, t);
    let first = p.publish(&cfg, t);
    p.deliver(after, t + 20 * MINUTE);
    let second = p.publish(&cfg, t + 21 * MINUTE);
    let new: Vec<CorrectionItem> = second
        .views
        .corrections
        .iter()
        .filter(|c| c.issued_unix == second.created_unix)
        .cloned()
        .collect();
    for c in &new {
        assert_eq!(
            c.prior_publication_id.as_deref(),
            Some(first.publication_id.as_str())
        );
        assert_eq!(c.prior_revision, Some(first.revision));
        assert!(second.credit(&c.credit_ids[0]).is_some());
    }
    new
}

fn rejected(cve: &str, at: i64) -> Observation {
    published(
        obs(
            "cve",
            cve,
            at,
            Payload::Vulnerability(Vulnerability {
                state: RecordState::Rejected,
                cve_id: cve.into(),
                title: None,
                cvss: None,
                ssvc: None,
                affected: vec![],
            }),
        ),
        at,
    )
}

fn advisory(id: &str, withdrawn: bool, at: i64) -> Observation {
    published(
        obs(
            "msrc",
            id,
            at,
            Payload::Advisory(Advisory {
                advisory_id: id.into(),
                title: "Security update for Acme Thing".into(),
                url: None,
                cve_ids: vec!["CVE-2026-0001".into()],
                updated_at: None,
                summary: None,
                withdrawn,
            }),
        ),
        at - MINUTE,
    )
}

#[test]
fn a_rejected_cve_record_corrects_its_aired_card() {
    let t = now();
    let new = corrected(
        "rejected-cve",
        &["kev", "cve"],
        &[record("cve", "CVE-2026-0001", 9.8, t - DAY)],
        &[rejected("CVE-2026-0001", t + 10 * MINUTE)],
    );
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].withdrawn.starts_with("CVE-2026-0001"));
    assert!(new[0].replacement.as_deref().unwrap().contains("rejected"));
}

#[test]
fn a_revised_cvss_score_from_the_same_issuer_is_corrected() {
    let t = now();
    let new = corrected(
        "cvss-revised",
        &["kev", "cve"],
        &[record("cve", "CVE-2026-0001", 9.8, t - DAY)],
        &[record("cve", "CVE-2026-0001", 7.2, t + 5 * MINUTE)],
    );
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].withdrawn.contains("9.8"), "{}", new[0].withdrawn);
    assert!(new[0].replacement.as_deref().unwrap().contains("7.2"));
}

#[test]
fn a_revised_epss_score_for_the_same_date_is_corrected_but_a_new_day_is_not() {
    let t = now();
    let kev_entry = kev("CVE-2026-0001", t - 3 * DAY, t - MINUTE, None);
    let first = epss("CVE-2026-0001", 0.30, t - 2 * HOUR);
    let mut revised = epss("CVE-2026-0001", 0.55, t - 2 * HOUR);
    revised.received_at = format_rfc3339(t + 10 * MINUTE);
    let new = corrected(
        "epss-revised",
        &["kev", "epss"],
        &[kev_entry.clone(), first.clone()],
        &[revised],
    );
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].replacement.as_deref().unwrap().contains("0.55"));

    // The next day's score is a new reading, not a correction.
    let mut next_day = epss("CVE-2026-0001", 0.55, t + DAY);
    next_day.received_at = format_rfc3339(t + 10 * MINUTE);
    next_day.record_id = "CVE-2026-0001".into();
    let new = corrected(
        "epss-next-day",
        &["kev", "epss"],
        &[kev_entry, first],
        &[next_day],
    );
    assert!(new.is_empty(), "{new:?}");
}

#[test]
fn a_changed_fixed_version_and_a_withdrawn_vendor_record_are_corrected() {
    let t = now();
    let aired = fix("msrc", "CVE-2026-0001", Remediation::VendorFix, t - HOUR);
    let mut changed = fix(
        "msrc",
        "CVE-2026-0001",
        Remediation::VendorFix,
        t + 5 * MINUTE,
    );
    if let Payload::Vendor(v) = &mut changed.payload {
        v.fixed_version = Some("1.2.4".into());
    }
    changed.digest =
        station_newsroom::util::sha256_hex(&serde_json::to_vec(&changed.payload).unwrap());
    let new = corrected(
        "fixed-version",
        &["kev", "msrc"],
        std::slice::from_ref(&aired),
        &[changed],
    );
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(
        new[0].withdrawn.contains("fixed in 1.2.3"),
        "{}",
        new[0].withdrawn
    );
    assert!(new[0].replacement.as_deref().unwrap().contains("1.2.4"));

    let mut withdrawn = fix(
        "msrc",
        "CVE-2026-0001",
        Remediation::VendorFix,
        t + 5 * MINUTE,
    );
    if let Payload::Vendor(v) = &mut withdrawn.payload {
        v.withdrawn = true;
    }
    withdrawn.digest =
        station_newsroom::util::sha256_hex(&serde_json::to_vec(&withdrawn.payload).unwrap());
    let new = corrected("vendor-withdrawn", &["kev", "msrc"], &[aired], &[withdrawn]);
    assert!(
        new.iter()
            .any(|c| c.replacement.as_deref().unwrap().contains("withdrawn")),
        "{new:?}"
    );
}

#[test]
fn a_withdrawn_advisory_is_corrected_and_leaves_the_air() {
    let t = now();
    let cfg = config(&["msrc"]);
    let mut p = Pipeline::new("advisory-withdrawn");
    p.deliver(&[advisory("MS-26-001", false, t - HOUR)], t);
    let first = p.publish(&cfg, t);
    assert_eq!(first.views.advisories.len(), 1);
    p.deliver(
        &[advisory("MS-26-001", true, t + 10 * MINUTE)],
        t + 10 * MINUTE,
    );
    let second = p.publish(&cfg, t + 11 * MINUTE);
    assert!(
        second.views.advisories.is_empty(),
        "a withdrawn advisory is not aired"
    );
    assert_eq!(second.views.corrections.len(), 1);
    let c = &second.views.corrections[0];
    assert!(c.replacement.as_deref().unwrap().contains("withdrawn"));
    assert_eq!(c.prior_revision, Some(first.revision));
}
