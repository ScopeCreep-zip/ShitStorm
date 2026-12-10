//! The news desk: reports air only as station-written briefs, built from
//! structured evidence or a reviewed low-risk template; everything else
//! stays discovery-only with its reason.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE};

fn news(source: &str, id: &str, title: &str, at: i64) -> Observation {
    with_excerpt(source, id, title, None, at)
}

fn with_excerpt(
    source: &str,
    id: &str,
    title: &str,
    excerpt: Option<&str>,
    at: i64,
) -> Observation {
    let cves = excerpt
        .into_iter()
        .chain([title])
        .flat_map(|t| t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')))
        .filter(|w| w.starts_with("CVE-"))
        .map(str::to_string)
        .collect();
    published(
        obs(
            source,
            id,
            at + MINUTE,
            Payload::News(News {
                native_id: id.into(),
                title: title.into(),
                excerpt: excerpt.map(str::to_string),
                url: None,
                cves,
                content_class: ContentClass::Unknown,
            }),
        ),
        at,
    )
}

#[test]
fn a_report_naming_a_catalogued_cve_airs_the_catalog_entry() {
    let cfg = config(&["kev", "msrc", "vendor_b"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            news(
                "msrc",
                "a",
                "Acme vulnerability CVE-2026-0001 patched",
                t - HOUR,
            ),
            news(
                "vendor_b",
                "b",
                "CVE-2026-0001 vulnerability in Acme Thing",
                t - 30 * MINUTE,
            ),
            news(
                "cisa",
                "c",
                "Hackers exploit Acme Thing vulnerability",
                t - 20 * MINUTE,
            ),
        ],
        t,
    );
    let text = |id: &str| {
        d.claims
            .iter()
            .find(|c| c.claim_id == id)
            .unwrap()
            .text
            .clone()
    };
    assert_eq!(d.views.briefs.len(), 1, "{:?}", d.rejected);
    let b = &d.views.briefs[0];
    assert_eq!(b.basis, BriefBasis::Structured);
    assert_eq!(
        text(&b.headline_claim_id),
        "An exploitation watch for Acme Thing: CISA added CVE-2026-0001 to its known exploited list on December 6."
    );
    let body: Vec<String> = b.body_claim_ids.iter().map(|id| text(id)).collect();
    assert!(
        body.contains(&"Vendor B and Microsoft MSRC are reporting on it.".to_string()),
        "{body:?}"
    );
    assert_eq!(d.views.news[0].title, text(&b.headline_claim_id));
    // Exploitation asserted by a report alone stays discovery-only.
    assert!(
        d.rejected
            .iter()
            .any(|(id, why)| id.starts_with("cisa:") && why == "discovery_only:high_impact:exploit"),
        "{:?}",
        d.rejected
    );
    let publication = station_newsroom::publish::build(&cfg, &d, 1, t).unwrap();
    assert!(publication.claim(&b.headline_claim_id).is_some());
}

#[test]
fn undated_and_stale_reports_are_discovery_only() {
    let cfg = config(&["kev", "msrc"]);
    let t = now();
    let mut undated = news("msrc", "u", "Acme Thing vulnerability disclosed", t - HOUR);
    (undated.published_at, undated.observed_at) = (None, None);
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            seal(undated),
            news(
                "msrc",
                "s",
                "Acme Thing vulnerability disclosed",
                t - 25 * HOUR,
            ),
        ],
        t,
    );
    assert!(d.views.briefs.is_empty());
    let reasons: Vec<&str> = d.rejected.iter().map(|(_, r)| r.as_str()).collect();
    assert!(reasons.contains(&"discovery_only:undated"), "{reasons:?}");
    assert!(
        reasons.contains(&"discovery_only:not_current"),
        "{reasons:?}"
    );
}

#[test]
fn a_low_risk_report_airs_as_an_attributed_template() {
    let cfg = config(&["kev", "msrc"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            news(
                "msrc",
                "v",
                "Researchers detail Acme Thing vulnerability",
                t - HOUR,
            ),
        ],
        t,
    );
    let b = &d.views.briefs[0];
    assert_eq!(
        (b.basis, b.body_claim_ids.len()),
        (BriefBasis::AttributedReport, 0)
    );
    // The reviewed phrasing may be restyled: the attribution, the entity
    // and the template topic are what the rule guarantees.
    let item = &d.views.news[0];
    let title = &item.title;
    assert!(title.contains("reported by Microsoft MSRC"), "{title}");
    assert!(
        title.contains("Acme Thing") && title.contains("vulnerability"),
        "{title}"
    );
    // No structured record backs it: the page says the hedge rule's clause
    // once, so the headline does not repeat it.
    assert!(!title.contains("not independently confirmed"), "{title}");
    assert_eq!(
        item.unconfirmed.as_deref(),
        Some("This report is not independently confirmed.")
    );
}

#[test]
fn reports_on_one_entity_and_topic_air_as_one_brief_for_every_outlet() {
    let cfg = config(&["kev", "msrc", "vendor_b", "cisa"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            with_excerpt(
                "msrc",
                "a",
                "Acme patches vulnerability",
                Some("The update covers CVE-2026-0042 in Thing."),
                t - HOUR,
            ),
            news(
                "vendor_b",
                "b",
                "Acme security updates fix vulnerability",
                t - 2 * HOUR,
            ),
            // Linked to the first by its CVE, but it asserts harm: it is
            // neither credited nor quoted.
            news(
                "cisa",
                "c",
                "Hackers target Acme vulnerability CVE-2026-0042",
                t - 3 * HOUR,
            ),
        ],
        t,
    );
    assert_eq!(d.views.briefs.len(), 1, "{:?}", d.rejected);
    let item = &d.views.news[0];
    let title = &item.title;
    // The excerpt's CVE and product, the station's own words.
    assert!(
        title.starts_with(
            "Patch news for Acme Thing: new security updates covering CVE-2026-0042, reported by "
        ),
        "{title}"
    );
    assert!(
        title.contains("Microsoft MSRC") && title.contains("Vendor B") && !title.contains("CISA"),
        "{title}"
    );
    assert!(
        !title.contains("The update covers"),
        "no excerpt wording: {title}"
    );
    assert_eq!(item.cve_ids, vec!["CVE-2026-0042"]);
    assert_eq!(item.credit_ids.len() + item.overflow_credit_ids.len(), 2);
    assert!(
        d.rejected
            .iter()
            .any(|(id, why)| id.starts_with("cisa:") && why == "discovery_only:high_impact:hackers"),
        "{:?}",
        d.rejected
    );
}

#[test]
fn hedged_or_negated_reports_stay_discovery_only_with_the_cue() {
    let cfg = config(&["kev", "msrc", "vendor_b"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            news(
                "msrc",
                "h",
                "Acme Thing vulnerability reportedly found by researchers",
                t - HOUR,
            ),
            news(
                "vendor_b",
                "n",
                "Researchers say Acme denies the vulnerability",
                t - 2 * HOUR,
            ),
        ],
        t,
    );
    assert!(d.views.briefs.is_empty());
    let reason = |source: &str| {
        d.rejected
            .iter()
            .find(|(id, _)| id.starts_with(&format!("{source}:")))
            .map(|(_, why)| why.as_str())
    };
    assert_eq!(reason("msrc"), Some("discovery_only:hedged:reportedly"));
    assert_eq!(reason("vendor_b"), Some("discovery_only:negated:denies"));

    // Not only / no longer are pseudo-triggers, not cues.
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            news(
                "msrc",
                "p",
                "Not only Acme: researchers detail Thing vulnerability",
                t - HOUR,
            ),
        ],
        t,
    );
    assert_eq!(d.views.briefs.len(), 1, "{:?}", d.rejected);
}

/// The live desk of 2026-12-10 merged BleepingComputer's report of a fix
/// for printing faults caused by the November updates into "Patch news
/// for Microsoft: new security updates, reported by BleepingComputer, The
/// Record and BBC News", and the page credits left BBC News out.
#[test]
fn a_merged_brief_credits_every_outlet_it_names_and_no_fault_fix() {
    let cfg = config(&["kev", "msrc", "vendor_b", "cisa", "github_status"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 3 * DAY, t - 10 * MINUTE, None),
            news(
                "vendor_b",
                "fault",
                "Acme fixes printing issues triggered by security updates",
                t - HOUR,
            ),
            news("msrc", "a", "Acme patches 60 vulnerabilities", t - 2 * HOUR),
            news("cisa", "b", "Acme ships security updates", t - 3 * HOUR),
            news("github_status", "c", "Acme security updates", t - 4 * HOUR),
        ],
        t,
    );
    assert_eq!(d.views.news.len(), 1, "{:?}", d.rejected);
    let item = &d.views.news[0];
    let name = |id: &String| {
        d.credits
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.display_name.clone())
            .unwrap()
    };
    assert!(
        item.title
            .starts_with("Patch news for Acme: new security updates, reported by "),
        "{} {:?}",
        item.title,
        d.rejected
    );
    // Two outlets named, both among the shown credits; the third counted
    // and in the overflow; the fault fix neither named nor credited.
    assert_eq!(item.credit_ids.len(), 2);
    for id in &item.credit_ids {
        assert!(
            item.title.contains(&name(id)),
            "{} lacks {}",
            item.title,
            name(id)
        );
    }
    assert!(
        item.title.ends_with(" and 1 other outlet."),
        "{}",
        item.title
    );
    assert_eq!(item.overflow_credit_ids.len(), 1);
    assert!(!item.title.contains("Vendor B"), "{}", item.title);
    assert!(
        item.credit_ids
            .iter()
            .chain(&item.overflow_credit_ids)
            .all(|id| !id.starts_with("vendor_b")),
        "{item:?}"
    );
    assert!(
        d.rejected
            .iter()
            .any(|(id, why)| id.starts_with("vendor_b:") && why == "discovery_only:no_template"),
        "{:?}",
        d.rejected
    );
}
