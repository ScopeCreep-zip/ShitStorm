//! Corrections beyond KEV (02 "Corrections and as-aired evidence ledger"): a
//! rejected CVE record, a revised CVSS or EPSS score on an aired card, a fix
//! record whose fixed version changed or that was withdrawn, a withdrawn
//! advisory, a revised provider rating on an aired incident.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use common::*;
use pipeline::Pipeline;
use station_contracts::aired::{AIRED_INDEX_PATH, AiredIndex, AiredItem, AiredStatus};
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
        // No playout index in this state: nothing has aired.
        assert_eq!(c.aired, AiredStatus::NotYetAired);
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
                id: cve.into(),
                aliases: Vec::new(),
                state: RecordState::Rejected,
                description: None,
                affected: Vec::new(),
                severity: Vec::new(),
                references: Vec::new(),
            }),
        ),
        at,
    )
}

/// A package advisory naming fixed version 1.2.3 for the CVE.
fn ghsa(state: RecordState, at: i64) -> Observation {
    published(
        obs(
            "msrc",
            "GHSA-aaaa-bbbb-cccc",
            at,
            Payload::Vulnerability(Vulnerability {
                id: "GHSA-aaaa-bbbb-cccc".into(),
                aliases: vec!["CVE-2026-0001".into()],
                state,
                description: None,
                affected: vec![affected(Some("1.2.3"))],
                severity: Vec::new(),
                references: Vec::new(),
            }),
        ),
        at,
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
    // The aired claim in words; the vector never aired and is not said.
    assert_eq!(new[0].withdrawn, "CVE-2026-0001: CVSS 3.1 base score 9.8");
    assert_eq!(
        new[0].replacement.as_deref(),
        Some("CVE-2026-0001: CVSS 3.1 base score 7.2")
    );
}

#[test]
fn a_revised_vector_under_the_same_score_is_not_a_correction() {
    // The live case of 10 December 2026: the temporal metric E:U became
    // E:F while the aired 9.8 stood.
    let t = now();
    let with_vector = |vector: &str, at: i64| {
        let o = record("cve", "CVE-2026-0001", 9.8, at);
        let Payload::Vulnerability(mut v) = o.payload else {
            unreachable!("a CVE record")
        };
        v.severity[0].vector = Some(vector.into());
        published(
            obs(
                "cve",
                "CVE-2026-0001",
                at + MINUTE,
                Payload::Vulnerability(v),
            ),
            at,
        )
    };
    let base = "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H";
    let new = corrected(
        "vector-revised",
        &["kev", "cve"],
        &[with_vector(&format!("{base}/E:U/RL:O/RC:C"), t - DAY)],
        &[with_vector(
            &format!("{base}/E:F/RL:O/RC:C"),
            t + 5 * MINUTE,
        )],
    );
    assert!(new.is_empty(), "{new:?}");
}

#[test]
fn a_revised_epss_score_for_the_same_date_is_corrected_but_a_new_day_is_not() {
    let t = now();
    let kev_entry = kev("CVE-2026-0001", t - 3 * DAY, t - MINUTE, None);
    let first = epss("CVE-2026-0001", 0.30, t - 2 * HOUR);
    let mut revised = epss("CVE-2026-0001", 0.55, t - 2 * HOUR);
    revised.received_at = format_rfc3339(t + 10 * MINUTE);
    let revised = seal(revised);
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
    let next_day = seal(next_day);
    let new = corrected(
        "epss-next-day",
        &["kev", "epss"],
        &[kev_entry, first],
        &[next_day],
    );
    assert!(new.is_empty(), "{new:?}");
}

#[test]
fn a_changed_fixed_version_and_a_withdrawn_fix_record_are_corrected() {
    let t = now();
    let aired = fix("msrc", "CVE-2026-0001", Some("1.2.3"), t - HOUR);
    let mut changed = fix("msrc", "CVE-2026-0001", Some("1.2.3"), t + 5 * MINUTE);
    if let Payload::Vendor(v) = &mut changed.payload {
        v.affected[0].fixed_version = Some("1.2.4".into());
    }
    let changed = seal(changed);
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

    let aired = ghsa(RecordState::Published, t - HOUR);
    let withdrawn = ghsa(RecordState::Withdrawn, t + 5 * MINUTE);
    let new = corrected("vendor-withdrawn", &["kev", "msrc"], &[aired], &[withdrawn]);
    assert!(
        new.iter()
            .any(|c| c.replacement.as_deref().unwrap().contains("withdrawn")),
        "{new:?}"
    );
}

/// A version 1 advisory line, as spooled before v0.21; only version 1
/// could state an advisory's withdrawal.
fn v1_advisory(id: &str, withdrawn: bool, at: i64) -> String {
    serde_json::json!({
        "schema_version": 1, "source_id": "msrc", "record_id": id,
        "revision": format!("{id}:{withdrawn}"), "received_at": format_rfc3339(at),
        "event_at": null, "published_at": format_rfc3339(at), "observed_at": null,
        "effective_date": null, "digest": "0".repeat(64), "kind": "advisory",
        "payload": {"advisory_id": id, "title": "Security update for Example Server",
                    "cve_ids": ["CVE-2026-0001"], "summary": null, "url": null,
                    "updated_at": format_rfc3339(at), "withdrawn": withdrawn}
    })
    .to_string()
}

#[test]
fn a_withdrawn_advisory_is_corrected_and_leaves_the_air() {
    let t = now();
    let cfg = config(&["msrc"]);
    let mut p = Pipeline::new("advisory-withdrawn");
    p.deliver_lines(&[v1_advisory("MS-26-001", false, t - HOUR)], t);
    let first = p.publish(&cfg, t);
    assert_eq!(first.views.advisories.len(), 1);
    p.deliver_lines(
        &[v1_advisory("MS-26-001", true, t + 10 * MINUTE)],
        t + 10 * MINUTE,
    );
    let second = p.publish(&cfg, t + 11 * MINUTE);
    assert!(
        second.views.advisories.is_empty(),
        "a withdrawn advisory is not aired"
    );
    let new: Vec<_> = second
        .views
        .corrections
        .iter()
        .filter(|c| c.issued_unix == second.created_unix)
        .collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].replacement.as_deref().unwrap().contains("withdrawn"));
    assert_eq!(new[0].prior_revision, Some(first.revision));
}

#[test]
fn a_revised_provider_rating_is_corrected() {
    let t = now();
    let rated = |rating: &str, at: i64| {
        let mut o = incident("github_status", "inc-1", IncidentState::Identified, at);
        if let Payload::Outage(s) = &mut o.payload {
            s.observed_impact = Some(rating.into());
        }
        seal(o)
    };
    let new = corrected(
        "incident-rating",
        &["github_status"],
        &[rated("major", t)],
        &[rated("minor", t + 20 * MINUTE)],
    );
    assert_eq!(new.len(), 1, "{new:?}");
    assert!(new[0].withdrawn.contains("rating major"), "{new:?}");
    assert!(
        new[0]
            .replacement
            .as_deref()
            .unwrap()
            .contains("revised to minor"),
        "{new:?}"
    );
}

/// CERT Polska's advisory of 2026-12-08 covers the SDMC NME5410_MESH
/// router alone; the page aired "On the radar for home routers".
#[test]
fn a_router_advisory_page_names_the_model_it_covers() {
    let t = now();
    let cfg = config(&["cert_pl"]);
    let mut p = Pipeline::new("consumer-router");
    let mut line: serde_json::Value =
        serde_json::from_str(&v1_advisory("CVE-2026-141248", false, t - HOUR)).unwrap();
    line["source_id"] = "cert_pl".into();
    line["payload"]["title"] = "Vulnerabilities in SDMC NME5410_MESH router software".into();
    p.deliver_lines(&[line.to_string()], t);
    let publication = p.publish(&cfg, t);
    let page = &publication.views.consumer_advisories[0];
    assert_eq!(
        publication.claim(&page.title_claim_id).unwrap().text,
        "On the radar for the SDMC NME5410_MESH router: a security advisory from CERT Polska."
    );
}

#[test]
fn a_consumer_advisory_page_is_built_from_station_claims() {
    let t = now();
    let cfg = config(&["msrc"]);
    let mut p = Pipeline::new("consumer-page");
    let mut line: serde_json::Value =
        serde_json::from_str(&v1_advisory("MS-26-002", false, t - HOUR)).unwrap();
    line["payload"]["title"] =
        "Windows Graphics Component Remote Code Execution Vulnerability".into();
    p.deliver_lines(&[line.to_string()], t);
    let publication = p.publish(&cfg, t);
    let page = &publication.views.consumer_advisories[0];
    let text = |id: &str| publication.claim(id).unwrap().text.clone();
    assert_eq!(
        text(&page.title_claim_id),
        "On the radar for Windows PCs: a security advisory from Microsoft MSRC."
    );
    assert_eq!(
        page.body_claim_ids
            .iter()
            .map(|id| text(id))
            .collect::<Vec<_>>(),
        ["The advisory covers CVE-2026-0001."]
    );
    assert_eq!(
        text(&page.action_claim_ids[0]),
        "Install the latest Windows updates from Settings, then restart."
    );
    // The issuer's title, which names the flaw's effect, is not the page's.
    assert!(!text(&page.title_claim_id).contains("Remote Code Execution"));
    // The advisory is the issuer's; the action is the station's library text.
    let source = |id: &str| -> Vec<String> {
        let claim = publication.claim(id).unwrap();
        claim
            .credit_ids
            .iter()
            .map(|c| {
                let credit = publication.credits.iter().find(|x| &x.id == c).unwrap();
                credit.source_id.clone()
            })
            .collect()
    };
    assert_eq!(source(&page.title_claim_id), ["msrc"]);
    let action = publication.claim(&page.action_claim_ids[0]).unwrap();
    assert_eq!(action.kind, "local");
    assert_eq!(source(&page.action_claim_ids[0]), ["consumer_actions"]);
}

/// Playout's aired-items index says which revision the corrected card
/// last aired in; the correction cites it. An unreadable index (here a
/// symbolic link) leaves airing unknown rather than "not aired".
#[test]
fn a_correction_cites_the_revision_the_card_last_aired_in() {
    let t = now();
    let cfg = config(&["kev", "cve"]);
    let mut p = Pipeline::new("correction-aired");
    p.deliver(&[record("cve", "CVE-2026-0001", 9.8, t - DAY)], t);
    let first = p.publish(&cfg, t);
    let aired = AiredItem {
        publication_id: first.publication_id.clone(),
        publication_revision: first.revision,
        aired_unix: t + 5 * MINUTE,
    };
    let mut index = AiredIndex::default();
    index
        .items
        .insert("cve:CVE-2026-0001".into(), aired.clone());
    let path = p.state.join(AIRED_INDEX_PATH);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&index).unwrap()).unwrap();
    p.deliver(
        &[rejected("CVE-2026-0001", t + 10 * MINUTE)],
        t + 10 * MINUTE,
    );
    let second = p.publish(&cfg, t + 11 * MINUTE);
    let new: Vec<&CorrectionItem> = second
        .views
        .corrections
        .iter()
        .filter(|c| c.issued_unix == second.created_unix)
        .collect();
    assert_ne!(new, Vec::<&CorrectionItem>::new());
    assert!(
        new.iter()
            .all(|c| c.aired == AiredStatus::Aired(aired.clone()))
    );

    let mut q = Pipeline::new("correction-aired-unreadable");
    q.deliver(&[record("cve", "CVE-2026-0001", 9.8, t - DAY)], t);
    q.publish(&cfg, t);
    let link = q.state.join(AIRED_INDEX_PATH);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&path, &link).unwrap();
    q.deliver(
        &[rejected("CVE-2026-0001", t + 10 * MINUTE)],
        t + 10 * MINUTE,
    );
    let second = q.publish(&cfg, t + 11 * MINUTE);
    assert!(
        second
            .views
            .corrections
            .iter()
            .all(|c| c.aired == AiredStatus::Unknown)
    );
}
