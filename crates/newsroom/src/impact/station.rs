//! The station's assessment inputs as impact vectors: each current event of
//! a scope becomes one vector with the single predicate its evidence
//! qualifies (an allow-listed provider disruption is `observed_harm`, its
//! monitoring phase `recovery`, an allow-listed bulletin `official_warning`,
//! a recent KEV addition `credible_hazard`, an attributed advisory or CVE
//! record `research`), and fresh monitoring with no event is a
//! `coverage_complete` vector, or `review_no_broad_harm` when a provider
//! states a disruption that establishes no harm (the station's reviewed
//! build-time rule is the review; docs/08 "No new reports"). The rule table then grades each event and
//! the scope shows its most significant event, so a recovering event never
//! clears another event's incident (impact-policy `aggregate`).
//!
//! Every input has already passed its own freshness rule upstream, so each
//! predicate is valid for the instant assessed and no longer.

use serde_json::json;

use super::{ImpactResult, assess, order_scope, outlook_rank};
use crate::config::ImpactPolicy;
use crate::timeutil::format_rfc3339;

/// The predicates the station's structured inputs can qualify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Predicate {
    ObservedHarm,
    Recovery,
    OfficialWarning,
    CredibleHazard,
    Research,
    CoverageComplete,
    ReviewNoBroadHarm,
}

impl Predicate {
    fn key(self) -> &'static str {
        match self {
            Predicate::ObservedHarm => "observed_harm",
            Predicate::Recovery => "recovery",
            Predicate::OfficialWarning => "official_warning",
            Predicate::CredibleHazard => "credible_hazard",
            Predicate::Research => "research",
            Predicate::CoverageComplete => "coverage_complete",
            Predicate::ReviewNoBroadHarm => "review_no_broad_harm",
        }
    }
}

const PREDICATES: [&str; 8] = [
    "coverage_complete",
    "review_no_broad_harm",
    "observed_harm",
    "recovery",
    "research",
    "credible_hazard",
    "confirmed_activity",
    "official_warning",
];

fn vector(
    scope: &str,
    as_of: i64,
    event_id: &str,
    p: Predicate,
    evidence_id: &str,
) -> serde_json::Value {
    let (now, until) = (format_rfc3339(as_of), format_rfc3339(as_of + 1));
    let mut predicates = serde_json::Map::new();
    for name in PREDICATES {
        predicates.insert(name.into(), serde_json::Value::Null);
    }
    predicates.insert(
        p.key().into(),
        json!({"evidence_ids": [evidence_id], "known_at": now, "valid_until": until}),
    );
    let none =
        json!({"value": "unknown", "evidence_ids": [], "known_at": now, "valid_until": until});
    json!({
        "version": 1, "event_id": event_id, "scope": scope, "region_id": null, "as_of": now,
        "conflicts": {"conditions": false, "outlook": false, "preparedness": false, "strategic": false},
        "predicates": predicates, "dimensions": super::Dimensions::default(),
        "qualified_exposure": none, "practical_feasibility": none,
        "preparedness": [], "strategic": [],
    })
}

/// The scope's public current-conditions and outlook labels, and how many
/// distinct events hold the outlook.
pub(crate) struct ScopeLabels {
    pub current: String,
    /// The event shown for current conditions was left unknown because its
    /// evidence is in material conflict (impact-policy reason code).
    pub current_conflict: bool,
    pub outlook: String,
    pub outlook_events: usize,
}

/// Grade each `(event id, predicate, evidence id)` of `scope` and take the
/// most significant event per output.
pub(crate) fn decide(
    policy: &ImpactPolicy,
    scope: &str,
    as_of: i64,
    events: &[(String, Predicate, String)],
) -> Result<ScopeLabels, String> {
    let results: Vec<ImpactResult> = events
        .iter()
        .map(|(id, p, evidence)| assess(policy, &vector(scope, as_of, id, *p, evidence)))
        .collect::<Result<_, _>>()?;
    let order = order_scope(&results, scope)?;
    let label = |r: &ImpactResult| r.public_label_projection.current_conditions.clone();
    let current = order
        .events
        .first()
        .map_or_else(|| "unknown".into(), |r| label(r));
    let outlook = order
        .events
        .iter()
        .map(|r| r.public_label_projection.threat_outlook.clone())
        .max_by_key(|o| outlook_rank(o))
        .unwrap_or_else(|| "unknown".into());
    let current_conflict = order
        .events
        .first()
        .is_some_and(|r| r.reason.conditions == "material_conditions_conflict");
    Ok(ScopeLabels {
        current_conflict,
        outlook_events: order
            .events
            .iter()
            .filter(|r| r.public_label_projection.threat_outlook == outlook && outlook != "unknown")
            .count(),
        current,
        outlook,
    })
}
