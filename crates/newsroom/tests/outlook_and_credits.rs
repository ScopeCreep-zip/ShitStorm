//! Derivation gaps closed against the v0.14 design: outputs that rest on
//! their own evidence when another source is stale, overflow credits on
//! every item kind, completeness of trend days and validity of guidance.

#[expect(
    dead_code,
    reason = "these tests derive; the store fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, day_of};

fn active(source: &str, cve: &str, at: i64) -> Observation {
    let mut o = record(source, cve, 9.8, at);
    if let Payload::Vulnerability(v) = &mut o.payload {
        v.ssvc = Some(Ssvc {
            exploitation: "active".into(),
            automatable: "yes".into(),
            technical_impact: "total".into(),
        });
    }
    o
}

fn news(source: &str, title: &str, at: i64) -> Observation {
    published(
        obs(
            source,
            &format!("{source}-story"),
            at + MINUTE,
            Payload::News(News {
                guid: format!("{source}-story"),
                title: title.into(),
                url: None,
                cve_ids: vec![],
                updated_at: None,
            }),
        ),
        at,
    )
}

#[test]
fn a_stale_catalog_does_not_erase_warnings_resting_on_their_own_evidence() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    // The catalog was last retrieved a day ago: stale.
    let catalog = kev("CVE-2026-0009", t - 2 * DAY, t - DAY, None);
    let d = derive_from(
        &cfg,
        &[catalog.clone(), active("cve", "CVE-2026-0001", t - HOUR)],
        t,
    );
    assert_eq!(
        assessment(&d, Scope::Enterprise).outlook,
        ThreatOutlook::ScopedWarning,
        "official active-exploitation evidence stands without a fresh catalog"
    );
    // Without it, nothing below a watch can be asserted: unknown, never quiet.
    let research = record("cve", "CVE-2026-0002", 5.0, t - HOUR);
    let d = derive_from(&cfg, &[catalog, research], t);
    for a in &d.views.conditions {
        assert_eq!(a.outlook, ThreatOutlook::Unknown, "{:?}", a.scope);
        assert_eq!(a.potential_severity, None);
    }
}

#[test]
fn overflow_credits_are_kept_for_news_advisories_and_conditions() {
    let cfg = config(&["kev", "cve", "nvd", "msrc", "vendor_b", "cisa"]);
    let t = now();
    let title = "Acme Thing flaw exploited in the wild";
    let advisory = |source: &str| {
        published(
            obs(
                source,
                "ACME-2026-1",
                t - HOUR + MINUTE,
                Payload::Advisory(Advisory {
                    advisory_id: "ACME-2026-1".into(),
                    title: "Acme Thing security update".into(),
                    url: None,
                    cve_ids: vec!["CVE-2026-0001".into()],
                    updated_at: None,
                    summary: None,
                    withdrawn: false,
                }),
            ),
            t - HOUR,
        )
    };
    let d = derive_from(
        &cfg,
        &[
            news("msrc", title, t - 30 * MINUTE),
            news("vendor_b", title, t - 20 * MINUTE),
            news("nvd", title, t - 10 * MINUTE),
            advisory("msrc"),
            advisory("vendor_b"),
            advisory("cve"),
            active("cve", "CVE-2026-0001", t - HOUR),
            active("nvd", "CVE-2026-0002", t - HOUR),
            active("msrc", "CVE-2026-0003", t - HOUR),
        ],
        t,
    );
    let publication = station_newsroom::publish::build(&cfg, &d, 1, t).unwrap();
    let check = |what: &str, shown: &[String], overflow: &[String]| {
        assert!(shown.len() <= 2, "{what}: {shown:?}");
        assert!(!overflow.is_empty(), "{what}: the third origin is kept");
        for id in shown.iter().chain(overflow) {
            assert!(publication.credit(id).is_some(), "{what}: {id} resolves");
        }
        assert!(overflow.iter().all(|id| !shown.contains(id)), "{what}");
    };
    let story = &d.views.news[0];
    check("news", &story.credit_ids, &story.overflow_credit_ids);
    let adv = &d.views.advisories[0];
    check("advisory", &adv.credit_ids, &adv.overflow_credit_ids);
    let enterprise = assessment(&d, Scope::Enterprise);
    check(
        "conditions",
        &enterprise.credit_ids,
        &enterprise.overflow_credit_ids,
    );
}

#[test]
fn trend_days_say_whether_the_catalog_covered_them_completely() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[kev("CVE-2026-0001", t - 2 * DAY, t - MINUTE, None)],
        t,
    );
    let trend = d.views.kev_trend.as_ref().unwrap();
    let today = station_newsroom::timeutil::format_day(day_of(t));
    for day in &trend.days {
        assert_eq!(day.complete, day.date != today, "{}", day.date);
    }
}

#[test]
fn recommendations_carry_the_end_of_their_validity() {
    let cfg = config(&["kev", "vendor_b"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            fix(
                "vendor_b",
                "CVE-2026-0009",
                Remediation::VendorFix,
                t - HOUR,
            ),
        ],
        t,
    );
    for item in &d.views.patches {
        let r = item.recommendation.as_ref().unwrap();
        let until = r.valid_until_unix.unwrap();
        assert!(
            until > t,
            "{}: still valid at the assessment",
            item.advisory_id
        );
    }
    assert!(!d.views.patches.is_empty());
}

#[test]
fn general_news_stays_discovery_only_with_its_reason() {
    let cfg = config(&["msrc"]);
    let t = now();
    let general = news(
        "msrc",
        "Global Warming Surpassed a Grim Marker in November",
        t - HOUR,
    );
    let cyber = news(
        "nvd",
        "Australian minister likens cyberattacks to wildfires: manageable but inevitable",
        t - HOUR,
    );
    let d = derive_from(&cfg, &[general, cyber], t);
    let titles: Vec<&str> = d.views.news.iter().map(|n| n.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Australian minister likens cyberattacks to wildfires: manageable but inevitable"]
    );
    assert!(
        d.rejected
            .iter()
            .any(|(id, why)| id.starts_with("msrc:") && why == "not_security_relevant"),
        "{:?}",
        d.rejected
    );
    let claim = d.claims.iter().find(|c| c.predicate == "reported").unwrap();
    assert_eq!(
        claim.value["relevance"],
        "news-relevance-1@1:term:cyberattacks"
    );
}
