//! The advisory view (04 "Product binding and admission"): current, dated
//! advisories ranked by urgency (a CVE in the known-exploited catalog), then
//! freshness, then stable id, with no issuer filling more than
//! `MAX_ADVISORIES_PER_SOURCE` routine places. Advisories in a reviewed
//! consumer category carry that category and its action; the newest per
//! (issuer, category) is always kept, since the consumer product airs
//! nothing else.

use std::collections::{BTreeMap, BTreeSet};

use station_contracts::observation::Payload;
use station_contracts::publication::AdvisoryItem;

use crate::derive::{Deriver, KevState, Story};
use crate::rules;
use crate::store::LedgerItem;
use crate::util::{normalize_cves, sanitize};

struct Ranked<'a> {
    story: Story<'a>,
    urgent: bool,
    consumer: Option<String>,
}

impl<'a> Deriver<'a> {
    pub(crate) fn advisories(
        &mut self,
        kev: &KevState<'a>,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> Vec<AdvisoryItem> {
        let mut ranked: Vec<Ranked<'a>> = Vec::new();
        for story in self.stories(false, rules::advisory_lifetime) {
            let o = story.representative;
            let Payload::Advisory(a) = &o.obs.payload else {
                continue;
            };
            let urgent = normalize_cves(&a.cve_ids)
                .iter()
                .any(|c| kev.members.contains_key(c));
            let consumer = self
                .cfg
                .consumer
                .categorize(&o.obs.source_id, &a.title)
                .map(|c| c.category.clone());
            ranked.push(Ranked {
                story,
                urgent,
                consumer,
            });
        }
        // `stories` is newest first; a stable sort keeps that within urgency.
        ranked.sort_by_key(|r| !r.urgent);

        let mut keep = vec![false; ranked.len()];
        let mut tagged = vec![false; ranked.len()];
        let mut categories: BTreeSet<(&str, &str)> = BTreeSet::new();
        for (i, r) in ranked.iter().enumerate() {
            if let Some(c) = &r.consumer
                && categories.len() < rules::MAX_CONSUMER_ADVISORIES
                && categories.insert((r.story.representative.obs.source_id.as_str(), c))
            {
                keep[i] = true;
                tagged[i] = true;
            }
        }
        let mut per_source: BTreeMap<&str, usize> = BTreeMap::new();
        let mut kept = keep.iter().filter(|&&k| k).count();
        for (i, r) in ranked.iter().enumerate() {
            if kept == rules::MAX_ADVISORIES {
                break;
            }
            let n = per_source
                .entry(r.story.representative.obs.source_id.as_str())
                .or_default();
            if !keep[i] && *n < rules::MAX_ADVISORIES_PER_SOURCE {
                *n += 1;
                keep[i] = true;
                kept += 1;
            }
        }

        let mut out = Vec::new();
        for (i, r) in ranked.iter().enumerate() {
            if keep[i]
                && let Some(item) = self.advisory_item(&r.story, tagged[i], ledger)
            {
                out.push(item);
            }
        }
        out
    }

    fn advisory_item(
        &mut self,
        story: &Story<'a>,
        consumer: bool,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> Option<AdvisoryItem> {
        let o = story.representative;
        let Payload::Advisory(a) = &o.obs.payload else {
            return None;
        };
        let advisory_id = sanitize(&a.advisory_id, rules::MAX_TEXT_CHARS);
        let key = format!("advisory:{advisory_id}");
        let credited = self.story_credit(&key, story)?;
        let title = sanitize(&a.title, rules::MAX_TEXT_CHARS);
        let ledger_key = format!("advisory:{}:{}", o.obs.source_id, o.obs.record_id);
        ledger.insert(
            ledger_key.clone(),
            LedgerItem {
                key: ledger_key,
                kind: "advisory".into(),
                source_id: o.obs.source_id.clone(),
                label: format!("{advisory_id}: {title}"),
                facts: o.obs.record_id.clone(),
                active: true,
                last_revision: None,
                last_publication_id: None,
            },
        );
        let consumer = consumer
            .then(|| self.cfg.consumer.categorize(&o.obs.source_id, &a.title))
            .flatten()
            .cloned();
        Some(AdvisoryItem {
            advisory_id,
            title,
            cve_ids: normalize_cves(&a.cve_ids),
            published_unix: Self::dated_time(o),
            credit_ids: credited.ids,
            overflow_credit_ids: credited.overflow,
            consumer,
        })
    }
}
