//! Provider incidents (02 "Statuspage"). An unresolved incident that drops
//! out of a provider's newer document, or whose evidence ages out, has not
//! recovered: disappearance is not proof of recovery. Such an incident is
//! held as unconfirmed, which keeps its scopes' current conditions at
//! unknown until the provider states a resolution or the hold lapses.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use station_contracts::observation::{IncidentState, Outage, Payload};
use station_contracts::publication::{IncidentItem, IncidentPhase, Scope};

use crate::derive::{Deriver, ts};
use crate::resolver::{self, Candidate, Domain, Rejection};
use crate::rules::{self, SourceClass};
use crate::store::{LedgerItem, StoredObservation};
use crate::util::sanitize;

/// Provider phase; `None` when the provider's state is not one we show
/// (scheduled maintenance is not an incident).
pub fn incident_phase(state: IncidentState) -> Option<IncidentPhase> {
    match state {
        IncidentState::Investigating | IncidentState::Identified => Some(IncidentPhase::Disruption),
        IncidentState::Monitoring => Some(IncidentPhase::Recovering),
        IncidentState::Resolved => Some(IncidentPhase::Resolved),
        IncidentState::Unknown | IncidentState::Scheduled => None,
    }
}

pub(crate) struct Incident<'a> {
    pub obs: &'a StoredObservation,
    pub status: &'a Outage,
    pub updated: Option<i64>,
    /// The latest revision passes the resolver's eligibility step.
    pub eligible: bool,
    /// The source has since delivered an accepted body without it.
    pub vanished: bool,
}

/// Incidents prepared for the views and the classifier.
pub(crate) struct IncidentRows<'a> {
    /// Displayable items with their ledger rows, ranked and bounded.
    pub items: Vec<(IncidentItem, LedgerItem)>,
    /// (scopes, evidence, recovering?) for every confirmed open incident.
    pub current_events: Vec<(Vec<Scope>, &'a StoredObservation, bool)>,
    /// Scopes of open incidents that are no longer confirmed.
    pub unconfirmed: Vec<Vec<Scope>>,
}

impl<'a> Deriver<'a> {
    /// Latest revision per (source, incident id), including revisions whose
    /// evidence has aged out within the unconfirmed-incident hold.
    pub(crate) fn incidents(&self) -> BTreeMap<(String, String), Incident<'a>> {
        let mut latest: BTreeMap<(String, String), Incident<'a>> = BTreeMap::new();
        for o in self.all {
            // Outage records from status pages; network and country outages
            // from measurement sources are the outage view's.
            let Payload::Outage(status) = &o.obs.payload else {
                continue;
            };
            if self
                .cfg
                .source(&o.obs.source_id)
                .is_none_or(|s| rules::class_for_role(&s.role) != SourceClass::ServiceStatus)
            {
                continue;
            }
            match resolver::check(self.cfg, o, self.as_of) {
                Ok(()) => {}
                Err(Rejection::Stale)
                    if self.as_of - o.last_received <= rules::UNCONFIRMED_INCIDENT_HOLD => {}
                Err(_) => continue,
            }
            let candidate = Incident {
                obs: o,
                status,
                updated: ts(Some(status.update_at.as_str())),
                eligible: false,
                vanished: false,
            };
            let rank =
                |i: &Incident<'_>| (i.updated, i.obs.last_received, i.obs.obs.digest.clone());
            let key = (o.obs.source_id.clone(), status.incident_id.clone());
            match latest.get(&key) {
                Some(existing) if rank(existing) >= rank(&candidate) => {}
                _ => {
                    latest.insert(key, candidate);
                }
            }
        }
        for incident in latest.values_mut() {
            let o = incident.obs;
            incident.eligible = resolver::check(self.cfg, o, self.as_of).is_ok();
            // Every record of one accepted body carries that body's
            // retrieval time, so a later accepted body that still listed the
            // incident would have moved its sighting forward.
            incident.vanished = self
                .states
                .get(&o.obs.source_id)
                .and_then(|s| s.last_fetched)
                .is_some_and(|t| t > o.last_received);
        }
        latest
    }

    pub(crate) fn incident_rows(
        &mut self,
        all: &BTreeMap<(String, String), Incident<'a>>,
    ) -> IncidentRows<'a> {
        let mut rows = Vec::new();
        let mut current_events = Vec::new();
        let mut unconfirmed = Vec::new();
        for ((source_id, _), incident) in all {
            let s = incident.status;
            let Some(phase) = incident_phase(s.state) else {
                continue;
            };
            let scopes = rules::status_provider_scopes(source_id).to_vec();
            if phase != IncidentPhase::Resolved && (!incident.eligible || incident.vanished) {
                unconfirmed.push(scopes);
                self.evidence.insert(incident.obs.id);
                continue;
            }
            if phase == IncidentPhase::Resolved {
                let resolved = incident.updated.unwrap_or(incident.obs.first_received);
                if self.as_of - resolved > rules::RESOLVED_INCIDENT_WINDOW {
                    continue;
                }
            }
            let Some(source) = self.cfg.source(source_id) else {
                continue;
            };
            let provider = source.attribution.display_name.clone();
            let candidates = [Candidate {
                priority: 0,
                domain: Domain::ServiceImpact,
                obs: incident.obs,
            }];
            let text = |t: &str| sanitize(t, rules::MAX_TEXT_CHARS);
            let key = format!("incident:{provider}:{}", text(&s.incident_id));
            let Some(credited) = self.credit(&key, &candidates, usize::MAX) else {
                continue;
            };
            let item = IncidentItem {
                incident_id: text(&s.incident_id),
                provider,
                title: text(&s.title),
                phase,
                // Observation schema version 2 carries no provider impact.
                provider_severity: None,
                components: s
                    .components
                    .iter()
                    .map(|c| text(c))
                    .filter(|c| !c.is_empty())
                    .take(8)
                    .collect(),
                started_unix: ts(incident.obs.obs.event_at.as_deref()),
                updated_unix: incident.updated,
                credit_ids: credited.ids,
                overflow_credit_ids: credited.overflow,
            };
            if phase != IncidentPhase::Resolved {
                current_events.push((scopes, incident.obs, phase == IncidentPhase::Recovering));
            }
            let phase_rank = match phase {
                IncidentPhase::Disruption => 0u8,
                IncidentPhase::Recovering => 1,
                IncidentPhase::Resolved => 2,
            };
            let key = (
                phase_rank,
                Reverse(incident.updated),
                source_id.clone(),
                s.incident_id.clone(),
            );
            let ledger_item = LedgerItem {
                key: format!("incident:{source_id}:{}", s.incident_id),
                kind: "incident".into(),
                source_id: source_id.clone(),
                label: format!("{}: {}", item.provider, item.title),
                facts: String::new(),
                active: true,
                last_revision: None,
                last_publication_id: None,
            };
            rows.push((key, item, ledger_item));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows.truncate(rules::MAX_INCIDENTS);
        IncidentRows {
            items: rows.into_iter().map(|(_, i, l)| (i, l)).collect(),
            current_events,
            unconfirmed,
        }
    }
}
