//! Which evidence speaks for which audience (docs/08 "Audience evidence").
//! On 11 December 2026 the board read critical infrastructure "not
//! monitored" and emerging technology "insufficient evidence" while the
//! KEV catalog listed F5 AI Guardrails and Red Team: an AI product filed
//! under an edge-equipment vendor reached no AI audience, and no source
//! could state industrial operations' current conditions.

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

/// A KEV entry for `vendor`'s `product`, listed yesterday.
fn listed(cve: &str, vendor: &str, product: &str, t: i64) -> Observation {
    let mut o = kev(cve, t - DAY, t - MINUTE, None);
    if let Payload::Kev(k) = &mut o.payload {
        k.vendor = vendor.into();
        k.product = product.into();
    }
    seal(o)
}

/// The provider's page fetched now with nothing open.
fn answered(source: &str, t: i64) -> Observation {
    let mut o = incident(source, "old", IncidentState::Resolved, t - MINUTE);
    if let Payload::Outage(s) = &mut o.payload {
        s.update_at = format_rfc3339(t - 3 * DAY);
    }
    seal(o)
}

/// An open incident of `source` naming `component`, in partial outage.
fn open_on(source: &str, id: &str, component: &str, t: i64) -> Observation {
    let mut o = incident(source, id, IncidentState::Investigating, t - MINUTE);
    if let Payload::Outage(s) = &mut o.payload {
        s.components = vec![component.into()];
    }
    seal(o)
}

fn row(d: &Derived, scope: Scope) -> (CurrentCondition, ThreatOutlook) {
    let a = assessment(d, scope);
    (a.current, a.outlook)
}

#[test]
fn a_kev_listed_ai_product_puts_emerging_technology_under_a_watch() {
    let cfg = config(&["kev", "anthropic_status"]);
    let t = now();
    let quiet = answered("anthropic_status", t);
    let before = derive_from(
        &cfg,
        &[
            listed("CVE-2026-145717", "F5", "BIG-IP APM", t),
            quiet.clone(),
        ],
        t,
    );
    assert_eq!(
        row(&before, Scope::EmergingTechnology),
        (CurrentCondition::NoNewReports, ThreatOutlook::Unknown),
        "edge equipment alone says nothing about AI"
    );
    let after = derive_from(
        &cfg,
        &[
            listed("CVE-2026-145717", "F5", "BIG-IP APM", t),
            listed("CVE-2026-144435", "F5", "AI Guardrails and Red Team", t),
            quiet,
        ],
        t,
    );
    assert_eq!(
        row(&after, Scope::EmergingTechnology),
        (CurrentCondition::NoNewReports, ThreatOutlook::Watch)
    );
    let a = assessment(&after, Scope::EmergingTechnology);
    assert_eq!(a.outlook_event_count, 1, "only the AI product counts");
    // F5 stays internet infrastructure's too.
    assert_eq!(
        row(&after, Scope::InternetInfrastructure).1,
        ThreatOutlook::Watch
    );
}

#[test]
fn a_new_record_for_an_ai_project_is_research_for_emerging_technology() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let catalog = kev("CVE-2026-0001", t - 40 * DAY, t - MINUTE, None);
    let mut langflow = record("cve", "CVE-2026-0099", 9.8, t - HOUR);
    if let Payload::Vulnerability(v) = &mut langflow.payload {
        v.affected[0].vendor = Some("IBM".into());
        v.affected[0].product = "Langflow".into();
    }
    let langflow = seal(langflow);
    let d = derive_from(&cfg, std::slice::from_ref(&catalog), t);
    assert_eq!(row(&d, Scope::EmergingTechnology).1, ThreatOutlook::Unknown);
    let d = derive_from(&cfg, &[catalog, langflow], t);
    assert_eq!(
        row(&d, Scope::EmergingTechnology).1,
        ThreatOutlook::ResearchAdvisory
    );
}

#[test]
fn whatsapp_and_windows_listings_reach_consumers() {
    let cfg = config(&["kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[listed("CVE-2026-1", "Microsoft", "Exchange Server", t)],
        t,
    );
    assert_ne!(row(&d, Scope::Consumer).1, ThreatOutlook::Watch);
    for (vendor, product) in [("Meta Platforms", "WhatsApp"), ("Microsoft", "Windows")] {
        let d = derive_from(&cfg, &[listed("CVE-2026-2", vendor, product, t)], t);
        assert_eq!(
            row(&d, Scope::Consumer).1,
            ThreatOutlook::Watch,
            "{product}"
        );
    }
}

#[test]
fn siemens_industrial_cloud_states_critical_infrastructures_current_conditions() {
    let t = now();
    // Without the provider enabled the audience has no fresh monitor.
    let d = derive_from(
        &config(&["cloudflare_status"]),
        &[answered("cloudflare_status", t)],
        t,
    );
    assert_eq!(
        (
            assessment(&d, Scope::CriticalInfrastructure).current,
            assessment(&d, Scope::CriticalInfrastructure).unknown_reason
        ),
        (CurrentCondition::Unknown, Some(UnknownReason::NoCoverage))
    );

    let cfg = config(&["siemens_cloud"]);
    let d = derive_from(&cfg, &[answered("siemens_cloud", t)], t);
    assert_eq!(
        assessment(&d, Scope::CriticalInfrastructure).current,
        CurrentCondition::NoNewReports
    );

    // An Insights Hub outage is harm to plant operations.
    let ops = open_on("siemens_cloud", "ops", "Insights Hub OEE", t);
    let d = derive(
        &cfg,
        &snapshot_with(
            std::slice::from_ref(&ops),
            &[("ops", components(&ops, ComponentStatus::MajorOutage))],
            t,
        ),
        &Prior::default(),
    );
    assert_eq!(
        assessment(&d, Scope::CriticalInfrastructure).current,
        CurrentCondition::LocalizedIncident
    );
    // A parts-portal outage on the same page is the enterprises' only.
    let parts = open_on("siemens_cloud", "parts", "PartQuest Portal", t);
    let d = derive(
        &cfg,
        &snapshot_with(
            std::slice::from_ref(&parts),
            &[("parts", components(&parts, ComponentStatus::MajorOutage))],
            t,
        ),
        &Prior::default(),
    );
    assert_eq!(
        assessment(&d, Scope::Enterprise).current,
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        assessment(&d, Scope::CriticalInfrastructure).current,
        CurrentCondition::NoNewReports
    );
}

#[test]
fn a_copilot_outage_on_githubs_page_is_harm_to_emerging_technology() {
    let cfg = config(&["github_status", "anthropic_status"]);
    let t = now();
    let quiet = answered("anthropic_status", t);
    let actions = open_on("github_status", "actions", "Actions", t);
    let d = derive_from(&cfg, &[actions, quiet.clone()], t);
    assert_eq!(
        assessment(&d, Scope::EmergingTechnology).current,
        CurrentCondition::NoNewReports
    );
    let copilot = open_on("github_status", "copilot", "Copilot", t);
    let d = derive_from(&cfg, &[copilot, quiet], t);
    assert_eq!(
        assessment(&d, Scope::EmergingTechnology).current,
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        assessment(&d, Scope::Developer).current,
        CurrentCondition::LocalizedIncident
    );
}
