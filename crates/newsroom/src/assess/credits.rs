//! What each assessment output rests on: the fresh required sources behind
//! a quiet condition, the provider statements behind "no widespread harm
//! established", and how long an outlook's evidence holds.

use std::collections::BTreeSet;

use station_contracts::observation::Payload;
use station_contracts::publication::{CurrentCondition, ProviderReport};

use crate::derive::{Deriver, SourceState};
use crate::impact::station::Predicate;
use crate::resolver::{Candidate, Domain, credit_for_source};
use crate::rules;
use crate::store::StoredObservation;
use crate::timeutil::{DAY, parse_date};
use crate::util::sanitize;

impl<'a> Deriver<'a> {
    /// A provider's statement behind "no widespread harm established",
    /// credited to the provider alone.
    fn provider_report(&mut self, o: &'a StoredObservation) -> Option<ProviderReport> {
        let Payload::Outage(s) = &o.obs.payload else {
            return None;
        };
        let provider = self
            .cfg
            .source(&o.obs.source_id)?
            .attribution
            .display_name
            .clone();
        let statement = sanitize(&s.title, rules::MAX_TEXT_CHARS);
        let key = format!(
            "incident:{provider}:{}",
            sanitize(&s.incident_id, rules::MAX_TEXT_CHARS)
        );
        let candidate = Candidate {
            priority: 0,
            domain: Domain::ServiceImpact,
            obs: o,
        };
        let credited = self.credit(&key, &[candidate], usize::MAX)?;
        (!statement.is_empty()).then_some(ProviderReport {
            provider,
            statement,
            credit_ids: credited.ids,
        })
    }

    /// The statements behind "no widespread harm established"; none for
    /// any other condition.
    pub(super) fn provider_reports(
        &mut self,
        current: CurrentCondition,
        reports: &[&'a StoredObservation],
    ) -> Vec<ProviderReport> {
        if current != CurrentCondition::NoWidespreadHarmEstablished {
            return Vec::new();
        }
        reports
            .iter()
            .filter_map(|o| self.provider_report(o))
            .collect()
    }

    /// The fresh required sources' credits for a quiet condition, at most
    /// `room` of them (one per publisher group, by authority), and the
    /// newest last accepted fetch among them. A source already credited
    /// for a report in `named` is not credited again for its fetch. Each
    /// credit's evidence is the source's newest accepted record, recorded
    /// in `key`'s lineage.
    pub(super) fn credit_monitors(
        &mut self,
        key: &str,
        feeding: &[(String, SourceState)],
        named: &[&StoredObservation],
        room: usize,
    ) -> (Vec<String>, Option<i64>) {
        let mut monitors: Vec<_> = (feeding.iter())
            .filter(|(id, _)| !named.iter().any(|o| &o.obs.source_id == id))
            .cloned()
            .collect();
        monitors.sort_by_key(|(id, _)| (self.cfg.authority_rank("service_impact", id), id.clone()));
        let mut groups = BTreeSet::new();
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
                let record = self
                    .all
                    .iter()
                    .filter(|o| o.obs.source_id == id && o.last_received <= self.as_of)
                    .max_by_key(|o| (o.last_received, o.obs.digest.clone()));
                if let Some(o) = record {
                    let entry = self.lineage.entry(key.to_string()).or_default();
                    entry.evidence_ids.insert(o.public_evidence_id());
                    entry
                        .credit_evidence
                        .entry(c.id.clone())
                        .or_insert_with(|| o.public_evidence_id());
                }
                credits.push(c);
            }
            newest = newest.max(state.last_fetched);
        }
        (self.keep(credits), newest)
    }
}

/// The row's display list: each output's credits taken in turn up to the
/// allowance `max`; the rest join `overflow`, which is left sorted, without
/// duplicates or any id the row shows.
pub(super) fn row_credits(
    axes: [&Vec<String>; 3],
    max: usize,
    overflow: &mut Vec<String>,
) -> Vec<String> {
    let mut shown: Vec<String> = Vec::new();
    for rank in 0..max {
        for id in axes.iter().filter_map(|list| list.get(rank)) {
            if shown.contains(id) {
                continue;
            }
            if shown.len() < max {
                shown.push(id.clone());
            } else {
                overflow.push(id.clone());
            }
        }
    }
    shown.sort();
    overflow.sort();
    overflow.dedup();
    overflow.retain(|id| !shown.contains(id));
    shown
}

/// When an outlook event's evidence stops supporting it: a KEV addition at
/// the end of its window's last day, a record or advisory after its own
/// window, a bulletin after its lifetime. `None` when undated.
pub(super) fn outlook_expiry(p: Predicate, o: &StoredObservation) -> Option<i64> {
    match (&o.obs.payload, p) {
        (Payload::Kev(k), _) => {
            parse_date(&k.date_added).map(|d| (d + rules::OUTLOOK_KEV_WINDOW_DAYS + 1) * DAY)
        }
        (Payload::Advisory(_), Predicate::Research) => {
            Deriver::dated_time(o).map(|t| t + rules::advisory_lifetime(&o.obs.source_id))
        }
        (_, Predicate::Research) => {
            Deriver::dated_time(o).map(|t| t + rules::OUTLOOK_RECORD_WINDOW)
        }
        _ => Deriver::dated_time(o).map(|t| t + rules::BULLETIN_LIFETIME),
    }
}
