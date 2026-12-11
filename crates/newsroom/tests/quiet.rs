//! What an audience's current condition rests on (docs/08 "Provider
//! incidents" and "No new reports"). The live station called a Cloudflare
//! incident whose only affected component was "degraded performance" an
//! isolated disruption, and called consumers calm with no consumer-facing
//! status provider fresh.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::extension::ComponentStatus;
use station_contracts::observation::*;
use station_contracts::publication::{CurrentCondition, Scope, ThreatOutlook, UnknownReason};
use station_newsroom::derive::{Derived, derive};
use station_newsroom::store::Prior;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339};

/// A resolved incident from long ago: the provider answered, nothing open.
fn quiet(source: &str, received: i64) -> Observation {
    let mut o = incident(source, "old", IncidentState::Resolved, received);
    if let Payload::Outage(s) = &mut o.payload {
        s.update_at = format_rfc3339(received - 3 * DAY);
    }
    seal(o)
}

/// The live Beirut incident: open, its one component degraded.
fn beirut(t: i64, status: ComponentStatus) -> Derived {
    let cfg = config(&["cloudflare_status"]);
    let mut o = incident(
        "cloudflare_status",
        "fcxza02y1yhq",
        IncidentState::Investigating,
        t - MINUTE,
    );
    if let Payload::Outage(s) = &mut o.payload {
        s.title = "Increased HTTP Errors in Beirut".into();
        s.components = vec!["Beirut, Lebanon - (BEY)".into()];
    }
    let o = seal(o);
    let facts = components(&o, status);
    derive(
        &cfg,
        &snapshot_with(&[o], &[("fcxza02y1yhq", facts)], t),
        &Prior::default(),
    )
}

fn sources(d: &Derived, ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| d.credits.iter().find(|c| &c.id == id))
        .map(|c| c.source_id.clone())
        .collect()
}

#[test]
fn a_degraded_incident_is_a_report_and_not_a_disruption() {
    let t = now();
    let d = beirut(t, ComponentStatus::DegradedPerformance);
    for scope in [Scope::Enterprise, Scope::InternetInfrastructure] {
        let row = assessment(&d, scope);
        assert_eq!(
            row.current,
            CurrentCondition::NoWidespreadHarmEstablished,
            "{scope:?}"
        );
        let report = &row.provider_reports[0];
        assert_eq!(
            (report.provider.as_str(), report.statement.as_str()),
            ("Cloudflare", "Increased HTTP Errors in Beirut")
        );
        assert_eq!(sources(&d, &report.credit_ids), ["cloudflare_status"]);
        assert_eq!(sources(&d, &row.current_credit_ids), ["cloudflare_status"]);
    }
    assert_eq!(
        d.views.incidents.len(),
        1,
        "the incident still airs as a report"
    );

    // The same incident with the component in partial outage is harm.
    let d = beirut(t, ComponentStatus::PartialOutage);
    let row = assessment(&d, Scope::Enterprise);
    assert_eq!(row.current, CurrentCondition::LocalizedIncident);
    assert_eq!(row.provider_reports, Vec::new());
}

#[test]
fn an_incident_without_component_status_sets_no_condition() {
    let cfg = config(&["cloudflare_status"]);
    let t = now();
    let o = incident(
        "cloudflare_status",
        "x",
        IncidentState::Identified,
        t - MINUTE,
    );
    let d = derive(
        &cfg,
        &snapshot_with(&[o], &[("x", Vec::new())], t),
        &Prior::default(),
    );
    let row = assessment(&d, Scope::Enterprise);
    assert_ne!(row.current, CurrentCondition::LocalizedIncident);
    assert_ne!(
        row.current,
        CurrentCondition::NoNewReports,
        "a report blocks calm"
    );
}

#[test]
fn an_audience_without_a_required_status_provider_has_no_coverage() {
    // IODA measures connectivity; it states no provider harm, so it never
    // makes an audience's required set.
    let t = now();
    let cfg = config(&["ioda", "cloudflare_status"]);
    let d = derive_from(&cfg, &[quiet("cloudflare_status", t - MINUTE)], t);
    // Developers, critical infrastructure and emerging technology have a
    // registry provider that is not enabled here (github_status,
    // siemens_cloud, anthropic_status); no source in this registry can
    // monitor consumers.
    for (scope, reason) in [
        (Scope::Developer, UnknownReason::NoCoverage),
        (Scope::Consumer, UnknownReason::NotMonitored),
        (Scope::CriticalInfrastructure, UnknownReason::NoCoverage),
        (Scope::EmergingTechnology, UnknownReason::NoCoverage),
    ] {
        let row = assessment(&d, scope);
        assert_eq!(
            (row.current, row.unknown_reason),
            (CurrentCondition::Unknown, Some(reason)),
            "{scope:?}"
        );
    }
    let row = assessment(&d, Scope::InternetInfrastructure);
    assert_eq!(row.current, CurrentCondition::NoNewReports);
    assert_eq!(sources(&d, &row.current_credit_ids), ["cloudflare_status"]);
}

#[test]
fn an_advisory_is_outlook_evidence_and_does_not_block_calm() {
    let cfg = config(&["cloudflare_status", "msrc", "kev"]);
    let t = now();
    let advisory = published(
        obs(
            "msrc",
            "CVE-2026-122215",
            t - HOUR,
            Payload::Advisory(Advisory {
                advisory_id: "CVE-2026-122215".into(),
                title: "Windows Cryptographic Services Remote Code Execution Vulnerability".into(),
                cves: vec!["CVE-2026-122215".into()],
                excerpt: None,
                url: None,
                guidance: None,
            }),
        ),
        t - 2 * HOUR,
    );
    let catalog = kev("CVE-2026-0001", t - 40 * DAY, t - MINUTE, None);
    let d = derive_from(
        &cfg,
        &[quiet("cloudflare_status", t - MINUTE), catalog, advisory],
        t,
    );
    let row = assessment(&d, Scope::Enterprise);
    assert_eq!(
        (row.current, row.outlook),
        (
            CurrentCondition::NoNewReports,
            ThreatOutlook::ResearchAdvisory
        )
    );
    assert_eq!(sources(&d, &row.current_credit_ids), ["cloudflare_status"]);
    assert_eq!(sources(&d, &row.outlook_credit_ids), ["msrc"]);
}

#[test]
fn an_undated_record_never_counts_as_research() {
    let cfg = config(&["cve", "kev"]);
    let t = now();
    let catalog = kev("CVE-2026-0001", t - 40 * DAY, t - MINUTE, None);
    let dated = record("cve", "CVE-2026-3000", 9.8, t - HOUR);
    let mut undated = dated.clone();
    undated.published_at = None;
    let undated = seal(undated);
    let outlook = |o: &Observation| {
        let d = derive_from(&cfg, &[catalog.clone(), o.clone()], t);
        assessment(&d, Scope::Enterprise).outlook
    };
    assert_eq!(outlook(&dated), ThreatOutlook::ResearchAdvisory);
    assert_eq!(outlook(&undated), ThreatOutlook::Unknown);
}
