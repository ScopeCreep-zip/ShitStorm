//! Conformance with the v0.14 design, derivation rules: outlook evidence,
//! credit overflow, unknown-versus-no, withheld fields, recommendations and
//! unconfirmed incidents, and export validation.

mod common;

use std::collections::BTreeMap;

use common::*;
use serde_json::Value;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::derive::derive;
use station_newsroom::export;
use station_newsroom::publish;
use station_newsroom::store::{Prior, SourceChecks};
use station_newsroom::timeutil::{DAY, HOUR, MINUTE};

// ---- outlook evidence --------------------------------------------------------

#[test]
fn a_recent_kev_addition_is_a_watch_and_only_official_scoped_evidence_warns() {
    let cfg = config(&["kev"]);
    let t = now();
    let catalog = kev("CVE-2026-0001", t - DAY, t - MINUTE, None);
    let d = derive_from(&cfg, std::slice::from_ref(&catalog), t);
    for a in &d.views.conditions {
        assert_ne!(a.outlook, ThreatOutlook::ScopedWarning, "{:?}", a.scope);
    }
    assert_eq!(
        assessment(&d, Scope::Enterprise).outlook,
        ThreatOutlook::Watch
    );

    // An allow-listed official bulletin is scoped threat evidence.
    let directive = published(
        obs(
            "cisa",
            "ED-26-01",
            t - HOUR + MINUTE,
            Payload::Advisory(Advisory {
                guidance: None,
                excerpt: None,
                advisory_id: "ED-26-01".into(),
                title: "Emergency Directive 26-01: Mitigate Acme flaw".into(),
                url: None,
                cves: vec![],
            }),
        ),
        t - HOUR,
    );
    let d = derive_from(&cfg, &[catalog, directive], t);
    assert_eq!(
        assessment(&d, Scope::Enterprise).outlook,
        ThreatOutlook::ScopedWarning
    );
    assert_ne!(
        assessment(&d, Scope::Consumer).outlook,
        ThreatOutlook::ScopedWarning,
        "the directive's scope is organisational only"
    );
    let b = &d.views.bulletins[0];
    assert_eq!(b.scope, Some(Scope::Enterprise));
    assert_eq!(b.issuer.as_deref(), Some("CISA"));
    assert_eq!(b.issued_unix, Some(t - HOUR));
    for a in &d.views.conditions {
        assert_eq!(a.strategic_significance, StrategicSignificance::Unknown);
    }
}

// ---- cards -----------------------------------------------------------------

#[test]
fn every_eligible_credit_is_kept_beyond_the_two_displayed() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, Some(true)),
            record("cve", "CVE-2026-0001", 9.8, t - 2 * DAY),
            epss("CVE-2026-0001", 0.4, t - DAY),
            fix("msrc", "CVE-2026-0001", Some("1.2.3"), t - HOUR),
        ],
        t,
    );
    let card = &d.views.vulnerabilities[0];
    assert_eq!(card.credit_ids.len(), 2);
    let source = |id: &String| id.split('@').next().unwrap().to_string();
    let mut all: Vec<String> = card
        .credit_ids
        .iter()
        .chain(&card.overflow_credit_ids)
        .map(source)
        .collect();
    all.sort();
    assert_eq!(all, ["cve", "epss", "kev", "msrc"]);
    let p = publish::build(&cfg, &d, 1, t).unwrap();
    for id in &card.overflow_credit_ids {
        assert!(p.credit(id).is_some(), "overflow credit {id} resolves");
    }
    assert_eq!(card.known_ransomware_use, Some(true));
}

#[test]
fn ransomware_use_unknown_is_never_reported_as_no() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            kev("CVE-2026-0002", t - DAY, t - MINUTE, Some(true)),
        ],
        t,
    );
    let flag = |cve: &str| {
        d.views
            .vulnerabilities
            .iter()
            .find(|c| c.cve_id == cve)
            .unwrap()
            .known_ransomware_use
    };
    // The catalog states "Known" or "Unknown"; unknown is not "no".
    assert_eq!(flag("CVE-2026-0001"), None);
    assert_eq!(flag("CVE-2026-0002"), Some(true));
    let p = publish::build(&cfg, &d, 1, t).unwrap();
    let export = publish::export_projection(&cfg, &p, &d.claims);
    let facts = |cve: &str| {
        export["claims"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == cve && c["predicate"] == "vulnerability_card")
            .unwrap()["value"]["known_ransomware_use"]
            .clone()
    };
    assert_eq!(facts("CVE-2026-0001"), Value::Null);
    assert_eq!(facts("CVE-2026-0002"), Value::Bool(true));
}

#[test]
fn credited_sources_that_disagree_withhold_the_field_with_a_reason() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            record("cve", "CVE-2026-0001", 9.8, t - 2 * DAY),
            record("nvd", "CVE-2026-0001", 7.5, t - 2 * DAY),
            // A record that states no fixed version does not contradict one
            // that does: schema version 2 has no "no fix" statement.
            fix("msrc", "CVE-2026-0001", Some("1.2.3"), t - HOUR),
            fix("vendor_b", "CVE-2026-0001", None, t - HOUR),
        ],
        t,
    );
    let card = &d.views.vulnerabilities[0];
    assert_eq!((card.cvss_score, card.fix_available), (None, Some(true)));
    let fields: Vec<&str> = card.withheld.iter().map(|w| w.field.as_str()).collect();
    assert_eq!(fields, ["cvss_score"]);
    let reason = &card.withheld[0].reason;
    assert!(reason.contains("cve") && reason.contains("nvd"), "{reason}");
    let p = publish::build(&cfg, &d, 1, t).unwrap();
    let export = publish::export_projection(&cfg, &p, &d.claims);
    let claim = |predicate: &str| {
        export["claims"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == "CVE-2026-0001" && c["predicate"] == predicate)
            .unwrap()
            .clone()
    };
    assert_eq!(
        claim("vulnerability_card")["verification_status"],
        "disputed"
    );
    // The disputed value is shown as attributed alternatives, never merged.
    let cvss = claim("cvss_score");
    assert_eq!(cvss["contested"], true);
    let values: Vec<&str> = cvss["value"]["alternatives"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["value"].as_str().unwrap())
        .collect();
    assert_eq!(values.len(), 2, "{cvss}");
    assert!(
        values.contains(&"9.8") && values.contains(&"7.5"),
        "{values:?}"
    );
}

// ---- recommendations and urgency -----------------------------------------------

#[test]
fn patch_items_carry_their_recommendation_and_drive_action_urgency() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
            fix("vendor_b", "CVE-2026-0009", Some("1.2.3"), t - HOUR),
        ],
        t,
    );
    let kev_item = d
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == "CVE-2026-0001")
        .unwrap();
    let r = kev_item.recommendation.as_ref().unwrap();
    assert_eq!(r.obligation, Obligation::Requirement);
    assert_eq!(r.issuer, "CISA");
    assert_eq!(r.deadline.as_deref(), Some(day(t + 20 * DAY).as_str()));
    assert_eq!(r.action.as_deref(), Some("Apply updates"));
    assert!(
        r.affected_population
            .as_deref()
            .unwrap()
            .contains("BOD 26-04")
    );
    let vendor = d
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == "vendor_b-ADV")
        .unwrap();
    let r = vendor.recommendation.as_ref().unwrap();
    assert_eq!(
        (r.obligation, r.issuer.as_str(), r.published_unix),
        (Obligation::Recommendation, "Vendor B", Some(t - HOUR))
    );
    // The directive binds U.S. federal agencies alone; every other
    // organization reads CISA's recommendation, graded by the 21-day due
    // offset (docs/08 "KEV deadlines").
    let org = kev_item.organization_recommendation.as_ref().unwrap();
    assert_eq!(org.obligation, Obligation::Recommendation);
    assert_eq!(org.urgency, Some(Urgency::Routine));
    let ent = assessment(&d, Scope::Enterprise);
    assert_eq!(ent.action_urgency, ActionUrgency::Recommended);
    assert_eq!(ent.urgency_grade, Some(Urgency::Routine));

    // Without guidance, urgency is unknown, never inferred.
    let d = derive_from(&cfg, &[record("cve", "CVE-2026-0002", 5.0, t - DAY)], t);
    for a in &d.views.conditions {
        assert_eq!(a.action_urgency, ActionUrgency::Unknown);
    }
}

// ---- incidents -------------------------------------------------------------

#[test]
fn an_incident_that_vanishes_without_a_resolution_holds_its_scope_at_unknown() {
    let cfg = config(&["cloudflare_status"]);
    let t = now();
    let open_incident = incident(
        "cloudflare_status",
        "inc-1",
        IncidentState::Investigating,
        t - 10 * MINUTE,
    );
    let snap = snapshot(std::slice::from_ref(&open_incident), t);
    let d = derive(&cfg, &snap, &Prior::default());
    assert_eq!(
        assessment(&d, Scope::InternetInfrastructure).current,
        CurrentCondition::LocalizedIncident
    );

    // The provider has since delivered a body without it.
    let checks = BTreeMap::from([(
        "cloudflare_status".to_string(),
        SourceChecks {
            last_checked: Some(t - MINUTE),
            last_fetched: Some(t - MINUTE),
        },
    )]);
    let d = derive(&cfg, &snap.clone().with_checks(checks), &Prior::default());
    assert_eq!(
        assessment(&d, Scope::InternetInfrastructure).current,
        CurrentCondition::Unknown
    );
    assert!(d.views.incidents.is_empty());

    // Its evidence aging out is not a recovery either...
    let later = t + 2 * HOUR;
    let d = derive_from(&cfg, std::slice::from_ref(&open_incident), later);
    assert_eq!(
        assessment(&d, Scope::InternetInfrastructure).current,
        CurrentCondition::Unknown
    );
    // ...but an explicit resolution is.
    let resolved = incident(
        "cloudflare_status",
        "inc-1",
        IncidentState::Resolved,
        t - MINUTE,
    );
    let d = derive_from(&cfg, &[open_incident, resolved], t);
    assert_ne!(
        assessment(&d, Scope::InternetInfrastructure).current,
        CurrentCondition::Unknown
    );
}

#[test]
fn export_validation_rejects_markup_links_paths_and_keys() {
    for bad in [
        "<script>x</script>",
        "see http://example.com",
        "javascript:alert(1)",
        "/var/lib/station/newsroom.sqlite",
        "C:\\Users\\op",
        "token ghp_abcdefghijklmnopqrstuvwxyz0123",
        "AKIAABCDEFGHIJKLMNOP",
        "aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1xY3z",
    ] {
        assert!(
            export::validate(&Value::String(bad.into())).is_err(),
            "{bad}"
        );
    }
    for good in [
        "https://www.cisa.gov/known-exploited-vulnerabilities-catalog",
        "CVE-2026-0001: listed in the CISA catalog",
        "pub-0123456789abcdef0123456789abcdef",
        "2026-12-09T12:00:00Z",
        // Long only across separators: an advisory id, not a credential.
        "patch:GHSA-abcd-1234-efgh:example-bindings",
        "item:GHSA-4v7x-pqr9-23mf:Microsoft.AspNetCore.Server.Kestrel.Core",
    ] {
        assert!(
            export::validate(&Value::String(good.into())).is_ok(),
            "{good}"
        );
    }

    // Feed text with markup or a foreign scheme is made inert, not exported raw.
    let cfg = config(&["kev"]);
    let t = now();
    let mut o = kev("CVE-2026-0001", t - DAY, t - MINUTE, None);
    if let Payload::Kev(k) = &mut o.payload {
        k.name = "Flaw <b>bold</b> ftp://mirror".into();
    }
    let d = derive_from(&cfg, &[o], t);
    let p = publish::build(&cfg, &d, 1, t).unwrap();
    let projected = publish::export_projection(&cfg, &p, &d.claims);
    assert!(export::validate(&projected).is_ok());
}
