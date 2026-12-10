//! The CICM qualitative rule table (03 "Impact model"; v0.21
//! `intelligence/impact-policy.json` `decision_order`, `effect_classes`,
//! `preview_severe`; `contracts/impact-vector.schema.json`): one evidence
//! vector per event and audience to the two preview outputs, the severity
//! attributes and the public label projection, then per-scope ordering in
//! which recovery of one event never clears another. A port of the design's
//! `tools/impact_model.py`; `tests/impact.rs` holds it to the design's
//! expected results.

use serde::Serialize;
use serde_json::{Map, Value, json};
use station_contracts::observation::{canonical_json, sha256_hex};

use crate::config::ImpactPolicy;
use crate::timeutil::parse_rfc3339;

pub(crate) mod station;
mod vector;

use vector::Window;
pub use vector::{Conflicts, Dimensions, Phases, Predicate, Predicates, Qualified, Vector};

const SEVERITY: [&str; 5] = ["unknown", "negligible", "limited", "material", "severe"];
const URGENCY: [&str; 4] = ["unknown", "routine", "accelerated", "immediate"];
const SIGNIFICANCE: [&str; 4] = ["unknown", "routine", "significant", "high"];

fn rank(order: &[&str], value: &str) -> usize {
    order.iter().position(|v| *v == value).unwrap_or(0)
}

fn highest<'v>(order: &[&str], values: impl Iterator<Item = &'v str>) -> String {
    values
        .max_by_key(|v| rank(order, v))
        .unwrap_or("unknown")
        .to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub current_conditions: String,
    pub threat_outlook: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Projection {
    pub current_conditions: String,
    pub threat_outlook: String,
    /// A label limit, never a publication authorization.
    pub authorized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reason {
    pub conditions: String,
    pub outlook: String,
}

/// The rule table's result for one vector; serialises to the design's
/// `impact-results.json` entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImpactResult {
    pub event_id: String,
    pub scope: String,
    pub region_id: Option<String>,
    pub as_of: String,
    pub policy_version: String,
    pub input_digest: String,
    pub preview: Preview,
    pub public_label_projection: Projection,
    pub potential_severity: String,
    pub realized_severity: String,
    pub action_urgency: String,
    pub strategic_significance: String,
    pub preparedness_claim_ids: Vec<String>,
    pub strategic_claim_ids: Vec<String>,
    pub reason: Reason,
    pub coverage: String,
    pub predicate_evidence: Map<String, Value>,
    pub potential_effects: Vec<Value>,
    pub realized_effects: Vec<Value>,
    pub exposure_established: bool,
    pub feasibility_established: bool,
    pub media_used: bool,
    pub public_severe_gate: bool,
}

fn time(s: &str) -> Result<i64, String> {
    parse_rfc3339(s).ok_or_else(|| format!("{s:?} is not RFC 3339"))
}

/// Evidence is active at `t` when it has evidence ids and `t` lies in its
/// validity interval; a reversed interval is an error, not inactivity.
fn active(w: &Window<'_>, t: i64) -> Result<bool, String> {
    if w.evidence_ids.is_empty() {
        return Ok(false);
    }
    let known = time(w.known_at)?;
    let end = time(w.valid_until)?;
    if end <= known {
        return Err("invalid evidence validity".into());
    }
    let start = w.valid_from.map_or(Ok(known), time)?;
    if start >= end {
        return Err("invalid evidence interval".into());
    }
    Ok(known <= t && start <= t && t < end)
}

fn check_quantity(q: &Value) -> Result<(), String> {
    if q.is_null() {
        return Ok(());
    }
    let num = |k: &str| q.get(k).and_then(Value::as_f64);
    let (lo, hi) = (num("lower"), num("upper"));
    if lo.is_none() && hi.is_none() {
        return Err("quantity without a bound".into());
    }
    if let (Some(l), Some(h)) = (lo, hi)
        && l > h
    {
        return Err("quantity bounds reversed".into());
    }
    let denominator = num("denominator");
    let denominator_unit = q.get("denominator_unit").and_then(Value::as_str);
    if denominator.is_none() != denominator_unit.is_none() {
        return Err("denominator/unit mismatch".into());
    }
    let unit = q.get("unit").and_then(Value::as_str);
    if unit == Some("percent") && [lo, hi].into_iter().flatten().any(|v| v > 100.0) {
        return Err("percent out of range".into());
    }
    if denominator_unit.is_some()
        && denominator_unit == unit
        && let (Some(d), Some(h)) = (denominator, hi)
        && h > d
    {
        return Err("numerator exceeds same-unit population".into());
    }
    Ok(())
}

/// Qualifying effects per phase (potential, realized), each with its
/// confidence: consequence dimensions only, high or moderate confidence,
/// active at `t`.
fn qualifying_effects(
    policy: &ImpactPolicy,
    dimensions: &Dimensions,
    t: i64,
) -> Result<[Vec<(String, Value)>; 2], String> {
    let mut effects: [Vec<(String, Value)>; 2] = [Vec::new(), Vec::new()];
    for (dim, phases) in dimensions.iter() {
        for (i, entries) in [&phases.potential, &phases.realized]
            .into_iter()
            .enumerate()
        {
            for raw_entry in entries {
                let e: vector::EffectEntry =
                    serde_json::from_value(raw_entry.clone()).map_err(|e| e.to_string())?;
                check_quantity(&e.quantity)?;
                if !active(&e.window(), t)? {
                    continue;
                }
                let grade = policy
                    .effect_classes
                    .get(dim)
                    .and_then(|c| c.get(&e.effect))
                    .ok_or_else(|| format!("{dim}: unknown effect {:?}", e.effect))?;
                if !policy.consequence_dimensions.iter().any(|d| d == dim)
                    || !matches!(e.confidence.as_str(), "high" | "moderate")
                {
                    continue;
                }
                let mut out = Map::new();
                out.insert("dimension".into(), json!(dim));
                out.insert("grade".into(), json!(grade));
                if let Value::Object(m) = raw_entry {
                    out.extend(m.clone());
                }
                effects[i].push((e.confidence.clone(), Value::Object(out)));
            }
        }
    }
    Ok(effects)
}

/// The records of this vector's scope that are active at `t`; none while
/// that axis is in conflict.
fn in_scope<'v, T>(
    records: &'v [T],
    conflict: bool,
    scope: &str,
    t: i64,
    key: impl Fn(&'v T) -> (&'v str, Window<'v>),
) -> Result<Vec<&'v T>, String> {
    let mut out = Vec::new();
    if conflict {
        return Ok(out);
    }
    for r in records {
        let (s, w) = key(r);
        if s == scope && active(&w, t)? {
            out.push(r);
        }
    }
    Ok(out)
}

/// Assess one vector (the raw JSON, so the input digest is over exactly
/// what was given).
pub fn assess(policy: &ImpactPolicy, raw: &Value) -> Result<ImpactResult, String> {
    let v: Vector = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
    let t = time(&v.as_of)?;

    let mut predicate_evidence = Map::new();
    let mut held = |name: &str, p: &Option<Predicate>| -> Result<bool, String> {
        let Some(p) = p else { return Ok(false) };
        if !active(&p.window(), t)? {
            return Ok(false);
        }
        predicate_evidence.insert(name.into(), json!(p.evidence_ids));
        Ok(true)
    };
    let p = &v.predicates;
    let coverage_complete = held("coverage_complete", &p.coverage_complete)?;
    let review_no_broad_harm = held("review_no_broad_harm", &p.review_no_broad_harm)?;
    let observed_harm = held("observed_harm", &p.observed_harm)?;
    let recovery = held("recovery", &p.recovery)?;
    let research = held("research", &p.research)?;
    let credible_hazard = held("credible_hazard", &p.credible_hazard)?;
    let confirmed_activity = held("confirmed_activity", &p.confirmed_activity)?;
    let official_warning = held("official_warning", &p.official_warning)?;

    let effects = qualifying_effects(policy, &v.dimensions, t)?;
    // A moderate-confidence severe effect stays uncertain: it neither
    // grades severe nor is downgraded into an invented certainty.
    let severity = |list: &[(String, Value)]| {
        highest(
            &SEVERITY,
            list.iter().filter_map(|(confidence, e)| {
                let grade = e.get("grade")?.as_str()?;
                (!(grade == "severe" && confidence != "high")).then_some(grade)
            }),
        )
    };
    let mut potential = severity(&effects[0]);
    let mut realized = severity(&effects[1]);
    let exposure =
        v.qualified_exposure.value == "established" && active(&v.qualified_exposure.window(), t)?;
    let feasible = v.practical_feasibility.value == "established"
        && active(&v.practical_feasibility.window(), t)?;

    let (mut current, mut reason_current) = ("unknown", "insufficient_evidence");
    if v.conflicts.conditions {
        reason_current = "material_conditions_conflict";
        realized = "unknown".into();
    } else if observed_harm && realized == "severe" {
        (current, reason_current) = ("severe_observed", "affirmative_current_severe_consequence");
    } else if let Some((label, why)) = [
        (recovery, "recovering", "recovery"),
        (observed_harm, "localized_incident", "observed_harm"),
        (
            review_no_broad_harm,
            "no_widespread_harm_established",
            "review_no_broad_harm",
        ),
        (coverage_complete, "no_new_reports", "coverage_complete"),
    ]
    .into_iter()
    .find_map(|(on, label, why)| on.then_some((label, why)))
    {
        (current, reason_current) = (label, why);
    }

    let (mut outlook, mut reason_outlook) = ("unknown", "insufficient_evidence");
    if v.conflicts.outlook {
        reason_outlook = "material_outlook_conflict";
        potential = "unknown".into();
    } else if (confirmed_activity || official_warning)
        && credible_hazard
        && exposure
        && feasible
        && potential == "severe"
    {
        (outlook, reason_outlook) = (
            "severe_threat_warning",
            "qualified_exposure_feasibility_consequence_and_activity",
        );
    } else if let Some((label, why)) = [
        (confirmed_activity, "scoped_warning", "confirmed_activity"),
        (official_warning, "scoped_warning", "official_warning"),
        (credible_hazard, "watch", "credible_hazard"),
        (research, "research_advisory", "research"),
    ]
    .into_iter()
    .find_map(|(on, label, why)| on.then_some((label, why)))
    {
        (outlook, reason_outlook) = (label, why);
    }

    let actions = in_scope(
        &v.preparedness,
        v.conflicts.preparedness,
        &v.scope,
        t,
        |a| (a.scope.as_str(), a.window()),
    )?;
    let strategies = in_scope(&v.strategic, v.conflicts.strategic, &v.scope, t, |s| {
        (s.scope.as_str(), s.window())
    })?;
    let public = |label: &str, severe: &str, projected: &str| {
        if !policy.public_severe_labels_enabled && label == severe {
            projected.to_string()
        } else {
            label.to_string()
        }
    };
    Ok(ImpactResult {
        event_id: v.event_id.clone(),
        scope: v.scope.clone(),
        region_id: v.region_id.clone(),
        as_of: v.as_of.clone(),
        policy_version: policy.version.clone(),
        input_digest: sha256_hex(canonical_json(raw).as_bytes()),
        preview: Preview {
            current_conditions: current.into(),
            threat_outlook: outlook.into(),
        },
        public_label_projection: Projection {
            current_conditions: public(current, "severe_observed", "localized_incident"),
            threat_outlook: public(outlook, "severe_threat_warning", "scoped_warning"),
            authorized: false,
        },
        potential_severity: potential,
        realized_severity: realized,
        action_urgency: highest(&URGENCY, actions.iter().map(|a| a.urgency.as_str())),
        strategic_significance: highest(
            &SIGNIFICANCE,
            strategies.iter().map(|s| s.significance.as_str()),
        ),
        preparedness_claim_ids: actions.iter().map(|a| a.claim_id.clone()).collect(),
        strategic_claim_ids: strategies.iter().map(|s| s.claim_id.clone()).collect(),
        reason: Reason {
            conditions: reason_current.into(),
            outlook: reason_outlook.into(),
        },
        coverage: if coverage_complete {
            "complete"
        } else {
            "unknown"
        }
        .into(),
        predicate_evidence,
        potential_effects: effects[0].iter().map(|(_, e)| e.clone()).collect(),
        realized_effects: effects[1].iter().map(|(_, e)| e.clone()).collect(),
        exposure_established: exposure,
        feasibility_established: feasible,
        media_used: false,
        public_severe_gate: policy.public_severe_labels_enabled,
    })
}

const CURRENT_ORDER: [&str; 6] = [
    "unknown",
    "no_new_reports",
    "no_widespread_harm_established",
    "recovering",
    "localized_incident",
    "severe_observed",
];
const OUTLOOK_ORDER: [&str; 5] = [
    "unknown",
    "research_advisory",
    "watch",
    "scoped_warning",
    "severe_threat_warning",
];

/// Every distinct event of one scope, most significant first (current
/// condition, then outlook, then event id). Each event keeps its own
/// result, so a recovering event never clears another's incident.
/// Coverage is complete only if every event's is.
pub struct ScopeOrder<'a> {
    pub events: Vec<&'a ImpactResult>,
    pub coverage_complete: bool,
}

pub fn order_scope<'a>(results: &'a [ImpactResult], scope: &str) -> Result<ScopeOrder<'a>, String> {
    let mut events: Vec<&ImpactResult> = results.iter().filter(|r| r.scope == scope).collect();
    let mut ids: Vec<&str> = events.iter().map(|r| r.event_id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != events.len() {
        return Err("multiple revisions of same event; choose as-of first".into());
    }
    events.sort_by(|a, b| {
        rank(&CURRENT_ORDER, &b.preview.current_conditions)
            .cmp(&rank(&CURRENT_ORDER, &a.preview.current_conditions))
            .then(
                rank(&OUTLOOK_ORDER, &b.preview.threat_outlook)
                    .cmp(&rank(&OUTLOOK_ORDER, &a.preview.threat_outlook)),
            )
            .then(a.event_id.cmp(&b.event_id))
    });
    let coverage_complete = !events.is_empty() && events.iter().all(|r| r.coverage == "complete");
    Ok(ScopeOrder {
        events,
        coverage_complete,
    })
}

/// Which way outlook labels rank, for callers comparing two results.
pub fn outlook_rank(label: &str) -> usize {
    rank(&OUTLOOK_ORDER, label)
}
