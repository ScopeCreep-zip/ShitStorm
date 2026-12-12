//! The advisory view (04 "Product binding and admission"): current, dated
//! advisories ranked by urgency (a CVE in the known-exploited catalog), then
//! freshness, then stable id, with no issuer filling more than
//! `MAX_ADVISORIES_PER_SOURCE` routine places. Advisories in a reviewed
//! consumer category carry that category and its action; the newest per
//! (issuer, category) is always kept, since the consumer product airs
//! nothing else.
//!
//! A consumer advisory page (product-page schema `advisory`) is built from
//! station claims, not the issuer's title: "On the radar for <subject>: a
//! security advisory from <issuer>." as the title (the category's reviewed
//! subject, `production/consumer-actions.json`), the CVE ids it names as
//! the body, and the reviewed action. The title never states exploitation
//! or exact remediation.

use std::collections::{BTreeMap, BTreeSet};

use station_contracts::observation::Payload;
use station_contracts::publication::AdvisoryItem;

use crate::claims::{ClaimDraft, ClaimKind};
use crate::derive::{Deriver, KevState, Story};
use crate::rules;
use crate::store::LedgerItem;
use crate::util::{normalize_cves, sanitize};

/// A consumer advisory page before its claims exist.
pub(crate) struct ConsumerKeys {
    pub advisory_id: String,
    pub title: String,
    pub body: Vec<String>,
    pub action: String,
    /// The OWASP mobile consumer action, when the advisory is mobile.
    pub guidance: Option<String>,
}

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
            let urgent = normalize_cves(&a.cves)
                .iter()
                .any(|c| kev.members.contains_key(c));
            let consumer = self
                .cfg
                .consumer
                .categorize(&o.obs.source_id, &a.title)
                .map(|c| c.category);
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
            .flatten();
        Some(AdvisoryItem {
            advisory_id,
            title,
            cve_ids: normalize_cves(&a.cves),
            published_unix: Self::dated_time(o),
            credit_ids: credited.ids,
            overflow_credit_ids: credited.overflow,
            consumer,
            display: None,
        })
    }

    /// Claim drafts for each consumer-tagged advisory's page.
    pub(crate) fn consumer_pages(&mut self, advisories: &[AdvisoryItem]) -> Vec<ConsumerKeys> {
        let mut out = Vec::new();
        for a in advisories {
            let Some(advice) = &a.consumer else { continue };
            let Some(issuer) = a
                .credit_ids
                .first()
                .and_then(|id| self.book.get(id))
                .map(|c| c.display_name.clone())
            else {
                continue;
            };
            let Some(subject) = self
                .cfg
                .consumer
                .subject(&advice.category)
                .map(str::to_string)
            else {
                continue;
            };
            let lineage_key = format!("advisory:{}", a.advisory_id);
            let key = |part: &str| format!("consumer:{}:{part}", a.advisory_id);
            let value = serde_json::json!({"advisory_id": a.advisory_id, "category": advice.category,
                                           "library": self.cfg.consumer.library_id});
            let mut draft = |key: String, predicate: &'static str, text: String| {
                self.drafts.push(ClaimDraft {
                    kind: ClaimKind::External,
                    key: key.clone(),
                    lineage_key: lineage_key.clone(),
                    predicate,
                    text,
                    value: value.clone(),
                    credit_ids: a.credit_ids.clone(),
                });
                key
            };
            // A model the title names replaces the category, so the page
            // speaks to that model's owners only.
            let subject = self
                .cfg
                .consumer
                .model(&advice.category, &a.title)
                .map_or(subject, |model| format!("the {model}"));
            let title = draft(
                key("title"),
                "consumer_advisory",
                format!("On the radar for {subject}: a security advisory from {issuer}."),
            );
            let mut body = Vec::new();
            if !a.cve_ids.is_empty() {
                body.push(draft(
                    key("body"),
                    "consumer_advisory_scope",
                    format!("The advisory covers {}.", a.cve_ids.join(", ")),
                ));
            }
            // The action is the library's reviewed text, not the issuer's:
            // a local claim credited to the library, resting on no
            // observation (docs/08 "Consumer page").
            let action = key("action");
            let library = self.cfg.consumer.credit();
            self.drafts.push(ClaimDraft {
                kind: ClaimKind::Local,
                key: action.clone(),
                lineage_key: action.clone(),
                predicate: "consumer_action",
                text: advice.action.clone(),
                value,
                credit_ids: vec![library.id.clone()],
            });
            self.book.insert(library.id.clone(), library);
            let guidance = self.consumer_guidance(&a.advisory_id, &a.title);
            out.push(ConsumerKeys {
                advisory_id: a.advisory_id.clone(),
                title,
                body,
                action,
                guidance,
            });
        }
        out
    }
}
