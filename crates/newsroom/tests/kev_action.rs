//! A KEV required action airs as the station's short sentence and is kept
//! whole in the published claim. The record is the live catalog entry for
//! CVE-2026-145693 (catalog 2026.12.09), whose action the newsroom used to
//! cut at 200 characters, mid-sentence, so its patch page never fit.

#[expect(
    dead_code,
    reason = "these tests derive and publish; the store fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::Payload;
use station_contracts::publication::{ActionUrgency, Obligation, Scope, Urgency};
use station_newsroom::timeutil::{DAY, MINUTE, parse_rfc3339};

const LIVE_ACTION: &str = "Apply mitigations in accordance with vendor instructions, ensuring compliance with CISA\u{2019}s BOD 26-04 Prioritizing Security Updates Based on Risk (see URL in Notes) guidance and CISA\u{2019}s \u{201c}Forensics Triage Requirements\u{201d} (see URL in Notes). Follow applicable BOD 26-04 guidance for cloud services or discontinue use of the product if mitigations are unavailable. Stakeholders are responsible for evaluating each asset's internet exposure and ensuring adherence to BOD 26-04 patching guidelines.";

#[test]
fn the_live_exchange_deadline_keeps_cisas_action_whole_and_airs_a_short_sentence() {
    let cfg = config(&["kev"]);
    let t = parse_rfc3339("2026-12-10T04:00:00Z").unwrap();
    let mut entry = kev("CVE-2026-145693", t - 3 * DAY, t - MINUTE, None);
    if let Payload::Kev(k) = &mut entry.payload {
        k.vendor = "Microsoft".into();
        k.product = "Exchange Server".into();
        k.required_action = LIVE_ACTION.into();
        k.due_date = Some("2026-12-10".into());
    }
    let d = derive_from(&cfg, &[seal(entry)], t);
    let item = d
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == "CVE-2026-145693")
        .unwrap();
    let r = item.recommendation.as_ref().unwrap();
    assert_eq!(r.action.as_deref(), Some(LIVE_ACTION), "never cut");
    assert_eq!(
        r.summary.as_deref(),
        Some("CISA set Dec 10 as the deadline for U.S. federal agencies.")
    );
    // Beside the federal requirement, a recommendation to every
    // organization using the product, graded by the 3-day due offset.
    let org = item.organization_recommendation.as_ref().unwrap();
    assert_eq!(org.obligation, Obligation::Recommendation);
    assert_eq!(
        org.summary.as_deref(),
        Some(
            "CISA strongly recommends every organization using Microsoft Exchange Server apply the fix."
        )
    );
    assert_eq!(org.urgency, Some(Urgency::Immediate));
    assert!(
        org.audiences.contains(&Scope::Enterprise),
        "{:?}",
        org.audiences
    );
    let ent = assessment(&d, Scope::Enterprise);
    assert_eq!(ent.action_urgency, ActionUrgency::Recommended);
    assert_eq!(ent.urgency_grade, Some(Urgency::Immediate));

    // The patch claim carries the whole action, credited to the catalog.
    let publication = station_newsroom::publish::build(&cfg, &d, 1, t).unwrap();
    let claim = d
        .claims
        .iter()
        .find(|c| c.value["recommendation"]["reference"] == "CVE-2026-145693")
        .unwrap();
    assert_eq!(claim.value["recommendation"]["action"], LIVE_ACTION);
    let credits: Vec<&str> = claim.credits.iter().map(|c| c.credit_id.as_str()).collect();
    assert!(
        credits.iter().all(|id| id.starts_with("kev@")) && !credits.is_empty(),
        "{credits:?}"
    );
    assert!(
        publication
            .claims
            .iter()
            .any(|c| c.claim_id == claim.claim_id)
    );
}

/// The live board on 2026-12-10: Exchange due that day, PingIDM due
/// December 7 (fixed by the vendor, so it stays on the patch page), and
/// nothing else. "Fix by December 7" aired that day as if it were still
/// ahead, and enterprise read "Action required" from a directive that binds
/// only U.S. federal agencies.
#[test]
fn a_kev_deadline_names_the_federal_population_and_a_passed_one_is_said_as_passed() {
    let cfg = config(&["kev", "vendor_b"]);
    let t = parse_rfc3339("2026-12-10T12:02:18Z").unwrap();
    let mut exchange = kev("CVE-2026-145693", t - 3 * DAY, t - MINUTE, None);
    let mut ping = kev("CVE-2026-80325", t - 6 * DAY, t - MINUTE, None);
    for (entry, due) in [(&mut exchange, "2026-12-10"), (&mut ping, "2026-12-07")] {
        if let Payload::Kev(k) = &mut entry.payload {
            k.due_date = Some(due.into());
        }
    }
    let vendor_fix = fix("vendor_b", "CVE-2026-80325", Some("8.0.1"), t - 2 * DAY);
    let d = derive_from(&cfg, &[seal(exchange), seal(ping), seal(vendor_fix)], t);

    let summary = |cve: &str| {
        d.views
            .patches
            .iter()
            .find(|p| p.cve_ids.iter().any(|c| c == cve))
            .and_then(|p| p.recommendation.as_ref())
            .and_then(|r| r.summary.clone())
            .unwrap()
    };
    assert_eq!(
        summary("CVE-2026-145693"),
        "CISA set Dec 10 as the deadline for U.S. federal agencies."
    );
    assert_eq!(
        summary("CVE-2026-80325"),
        "CISA's federal deadline passed Dec 7."
    );
    let patch_claim = d
        .claims
        .iter()
        .find(|c| c.predicate == "patch" && c.value["cve_ids"][0] == "CVE-2026-80325")
        .unwrap();
    assert!(
        patch_claim
            .text
            .contains("U.S. federal remediation deadline 2026-12-07 (passed)"),
        "{}",
        patch_claim.text
    );
}
