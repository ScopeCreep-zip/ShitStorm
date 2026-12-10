//! Provider incidents that stay open without a recent provider statement
//! (evidence-rules `outage`: one hour): never a current disruption, never
//! "no new reports" while the provider still lists them, and after 72
//! hours recorded as stale open incidents.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339};

/// An open incident still listed at `t`, last updated by the provider at
/// `updated`.
fn quiet(t: i64, updated: i64) -> Observation {
    let mut o = incident("github_status", "i1", IncidentState::Identified, t - MINUTE);
    if let Payload::Outage(s) = &mut o.payload {
        s.update_at = format_rfc3339(updated);
    }
    o.observed_at = Some(format_rfc3339(updated));
    seal(o)
}

#[test]
fn a_quiet_open_incident_holds_its_scopes_unknown_then_goes_stale() {
    let cfg = config(&["github_status"]);
    let t = now();
    let reason = |d: &station_newsroom::derive::Derived, why: &str| {
        d.rejected
            .iter()
            .any(|(id, r)| id.starts_with("github_status:") && r == why)
    };

    let fresh = derive_from(&cfg, &[quiet(t, t - 10 * MINUTE)], t);
    assert_eq!(fresh.views.incidents.len(), 1);
    assert_eq!(
        assessment(&fresh, Scope::Developer).current,
        CurrentCondition::LocalizedIncident
    );

    let quiet_5h = derive_from(&cfg, &[quiet(t, t - 5 * HOUR)], t);
    assert!(quiet_5h.views.incidents.is_empty());
    assert_eq!(
        assessment(&quiet_5h, Scope::Developer).current,
        CurrentCondition::Unknown
    );
    assert!(reason(&quiet_5h, "provider_incident_open_no_recent_update"));

    let quiet_80h = derive_from(&cfg, &[quiet(t, t - 80 * HOUR)], t);
    assert!(quiet_80h.views.incidents.is_empty());
    assert_ne!(
        assessment(&quiet_80h, Scope::Developer).current,
        CurrentCondition::LocalizedIncident
    );
    assert!(reason(
        &quiet_80h,
        "stale_open_incident_provider_never_resolved"
    ));
}

/// Narration says why visibility is poor: every unknown current condition
/// carries its reason, and a known one carries none.
#[test]
fn unknown_conditions_say_why() {
    let cfg = config(&["github_status"]);
    let t = now();
    let why = |d: &station_newsroom::derive::Derived, scope| {
        let a = assessment(d, scope);
        (a.current, a.unknown_reason)
    };
    let fresh = derive_from(&cfg, &[quiet(t, t - 10 * MINUTE)], t);
    assert_eq!(
        why(&fresh, Scope::Developer),
        (CurrentCondition::LocalizedIncident, None)
    );
    let unknown = |r| (CurrentCondition::Unknown, Some(r));
    // github_status monitors developers, not consumers.
    assert_eq!(
        why(&fresh, Scope::Consumer),
        unknown(UnknownReason::NoCoverage)
    );
    let held = derive_from(&cfg, &[quiet(t, t - 5 * HOUR)], t);
    assert_eq!(
        why(&held, Scope::Developer),
        unknown(UnknownReason::IncidentUnconfirmed)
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
