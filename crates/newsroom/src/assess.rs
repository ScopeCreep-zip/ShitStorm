//! The CICM assessment per audience scope (03-impact.md): current
//! conditions, threat outlook, action urgency and strategic significance are
//! computed independently. Media attention is not an input.

use std::collections::BTreeSet;

use station_contracts::observation::Payload;
use station_contracts::publication::{
    ActionUrgency, CurrentCondition, Freshness, Obligation, Scope, ScopeAssessment,
    StrategicSignificance, ThreatOutlook, UnknownReason,
};

use crate::config::Config;
use crate::derive::{Deriver, KevState, SourceState};
use crate::impact::station::{self, Predicate, ScopeLabels};
use crate::resolver::{self, Candidate, Domain, evidence_time};
use crate::rules::{self, SourceClass};
use crate::status::CurrentEvents;
use crate::store::StoredObservation;
use crate::timeutil::{day_of, parse_date};
use crate::vulns::RecommendationInput;

mod credits;

use credits::outlook_expiry;

/// The policy gate for derived severe labels. The rules below never produce
/// a severe state; this is the single place that would stop one regardless.
pub fn gate_current(cfg: &Config, c: CurrentCondition) -> CurrentCondition {
    if c == CurrentCondition::SevereObserved && !cfg.impact.public_severe_labels_enabled {
        CurrentCondition::LocalizedIncident
    } else {
        c
    }
}

/// Why an unknown current condition is unknown, most specific first. `None`
/// only when the rule table could not be evaluated (logged by `labels`).
fn unknown_reason(
    held: bool,
    conflict: bool,
    monitorable: bool,
    feeding: &[(String, SourceState)],
) -> Option<UnknownReason> {
    if held {
        Some(UnknownReason::IncidentUnconfirmed)
    } else if conflict {
        Some(UnknownReason::Conflict)
    } else if !monitorable {
        // No registry source can state the scope's current conditions,
        // enabled or not (docs/08 "Unmonitored audiences").
        Some(UnknownReason::NotMonitored)
    } else if feeding
        .iter()
        .all(|(_, s)| matches!(s.freshness, Freshness::Disabled | Freshness::Unavailable))
    {
        // No enabled monitor, or none has ever delivered.
        Some(UnknownReason::NoCoverage)
    } else if feeding
        .iter()
        .any(|(_, s)| s.freshness != Freshness::Current)
    {
        Some(UnknownReason::Stale)
    } else {
        None
    }
}

/// The rule table's labels for one scope, with the evidence behind each.
struct Labels<'a> {
    current: CurrentCondition,
    current_conflict: bool,
    current_evidence: Vec<&'a StoredObservation>,
    outlook: ThreatOutlook,
    outlook_count: u32,
    outlook_evidence: Vec<&'a StoredObservation>,
    outlook_valid_until_unix: Option<i64>,
}

pub fn gate_outlook(cfg: &Config, o: ThreatOutlook) -> ThreatOutlook {
    if o == ThreatOutlook::SevereThreatWarning && !cfg.impact.public_severe_labels_enabled {
        ThreatOutlook::ScopedWarning
    } else {
        o
    }
}

type Flagged<'a> = Vec<(Vec<Scope>, String, &'a StoredObservation)>;

/// Inputs to the CICM assessment. There is deliberately no media field: the
/// classifier cannot see coverage volume.
pub(crate) struct ClassifierInputs<'a> {
    /// (scopes, evidence, recovering?) for provider incidents and outages
    /// that establish harm, and incidents in their monitoring phase.
    pub current_events: Vec<(Vec<Scope>, &'a StoredObservation, bool)>,
    /// Provider disruptions that establish no harm: each provider's own
    /// statement, which keeps its scopes from "no new reports".
    pub reported: Vec<(Vec<Scope>, &'a StoredObservation)>,
    /// Open incidents no longer confirmed by their provider.
    pub unconfirmed: Vec<Vec<Scope>>,
    /// Official scoped threat evidence: an allow-listed bulletin and the
    /// audience its issuer addresses.
    pub warnings: Flagged<'a>,
    /// Catalogued exploitation: recent KEV additions. Only from a present
    /// catalog snapshot inside its evidence-rules window.
    pub kev_watches: Flagged<'a>,
    /// New CVE records and advisories.
    pub research: Flagged<'a>,
    /// Dated guidance applicable to a scope.
    pub recommendations: Vec<RecommendationInput<'a>>,
    /// The exploitation catalog is present and fresh. Without it nothing
    /// below a watch can be asserted (a catalogued exploitation might be
    /// missing), but warnings and watches resting on their own evidence
    /// stand: source failures do not erase independently valid warnings
    /// (03 "Evidence and decision rules").
    pub kev_known: bool,
}

impl<'a> Deriver<'a> {
    pub(crate) fn classifier_inputs(
        &self,
        kev: &KevState<'a>,
        events: CurrentEvents<'a>,
        bulletins: Flagged<'a>,
        recommendations: Vec<RecommendationInput<'a>>,
    ) -> ClassifierInputs<'a> {
        let mut inputs = ClassifierInputs {
            current_events: events.harm,
            reported: events.reported,
            unconfirmed: events.unconfirmed,
            warnings: bulletins,
            kev_watches: Vec::new(),
            research: Vec::new(),
            recommendations,
            kev_known: kev.source_id.is_some() && kev.snapshot_valid,
        };
        // KEV documents known exploitation, not onset or continuing activity
        // (03 "Evidence and decision rules"): a recent addition is a watch.
        let today = day_of(self.as_of);
        for (cve, &o) in kev.members.iter().filter(|_| inputs.kev_known) {
            if let Payload::Kev(k) = &o.obs.payload
                && let Some(added) = parse_date(&k.date_added)
                && added <= today
                && today - added <= rules::OUTLOOK_KEV_WINDOW_DAYS
            {
                inputs.kev_watches.push((
                    rules::product_scopes(&k.vendor, &k.product),
                    cve.clone(),
                    o,
                ));
            }
        }
        for &o in &self.live {
            match &o.obs.payload {
                Payload::Vulnerability(v) => {
                    // An undated record never counts: its receipt time says
                    // nothing about its age (02 "Freshness and completeness").
                    let Some(time) = Self::dated_time(o) else {
                        continue;
                    };
                    if time > self.as_of + rules::CLOCK_SKEW
                        || self.as_of - time > rules::OUTLOOK_RECORD_WINDOW
                    {
                        continue;
                    }
                    let mut scopes = vec![Scope::Enterprise];
                    for a in &v.affected {
                        let found = a
                            .vendor
                            .as_deref()
                            .map(|vendor| rules::product_scopes(vendor, &a.product));
                        for s in found.unwrap_or_default() {
                            if !scopes.contains(&s) {
                                scopes.push(s);
                            }
                        }
                    }
                    let subject = resolver::vulnerability_cves(v)
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| v.id.clone());
                    // A record alone carries no exploitation evidence
                    // (evidence-rules: vulnerability may set nothing; the
                    // v2 contract has no SSVC field), so it is research.
                    inputs.research.push((scopes, subject, o));
                }
                Payload::Advisory(a) => {
                    let Some(time) = Self::dated_time(o) else {
                        continue;
                    };
                    if time > self.as_of + rules::CLOCK_SKEW
                        || self.as_of - time >= rules::advisory_lifetime(&o.obs.source_id)
                    {
                        continue;
                    }
                    inputs.research.push((
                        rules::advisory_scopes(&o.obs.source_id, a.url.as_deref()).to_vec(),
                        format!("{}\u{1f}{}", o.obs.source_id, a.advisory_id),
                        o,
                    ));
                }
                _ => {}
            }
        }
        inputs
    }

    /// The scope's required-source set (03 "Complete coverage requires a
    /// defined required-source set"; docs/08 "No new reports"): the enabled
    /// status providers mapped to it whose adapter can establish observed
    /// harm. Measurement-only sources can never raise a scope and are not
    /// members; with no member the scope is not covered.
    fn monitors(&self, scope: Scope) -> Vec<(String, SourceState)> {
        self.states
            .iter()
            .filter(|(id, state)| {
                state.class == SourceClass::ServiceStatus
                    && rules::status_coverage_scopes(id).contains(&scope)
                    && self
                        .cfg
                        .source(id)
                        .is_some_and(|s| rules::reports_component_status(&s.adapter))
            })
            .map(|(id, state)| (id.clone(), *state))
            .collect()
    }

    /// Whether any registry source, enabled or not, could join the scope's
    /// required-source set: without one the scope is not monitored, which
    /// enabling a source cannot change.
    fn monitorable(&self, scope: Scope) -> bool {
        self.cfg.sources.iter().any(|(id, source)| {
            rules::class_for_role(&source.role) == SourceClass::ServiceStatus
                && rules::status_coverage_scopes(id).contains(&scope)
                && rules::reports_component_status(&source.adapter)
        })
    }

    /// One assessment per scope; the outputs are computed independently.
    pub(crate) fn assess(&mut self, inputs: &ClassifierInputs<'a>) -> Vec<ScopeAssessment> {
        let mut out = Vec::new();
        for scope in Scope::ALL {
            // -- current conditions: realized, provider-reported consequences
            let events = |recovering: bool| -> Vec<&'a StoredObservation> {
                inputs
                    .current_events
                    .iter()
                    .filter(|(s, _, r)| s.contains(&scope) && *r == recovering)
                    .map(|(_, o, _)| *o)
                    .collect()
            };
            let (disruptions, recovering) = (events(false), events(true));
            let reported: Vec<&'a StoredObservation> = inputs
                .reported
                .iter()
                .filter(|(s, _)| s.contains(&scope))
                .map(|(_, o)| *o)
                .collect();
            let feeding = self.monitors(scope);
            let monitoring_fresh = !feeding.is_empty()
                && feeding
                    .iter()
                    .all(|(_, s)| s.freshness == Freshness::Current);
            let held = inputs.unconfirmed.iter().any(|s| s.contains(&scope));
            // Fresh required sources and no event: complete coverage. A
            // provider's statement that establishes no harm is still a
            // report, so the station's reviewed rule says "no widespread
            // harm established" instead of "no new reports" (docs/08 "No
            // new reports").
            let quiet =
                (monitoring_fresh && !held && disruptions.is_empty() && recovering.is_empty())
                    .then_some(if reported.is_empty() {
                        Predicate::CoverageComplete
                    } else {
                        Predicate::ReviewNoBroadHarm
                    });
            let Labels {
                current,
                current_conflict,
                current_evidence,
                outlook,
                outlook_count,
                outlook_evidence,
                outlook_valid_until_unix,
            } = self.labels(inputs, scope, disruptions, recovering, quiet, held);
            let current = gate_current(self.cfg, current);
            let unknown_reason = (current == CurrentCondition::Unknown)
                .then(|| {
                    let monitorable = self.monitorable(scope);
                    unknown_reason(held, current_conflict, monitorable, &feeding)
                })
                .flatten();
            let current_evidence = if current == CurrentCondition::NoWidespreadHarmEstablished {
                reported
            } else {
                current_evidence
            };

            // -- action urgency: dated guidance that applies to the scope
            let guidance: Vec<_> = inputs
                .recommendations
                .iter()
                .filter(|(s, _, _, _)| s.contains(&scope))
                .collect();
            let action_urgency = if guidance
                .iter()
                .any(|(_, ob, _, _)| *ob == Obligation::Requirement)
            {
                ActionUrgency::Required
            } else if guidance.is_empty() {
                ActionUrgency::Unknown
            } else {
                ActionUrgency::Recommended
            };
            let urgency_grade = guidance.iter().filter_map(|(_, _, u, _)| *u).max();

            // -- credits: each output names only its own evidence, at most
            // the display allowance each (02 "Choose at most two credits
            // per claim"); the row lists them together
            let max = self.cfg.provenance.max_display_credits;
            let key = format!("conditions:{}", scope_key(scope));
            let candidates = |list: &[&'a StoredObservation], domain: fn(&Payload) -> Domain| {
                list.iter()
                    .map(|&o| Candidate {
                        priority: 0,
                        domain: domain(&o.obs.payload),
                        obs: o,
                    })
                    .collect::<Vec<_>>()
            };
            let current_candidates = candidates(&current_evidence, |p| match p {
                Payload::Outage(_) => Domain::Connectivity,
                _ => Domain::ServiceImpact,
            });
            let outlook_candidates = candidates(&outlook_evidence, |p| match p {
                Payload::Advisory(_) => Domain::Attributed,
                _ => Domain::KnownExploitation,
            });
            let urgency_candidates: Vec<_> = guidance
                .iter()
                .map(|(_, ob, _, o)| Candidate {
                    priority: u8::from(*ob != Obligation::Requirement),
                    domain: match o.obs.payload {
                        Payload::Kev(_) => Domain::KnownExploitation,
                        _ => Domain::AffectedVersions,
                    },
                    obs: o,
                })
                .collect();
            let mut overflow_credit_ids = Vec::new();
            let mut axis = |d: &mut Self, list: &[Candidate<'a>]| -> Vec<String> {
                d.credit(&key, list, max).map_or_else(Vec::new, |c| {
                    overflow_credit_ids.extend(c.overflow);
                    c.ids
                })
            };
            let mut current_credit_ids = axis(self, &current_candidates);
            let outlook_credit_ids = axis(self, &outlook_candidates);
            let urgency_credit_ids = axis(self, &urgency_candidates);
            let mut evidence_unix = current_evidence
                .iter()
                .chain(outlook_evidence.iter())
                .filter_map(|o| evidence_time(o))
                .max();
            // A quiet condition rests on its fresh required sources too,
            // each named once: a provider already credited for its report
            // is not credited again for its fetch.
            if quiet.is_some() && current != CurrentCondition::Unknown {
                let room = max.saturating_sub(current_credit_ids.len());
                let (ids, newest) = self.credit_monitors(&key, &feeding, &current_evidence, room);
                evidence_unix = evidence_unix.max(newest);
                current_credit_ids.extend(ids);
            }
            let provider_reports = self.provider_reports(current, &current_evidence);
            let axes = [
                &current_credit_ids,
                &outlook_credit_ids,
                &urgency_credit_ids,
            ];
            let credit_ids = credits::row_credits(axes, max, &mut overflow_credit_ids);
            out.push(ScopeAssessment {
                scope,
                current,
                unknown_reason,
                outlook: gate_outlook(self.cfg, outlook),
                // No stored observation states prospective severity, and no
                // calibrated gate exists (impact-policy `numeric_thresholds`
                // is null): unknown, never derived.
                potential_severity: None,
                action_urgency,
                // No observation kind carries attributed strategic evidence,
                // so the predicate is never satisfiable from stored data.
                strategic_significance: StrategicSignificance::Unknown,
                current_event_count: u32::try_from(current_candidates.len()).unwrap_or(u32::MAX),
                outlook_event_count: outlook_count,
                evidence_unix,
                credit_ids,
                overflow_credit_ids,
                current_credit_ids,
                outlook_credit_ids,
                urgency_credit_ids,
                urgency_grade,
                outlook_valid_until_unix,
                provider_reports,
            });
        }
        out
    }

    /// The scope's labels from the rule table, per event (03;
    /// impact-policy `decision_order`, `aggregate`), with the evidence of
    /// the current condition and of the outlook and the outlook's event
    /// count. `quiet` is the coverage predicate when the scope's required
    /// sources are fresh with no event and no open incident gone quiet;
    /// `held` is such an incident.
    fn labels(
        &self,
        inputs: &ClassifierInputs<'a>,
        scope: Scope,
        disruptions: Vec<&'a StoredObservation>,
        recovering: Vec<&'a StoredObservation>,
        quiet: Option<Predicate>,
        held: bool,
    ) -> Labels<'a> {
        // -- the rule table, per event (03; impact-policy decision_order)
        let mut events: Vec<(String, Predicate, String)> = Vec::new();
        for (list, p, tag) in [
            (&disruptions, Predicate::ObservedHarm, "harm"),
            (&recovering, Predicate::Recovery, "recovery"),
        ] {
            for o in list {
                events.push((format!("{tag}:{}", o.evidence_id()), p, o.evidence_id()));
            }
        }
        if let Some(p) = quiet {
            events.push(("coverage".into(), p, "monitoring".into()));
        }
        let outlook_events = outlook_events(inputs, scope);
        for (id, p, o) in &outlook_events {
            events.push((id.clone(), *p, o.evidence_id()));
        }
        let labels = station::decide(&self.cfg.impact, &scope_key(scope), self.as_of, &events)
            .unwrap_or_else(|e| {
                eprintln!("assess: {} left unknown: {e}", scope_key(scope));
                ScopeLabels {
                    current: "unknown".into(),
                    current_conflict: false,
                    outlook: "unknown".into(),
                    outlook_events: 0,
                }
            });
        let mut current = label(&labels.current).unwrap_or(CurrentCondition::Unknown);
        // An open incident gone quiet without a stated resolution keeps
        // the scope unknown below an observed incident.
        if held && current != CurrentCondition::LocalizedIncident {
            current = CurrentCondition::Unknown;
        }
        let current_evidence = match current {
            CurrentCondition::LocalizedIncident => disruptions,
            CurrentCondition::Recovering => recovering,
            _ => Vec::new(),
        };
        let outlook = label(&labels.outlook).unwrap_or(ThreatOutlook::Unknown);
        let top = match outlook {
            ThreatOutlook::ScopedWarning => Some(Predicate::OfficialWarning),
            ThreatOutlook::Watch => Some(Predicate::CredibleHazard),
            ThreatOutlook::ResearchAdvisory => Some(Predicate::Research),
            _ => None,
        };
        let held_up: Vec<(Predicate, &'a StoredObservation)> = outlook_events
            .iter()
            .filter(|(_, p, _)| Some(*p) == top)
            .map(|(_, p, o)| (*p, *o))
            .collect();
        Labels {
            current,
            current_conflict: labels.current_conflict,
            current_evidence,
            outlook,
            outlook_count: u32::try_from(labels.outlook_events).unwrap_or(u32::MAX),
            outlook_valid_until_unix: held_up
                .iter()
                .filter_map(|(p, o)| outlook_expiry(*p, o))
                .max(),
            outlook_evidence: held_up.into_iter().map(|(_, o)| o).collect(),
        }
    }
}

/// The scope's serialized name (`critical_infrastructure`), the key its
/// claim and ledger entry use.
pub(crate) fn scope_key(scope: Scope) -> String {
    serde_json::to_value(scope)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The scope's outlook events: one per distinct flagged id and predicate.
/// Each rests on its own evidence; a stale catalog only removes what the
/// catalog itself would have supported (research needs it present).
fn outlook_events<'a>(
    inputs: &ClassifierInputs<'a>,
    scope: Scope,
) -> Vec<(String, Predicate, &'a StoredObservation)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let lists: [(&Flagged<'a>, Predicate, &str, bool); 3] = [
        (
            &inputs.warnings,
            Predicate::OfficialWarning,
            "warning",
            true,
        ),
        (
            &inputs.kev_watches,
            Predicate::CredibleHazard,
            "hazard",
            true,
        ),
        (
            &inputs.research,
            Predicate::Research,
            "research",
            inputs.kev_known,
        ),
    ];
    for (list, p, tag, usable) in lists {
        for (scopes, id, o) in list.iter().filter(|_| usable) {
            let event = format!("{tag}:{id}");
            if scopes.contains(&scope) && seen.insert(event.clone()) {
                out.push((event, p, *o));
            }
        }
    }
    out
}

/// A rule-table label as its typed enum; the table only emits labels the
/// publication contract names.
fn label<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.into())).ok()
}
