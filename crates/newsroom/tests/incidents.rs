//! Open provider incidents and how long they stay current (docs/08
//! "Provider incidents"). A status page lists an incident while the
//! provider holds it open, so an incident still listed by a current
//! document is current however long since the provider edited it. One that
//! no current document lists holds its scopes unknown, never "no new
//! reports"; after 72 hours without a statement it is a stale open
//! incident.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::extension::ComponentStatus;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::derive::{Derived, derive};
use station_newsroom::store::Prior;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339, parse_rfc3339};

/// An open incident last listed at `listed`, last updated by the provider
/// at `updated`.
fn open(listed: i64, updated: i64) -> Observation {
    let mut o = incident("github_status", "i1", IncidentState::Identified, listed);
    if let Payload::Outage(s) = &mut o.payload {
        s.update_at = format_rfc3339(updated);
    }
    o.observed_at = Some(format_rfc3339(updated));
    seal(o)
}

/// A resolved incident from days ago, listed at `listed`: proof the
/// provider's document was fetched then.
fn resolved_long_ago(listed: i64) -> Observation {
    let mut o = incident("github_status", "old", IncidentState::Resolved, listed);
    if let Payload::Outage(s) = &mut o.payload {
        s.update_at = format_rfc3339(listed - 3 * DAY);
    }
    seal(o)
}

fn reason(d: &Derived, why: &str) -> bool {
    d.rejected
        .iter()
        .any(|(id, r)| id.starts_with("github_status:i1") && r == why)
}

fn why(d: &Derived, scope: Scope) -> (CurrentCondition, Option<UnknownReason>) {
    let a = assessment(d, scope);
    (a.current, a.unknown_reason)
}

#[test]
fn a_still_listed_incident_is_current_however_long_the_provider_is_silent() {
    let cfg = config(&["github_status"]);
    let t = now();
    for silent in [10 * MINUTE, 5 * HOUR, 71 * HOUR] {
        let d = derive_from(&cfg, &[open(t - MINUTE, t - silent)], t);
        assert_eq!(d.views.incidents.len(), 1, "silent {silent}s");
        assert_eq!(
            why(&d, Scope::Developer),
            (CurrentCondition::LocalizedIncident, None),
            "silent {silent}s"
        );
    }
}

#[test]
fn an_incident_no_current_document_lists_holds_its_scopes_unknown() {
    let cfg = config(&["github_status"]);
    let t = now();
    let held = (
        CurrentCondition::Unknown,
        Some(UnknownReason::IncidentUnconfirmed),
    );

    // Vanished: a newer accepted document no longer lists it, unresolved.
    let gone = derive_from(
        &cfg,
        &[
            open(t - 40 * MINUTE, t - 2 * HOUR),
            resolved_long_ago(t - MINUTE),
        ],
        t,
    );
    assert_eq!(gone.views.incidents, []);
    assert_eq!(why(&gone, Scope::Developer), held);

    // Last listed more than the outage window ago: the provider has not
    // stated it since, whatever the reason.
    let unlisted = derive_from(&cfg, &[open(t - 2 * HOUR, t - 2 * HOUR)], t);
    assert_eq!(unlisted.views.incidents, []);
    assert_eq!(why(&unlisted, Scope::Developer), held);
    assert!(reason(&unlisted, "provider_incident_open_no_recent_update"));
}

#[test]
fn an_incident_silent_for_72_hours_is_stale_even_while_listed() {
    let cfg = config(&["github_status"]);
    let t = now();
    let d = derive_from(&cfg, &[open(t - MINUTE, t - 80 * HOUR)], t);
    assert_eq!(d.views.incidents, []);
    assert_ne!(
        assessment(&d, Scope::Developer).current,
        CurrentCondition::LocalizedIncident
    );
    assert_ne!(
        assessment(&d, Scope::Developer).current,
        CurrentCondition::Recovering
    );
    assert!(reason(&d, "stale_open_incident_provider_never_resolved"));
}

/// The live Cloudflare incident of 2026-12-10 (fcxza02y1yhq) as the
/// newsroom stored it: last edited 18:07:37Z, still listed by the 21:08:08Z
/// fetch, four city components in degraded performance. It held internet
/// infrastructure and enterprise at unknown for three hours.
fn live_cloudflare(as_of: i64) -> Derived {
    let at = |s: &str| parse_rfc3339(s).unwrap();
    let mut o = incident(
        "cloudflare_status",
        "fcxza02y1yhq",
        IncidentState::Identified,
        at("2026-12-10T21:08:08Z"),
    );
    if let Payload::Outage(s) = &mut o.payload {
        s.provider = "Cloudflare Status".into();
        s.title = "Increased HTTP Errors in a few locations in the Middle East and Africa".into();
        s.components = vec![
            "Beirut, Lebanon - (BEY)".into(),
            "Lagos, Nigeria - (LOS)".into(),
            "Luanda, Angola - (LAD)".into(),
            "Abidjan, Côte d’Ivoire - (ABJ)".into(),
        ];
        s.observed_impact = Some("minor".into());
        s.url = Some("https://www.cloudflarestatus.com/incidents/fcxza02y1yhq".into());
        s.update_at = "2026-12-10T18:07:37Z".into();
    }
    o.revision = "2026-12-10T18:07:37Z".into();
    o.event_at = Some("2026-12-10T14:57:27Z".into());
    o.published_at = Some("2026-12-10T14:57:27Z".into());
    o.observed_at = Some("2026-12-10T18:07:37Z".into());
    let o = seal(o);
    let facts = components(&o, ComponentStatus::DegradedPerformance);
    derive(
        &config(&["cloudflare_status"]),
        &snapshot_with(&[o], &[("fcxza02y1yhq", facts)], as_of),
        &Prior::default(),
    )
}

#[test]
fn the_live_cloudflare_incident_is_a_report_and_not_unknown() {
    let d = live_cloudflare(parse_rfc3339("2026-12-10T21:10:00Z").unwrap());
    for scope in [Scope::InternetInfrastructure, Scope::Enterprise] {
        let row = assessment(&d, scope);
        assert_eq!(
            (row.current, row.unknown_reason),
            (CurrentCondition::NoWidespreadHarmEstablished, None),
            "{scope:?}"
        );
        assert_eq!(row.provider_reports.len(), 1, "{scope:?}");
    }
    assert_eq!(d.views.incidents.len(), 1);
    assert_eq!(d.views.incidents[0].phase, IncidentPhase::Disruption);

    // Had no fetch listed it for over an hour, it would be held unknown.
    let later = live_cloudflare(parse_rfc3339("2026-12-10T22:09:00Z").unwrap());
    assert_eq!(
        why(&later, Scope::Enterprise),
        (
            CurrentCondition::Unknown,
            Some(UnknownReason::IncidentUnconfirmed)
        )
    );
}

/// Narration says why visibility is poor: every unknown current condition
/// carries its reason, and a known one carries none.
#[test]
fn unknown_conditions_say_why() {
    let cfg = config(&["github_status"]);
    let t = now();
    let unknown = |r| (CurrentCondition::Unknown, Some(r));
    let fresh = derive_from(&cfg, &[open(t - MINUTE, t - 10 * MINUTE)], t);
    assert_eq!(
        why(&fresh, Scope::Developer),
        (CurrentCondition::LocalizedIncident, None)
    );
    // github_status monitors developers, not consumers, and no source in
    // this registry serves consumers.
    assert_eq!(
        why(&fresh, Scope::Consumer),
        unknown(UnknownReason::NotMonitored)
    );
    let never = derive_from(&cfg, &[], t);
    assert_eq!(
        why(&never, Scope::Developer),
        unknown(UnknownReason::NoCoverage)
    );
    let mut old = incident(
        "github_status",
        "old",
        IncidentState::Resolved,
        t - 2 * HOUR,
    );
    old.published_at = Some(format_rfc3339(t - 3 * DAY));
    let stale = derive_from(&cfg, &[seal(old)], t);
    assert_eq!(why(&stale, Scope::Developer), unknown(UnknownReason::Stale));
}
