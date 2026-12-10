//! The CICM assessment per audience scope (03-impact.md): current
//! conditions, threat outlook, action urgency and strategic significance are
//! computed independently. Media attention is not an input.

use std::collections::BTreeSet;

use station_contracts::observation::Payload;
use station_contracts::publication::{
    ActionUrgency, CurrentCondition, Freshness, Obligation, Scope, ScopeAssessment,
    StrategicSignificance, ThreatOutlook,
};

use crate::config::Config;
use crate::derive::{Deriver, KevState, SourceState};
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
            let (current, current_evidence) = if !disruptions.is_empty() {
                (CurrentCondition::LocalizedIncident, disruptions)
            } else if held {
                // An open incident went quiet without a stated resolution.
                (CurrentCondition::Unknown, Vec::new())
            } else if !recovering.is_empty() {
                (CurrentCondition::Recovering, recovering)
            } else if monitoring_fresh {
                (CurrentCondition::NoNewReports, Vec::new())
            } else {
                // Missing or stale monitoring is unknown, never "all clear".
                (CurrentCondition::Unknown, Vec::new())
            };

            // -- threat outlook: prospective, from exploitation evidence only
            let (outlook, outlook_count, outlook_evidence) = outlook_for(inputs, scope);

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
                current: gate_current(self.cfg, current),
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

/// The threat outlook for one scope, its distinct-event count and evidence.
/// Each level rests on its own evidence; a stale catalog only removes what
/// the catalog itself would have supported.
fn outlook_for<'a>(
    inputs: &ClassifierInputs<'a>,
    scope: Scope,
) -> (ThreatOutlook, u32, Vec<&'a StoredObservation>) {
    let pick = |lists: &[&Flagged<'a>]| {
        let hits: Vec<_> = lists
            .iter()
            .flat_map(|l| l.iter())
            .filter(|(s, _, _)| s.contains(&scope))
            .collect();
        let ids: BTreeSet<&String> = hits.iter().map(|(_, id, _)| id).collect();
        (
            u32::try_from(ids.len()).unwrap_or(u32::MAX),
            hits.iter().map(|(_, _, o)| *o).collect::<Vec<_>>(),
        )
    };
    let (warn_n, warn) = pick(&[&inputs.warnings]);
    let (watch_n, watch) = pick(&[&inputs.watches, &inputs.kev_watches]);
    let (research_n, research) = pick(&[&inputs.research]);
    if warn_n > 0 {
        (ThreatOutlook::ScopedWarning, warn_n, warn)
    } else if watch_n > 0 {
        (ThreatOutlook::Watch, watch_n, watch)
    } else if inputs.kev_known && research_n > 0 {
        (ThreatOutlook::ResearchAdvisory, research_n, research)
    } else {
        (ThreatOutlook::Unknown, 0, Vec::new())
    }
}
