//! Media attention: one item per fixed query, the sum of its provider bins
//! over `rules::MEDIA_WINDOW`, with the bins themselves as the design's
//! `points[]` so a page can compare the window's parts (docs/08 "GDELT").

use std::collections::BTreeMap;

use station_contracts::observation::Payload;
use station_contracts::publication::{MediaItem, MediaPoint};

use super::Deriver;
use crate::resolver::{Candidate, Domain};
use crate::rules;
use crate::store::StoredObservation;
use crate::timeutil::parse_rfc3339;
use crate::util::sanitize;

impl<'a> Deriver<'a> {
    pub(super) fn media(&mut self) -> Vec<MediaItem> {
        // (source, query) -> interval start -> bin; one bin per interval.
        let mut bins: BTreeMap<(String, String), BTreeMap<i64, &'a StoredObservation>> =
            BTreeMap::new();
        for &o in &self.live {
            let Payload::Media(m) = &o.obs.payload else {
                continue;
            };
            // A partial window from a stale source is not a comparable sum.
            if !self.fresh(&o.obs.source_id) {
                continue;
            }
            let (Some(start), Some(end)) = (parse_rfc3339(&m.start), parse_rfc3339(&m.end)) else {
                continue;
            };
            if end > self.as_of || end <= self.as_of - rules::MEDIA_WINDOW {
                continue;
            }
            let slot = bins
                .entry((o.obs.source_id.clone(), m.query_id.clone()))
                .or_default()
                .entry(start)
                .or_insert(o);
            if (o.last_received, &o.obs.digest) > (slot.last_received, &slot.obs.digest) {
                *slot = o;
            }
        }
        let mut out = Vec::new();
        for ((source, query), by_start) in bins {
            if out.len() == rules::MAX_MEDIA {
                break;
            }
            let (mut matched, mut total) = (0u64, 0u64);
            let mut points = Vec::with_capacity(by_start.len());
            let mut candidates = Vec::new();
            for (start, o) in &by_start {
                let Payload::Media(m) = &o.obs.payload else {
                    continue;
                };
                matched = matched.saturating_add(m.matched);
                total = total.saturating_add(m.total);
                points.push(MediaPoint {
                    start_unix: *start,
                    end_unix: parse_rfc3339(&m.end).unwrap_or(*start),
                    matched: m.matched,
                    total: m.total,
                });
                candidates.push(Candidate {
                    priority: 0,
                    domain: Domain::MediaAttention,
                    obs: o,
                });
            }
            let first = points.iter().map(|p| p.start_unix).min();
            let last = points.iter().map(|p| p.end_unix).max();
            // No denominator, no ratio: abstain.
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            if total == 0 {
                continue;
            }
            let Some(topic) = crate::media_topic::media_topic(&source) else {
                continue;
            };
            let query_id = sanitize(&query, rules::MAX_TEXT_CHARS);
            let Some(credited) = self.credit(&format!("media:{query_id}"), &candidates, 1) else {
                continue;
            };
            out.push(MediaItem {
                query_id,
                label: topic.to_string(),
                matched,
                total,
                window_start_unix: first,
                window_end_unix: last,
                credit_ids: credited.ids,
                points,
            });
        }
        out
    }
}
