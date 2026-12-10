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
use crate::resolver::{self, Candidate, Domain, credit_for_source, evidence_time};
use crate::rules::{self, SourceClass};
use crate::store::StoredObservation;
use crate::timeutil::{day_of, parse_date};
use crate::vulns::RecommendationInput;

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
    feeding: &[(String, SourceState)],
) -> Option<UnknownReason> {
    if held {
        Some(UnknownReason::IncidentUnconfirmed)
    } else if conflict {
        Some(UnknownReason::Conflict)
    } else if feeding
        .iter()
        .all(|(_, s)| matches!(s.freshness, Freshness::Disabled | Freshness::Unavailable))
    {
        // No monitor, or none has ever delivered.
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
    /// (scopes, evidence, recovering?) for provider incidents and outages.
    pub current_events: Vec<(Vec<Scope>, &'a StoredObservation, bool)>,
    /// Open incidents no longer confirmed by their provider.
    pub unconfirmed: Vec<Vec<Scope>>,
    /// Current confirmed exploitation (SSVC "active") or official scoped
    /// threat evidence (an allow-listed bulletin and its stated scope).
    pub warnings: Flagged<'a>,
    /// SSVC proof-of-concept with automatable + total impact.
    pub watches: Flagged<'a>,
    /// Catalogued exploitation: recent KEV additions. Only from a present,
    /// fresh catalog.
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
        current_events: Vec<(Vec<Scope>, &'a StoredObservation, bool)>,
        unconfirmed: Vec<Vec<Scope>>,
        bulletins: Flagged<'a>,
        recommendations: Vec<RecommendationInput<'a>>,
    ) -> ClassifierInputs<'a> {
        let mut inputs = ClassifierInputs {
            current_events,
            unconfirmed,
            warnings: bulletins,
            watches: Vec::new(),
            kev_watches: Vec::new(),
            research: Vec::new(),
            recommendations,
            kev_known: kev.source_id.is_some() && kev.fresh,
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
                inputs
                    .kev_watches
                    .push((rules::vendor_scopes(&k.vendor), cve.clone(), o));
            }
        }
        for &o in &self.live {
            match &o.obs.payload {
                Payload::Vulnerability(v) => {
                    let time = Self::item_time(o);
                    if time > self.as_of + rules::CLOCK_SKEW
                        || self.as_of - time > rules::OUTLOOK_RECORD_WINDOW
                    {
                        continue;
                    }
                    let mut scopes = vec![Scope::Enterprise];
                    for a in &v.affected {
                        for s in a
                            .vendor
                            .as_deref()
                            .map(rules::vendor_scopes)
                            .unwrap_or_default()
                        {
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
                        rules::advisory_source_scopes(&o.obs.source_id).to_vec(),
                        format!("{}\u{1f}{}", o.obs.source_id, a.advisory_id),
                        o,
                    ));
                }
                _ => {}
            }
        }
        inputs
    }

    /// Enabled sources that monitor `scope` for realized consequences.
    fn monitors(&self, scope: Scope) -> Vec<(String, SourceState)> {
        self.states
            .iter()
            .filter(|(id, state)| match state.class {
                SourceClass::ServiceStatus => rules::status_provider_scopes(id).contains(&scope),
                SourceClass::Outage => rules::OUTAGE_SOURCE_SCOPES.contains(&scope),
                _ => false,
            })
            .map(|(id, state)| (id.clone(), *state))
            .collect()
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
            let feeding = self.monitors(scope);
            let monitoring_fresh = !feeding.is_empty()
                && feeding
                    .iter()
                    .all(|(_, s)| s.freshness == Freshness::Current);
            let held = inputs.unconfirmed.iter().any(|s| s.contains(&scope));
            let Labels {
                current,
                current_conflict,
                current_evidence,
                outlook,
                outlook_count,
                outlook_evidence,
            } = self.labels(
                inputs,
                scope,
                disruptions,
                recovering,
                monitoring_fresh && !held,
                held,
            );
            let current = gate_current(self.cfg, current);
            let unknown_reason = (current == CurrentCondition::Unknown)
                .then(|| unknown_reason(held, current_conflict, &feeding))
                .flatten();

            // -- action urgency: dated guidance that applies to the scope
            let guidance: Vec<_> = inputs
                .recommendations
                .iter()
                .filter(|(s, _, _)| s.contains(&scope))
                .collect();
            let action_urgency = if guidance
                .iter()
                .any(|(_, ob, _)| *ob == Obligation::Requirement)
            {
                ActionUrgency::Required
            } else if guidance.is_empty() {
                ActionUrgency::Unknown
            } else {
                ActionUrgency::Recommended
            };

            // -- credits: share the display allowance between the outputs
            let each = if !current_evidence.is_empty() && !outlook_evidence.is_empty() {
                1
            } else {
                usize::MAX
            };
            let mut credit_ids = Vec::new();
            let mut overflow_credit_ids = Vec::new();
            let key = format!("conditions:{}", scope_key(scope));
            let current_candidates: Vec<_> = current_evidence
                .iter()
                .map(|&o| Candidate {
                    priority: 0,
                    domain: match o.obs.payload {
                        Payload::Outage(_) => Domain::Connectivity,
                        _ => Domain::ServiceImpact,
                    },
                    obs: o,
                })
                .collect();
            let outlook_candidates: Vec<_> = outlook_evidence
                .iter()
                .map(|&o| Candidate {
                    priority: 0,
                    domain: match o.obs.payload {
                        Payload::Advisory(_) => Domain::Attributed,
                        _ => Domain::KnownExploitation,
                    },
                    obs: o,
                })
                .collect();
            for candidates in [&current_candidates, &outlook_candidates] {
                if let Some(c) = self.credit(&key, candidates, each) {
                    credit_ids.extend(c.ids);
                    overflow_credit_ids.extend(c.overflow);
                }
            }
            let room = self
                .cfg
                .provenance
                .max_display_credits
                .saturating_sub(credit_ids.len());
            if room > 0 {
                let urgency_candidates: Vec<_> = guidance
                    .iter()
                    .map(|(_, ob, o)| Candidate {
                        priority: u8::from(*ob != Obligation::Requirement),
                        domain: match o.obs.payload {
                            Payload::Kev(_) => Domain::KnownExploitation,
                            _ => Domain::AffectedVersions,
                        },
                        obs: o,
                    })
                    .collect();
                if let Some(c) = self.credit(&key, &urgency_candidates, room) {
                    credit_ids.extend(c.ids);
                    overflow_credit_ids.extend(c.overflow);
                }
            }
            let mut evidence_unix = current_evidence
                .iter()
                .chain(outlook_evidence.iter())
                .filter_map(|o| evidence_time(o))
                .max();
            if current == CurrentCondition::NoNewReports {
                evidence_unix = evidence_unix.max(self.credit_monitors(&feeding, &mut credit_ids));
            }
            credit_ids.sort();
            credit_ids.dedup();
            overflow_credit_ids.sort();
            overflow_credit_ids.dedup();
            overflow_credit_ids.retain(|id| !credit_ids.contains(id));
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
            });
        }
        out
    }

    /// The scope's labels from the rule table, per event (03;
    /// impact-policy `decision_order`, `aggregate`), with the evidence of
    /// the current condition and of the outlook and the outlook's event
    /// count. `coverage` is fresh monitoring with no open incident gone
    /// quiet; `held` is such an incident.
    fn labels(
        &self,
        inputs: &ClassifierInputs<'a>,
        scope: Scope,
        disruptions: Vec<&'a StoredObservation>,
        recovering: Vec<&'a StoredObservation>,
        coverage: bool,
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
        // Fresh monitoring with no current event is complete coverage;
        // an open incident gone quiet is not.
        if disruptions.is_empty() && recovering.is_empty() && coverage {
            events.push((
                "coverage".into(),
                Predicate::CoverageComplete,
                "monitoring".into(),
            ));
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
        let outlook_evidence: Vec<&'a StoredObservation> = outlook_events
            .iter()
            .filter(|(_, p, _)| Some(*p) == top)
            .map(|(_, _, o)| *o)
            .collect();
        let outlook_count = u32::try_from(labels.outlook_events).unwrap_or(u32::MAX);
        Labels {
            current,
            current_conflict: labels.current_conflict,
            current_evidence,
            outlook,
            outlook_count,
            outlook_evidence,
        }
    }

    /// "No new reports" rests on fresh monitoring: credit the monitors, with
    /// their last accepted fetch as the time. Returns the newest such time.
    fn credit_monitors(
        &mut self,
        feeding: &[(String, SourceState)],
        credit_ids: &mut Vec<String>,
    ) -> Option<i64> {
        let mut monitors = feeding.to_vec();
        monitors.sort_by_key(|(id, _)| {
            let rank = self
                .cfg
                .authority_rank("service_impact", id)
                .min(self.cfg.authority_rank("connectivity", id));
            (rank, id.clone())
        });
        let mut groups = BTreeSet::new();
        let room = self
            .cfg
            .provenance
            .max_display_credits
            .saturating_sub(credit_ids.len());
        let mut credits = Vec::new();
        let mut newest = None;
        for (id, state) in monitors {
            let Some(source) = self.cfg.source(&id) else {
                continue;
            };
            if credits.len() < room
                && groups.insert(source.attribution.publisher_group.clone())
                && let Some(c) = credit_for_source(self.cfg, &id, state.last_fetched)
            {
                credits.push(c);
            }
            newest = newest.max(state.last_fetched);
        }
        credit_ids.extend(self.keep(credits));
        newest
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
    let lists: [(&Flagged<'a>, Predicate, &str, bool); 4] = [
        (
            &inputs.warnings,
            Predicate::OfficialWarning,
            "warning",
            true,
        ),
        (&inputs.watches, Predicate::CredibleHazard, "hazard", true),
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
