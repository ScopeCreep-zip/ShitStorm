//! The news desk (02 "news is discovery"; product-page schema `brief`).
//!
//! Relevance-admitted reports that are current evidence (evidence-rules
//! `news`, 24 hours from the report time; an undated report never) become
//! discovery items, clustered by candidate links around the newest
//! unclustered report. A cluster airs as a station-written brief:
//!
//! - `structured`: it names a CVE the station holds structured evidence for.
//!   The headline is that evidence (a KEV entry, or the vulnerability card),
//!   with an attributed claim that the publishers are reporting on it.
//! - `attributed_report`: no structured evidence, but a reviewed template
//!   (`production/news-briefs.json`) matches its topic, it names an entity
//!   from the station's KEV and CVE vocabulary, and it asserts nothing
//!   high-impact. The headline is the template, attributed to every outlet
//!   whose own report passes the same checks.
//!
//! Briefs about the same CVE, or about the same entity under the same
//! template topic, merge into one item credited to all their outlets.
//! Everything else stays discovery-only, recorded with its reason. Ranking:
//! basis (KEV-backed, then card-backed, then template), newest report,
//! least recently aired, stable id; the first pass takes one brief per
//! leading publisher.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use station_contracts::observation::{News, Payload};
use station_contracts::publication::{
    BriefBasis, NewsBrief, NewsItem, Scope, VulnerabilityCard, vendor_product,
};

use crate::claims::{ClaimDraft, ClaimKind};
use crate::derive::{Deriver, KevState, Story};
use crate::relevance::words;
use crate::resolver::{Candidate, Domain};
use crate::rules;
use crate::store::{LedgerItem, Prior, StoredObservation};
use crate::util::{normalize_cves, sha256_hex};

mod attributed;
pub(crate) mod discover;
pub mod hedges;
pub mod templates;

use attributed::{named_product, outlet_list};
use discover::{Item, candidate_links};
use templates::BriefTemplate;

/// A known name as lowercase words, as published, and its vendor.
type Vocabulary = [(Vec<String>, String, String)];

/// A brief before its claims exist: the claim keys its ids are filled from.
pub(crate) struct BriefKeys {
    pub headline: String,
    pub body: Vec<String>,
}

struct Report<'a> {
    obs: &'a StoredObservation,
    news: &'a News,
    item: Item,
}

/// What a cluster's headline rests on.
enum Plan<'a> {
    Kev {
        cve: String,
        obs: &'a StoredObservation,
    },
    Card(String),
    Template {
        template: BriefTemplate,
        entity: String,
        vendor: String,
    },
}

impl Plan<'_> {
    /// Proposals with the same key are one story.
    fn key(&self) -> String {
        match self {
            Plan::Kev { cve, .. } | Plan::Card(cve) => format!("cve\u{1f}{cve}"),
            Plan::Template {
                template, entity, ..
            } => format!("{}\u{1f}{}", template.topic, entity.to_lowercase()),
        }
    }
}

struct Proposal<'a> {
    brief: NewsBrief,
    plan: Plan<'a>,
    rank: (u8, Reverse<i64>, u64),
    key: String,
    publisher: String,
    /// Indices into the reports, lead first.
    reports: Vec<usize>,
}

/// The scope a vendor's products chiefly concern.
fn vendor_scope(vendor: &str) -> Scope {
    rules::vendor_scopes(vendor)
        .into_iter()
        .find(|s| *s != Scope::Enterprise)
        .unwrap_or(Scope::Enterprise)
}

impl<'a> Deriver<'a> {
    /// Current, admitted reports, newest first; the rest are recorded as
    /// discovery-only.
    fn reports(&mut self) -> Vec<Report<'a>> {
        let mut out = Vec::new();
        for &o in &self.live {
            let Payload::News(n) = &o.obs.payload else {
                continue;
            };
            let Some(q) = self
                .cfg
                .evidence
                .qualifies(&o.obs, o.first_received, self.as_of)
            else {
                let dated = o.obs.published_at.is_some() || o.obs.observed_at.is_some();
                let why = if dated {
                    "discovery_only:not_current"
                } else {
                    "discovery_only:undated"
                };
                self.rejected.insert((o.evidence_id(), why.into()));
                continue;
            };
            out.push(Report {
                obs: o,
                news: n,
                item: Item::new(
                    &n.title,
                    n.excerpt.as_deref().unwrap_or_default(),
                    q.dated_at,
                ),
            });
        }
        out.sort_by(|a, b| {
            (Reverse(a.item.at), a.obs.evidence_id())
                .cmp(&(Reverse(b.item.at), b.obs.evidence_id()))
        });
        out
    }

    /// Vendor and product names the station knows from KEV and CVE records,
    /// longest first, each with its vendor.
    fn vocabulary(&self, kev: &KevState<'a>) -> Vec<(Vec<String>, String, String)> {
        let mut names: BTreeMap<String, (String, String)> = BTreeMap::new();
        let mut add = |name: &str, vendor: &str| {
            if self.cfg.briefs.entity_allowed(name) {
                names
                    .entry(name.trim().to_lowercase())
                    .or_insert_with(|| (name.trim().to_string(), vendor.to_string()));
            }
        };
        for o in kev.members.values() {
            if let Payload::Kev(k) = &o.obs.payload {
                add(&k.vendor, &k.vendor);
                add(&k.product, &k.vendor);
            }
        }
        for o in &self.live {
            if let Payload::Vulnerability(v) = &o.obs.payload {
                for a in &v.affected {
                    let vendor = a.vendor.as_deref().unwrap_or(&a.product);
                    add(vendor, vendor);
                    add(&a.product, vendor);
                }
            }
        }
        let mut out: Vec<_> = names
            .into_values()
            .map(|(name, vendor)| (words(&name), name, vendor))
            .filter(|(w, _, _)| !w.is_empty())
            .collect();
        out.sort_by_key(|(w, name, _)| (Reverse(w.len()), name.clone()));
        out
    }

    /// Clusters of report indices: the newest unclustered report and every
    /// unclustered report directly linked to it.
    fn clusters(reports: &[Report<'a>]) -> Vec<Vec<usize>> {
        let items: Vec<Item> = reports.iter().map(|r| r.item.clone()).collect();
        let links = candidate_links(&items);
        let mut taken = vec![false; reports.len()];
        let mut out = Vec::new();
        for seed in 0..reports.len() {
            if taken[seed] {
                continue;
            }
            taken[seed] = true;
            let mut cluster = vec![seed];
            for &(i, j) in &links {
                let other = if i == seed {
                    j
                } else if j == seed {
                    i
                } else {
                    continue;
                };
                if !taken[other] {
                    taken[other] = true;
                    cluster.push(other);
                }
            }
            out.push(cluster);
        }
        out
    }

    pub(crate) fn news_desk(
        &mut self,
        kev: &KevState<'a>,
        cards: &[VulnerabilityCard],
        prior: &Prior,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> (Vec<NewsItem>, Vec<NewsBrief>, Vec<BriefKeys>) {
        let reports = self.reports();
        let vocabulary = self.vocabulary(kev);
        let aired: BTreeMap<&str, u64> = prior
            .ledger
            .iter()
            .filter_map(|l| Some((l.key.as_str(), l.last_revision?)))
            .collect();
        let mut candidates = Vec::new();
        for cluster in Self::clusters(&reports) {
            if let Some(c) = self.plan(cluster, &reports, kev, cards, &vocabulary, &aired) {
                candidates.push(c);
            }
        }
        candidates.sort_by(|a, b| (a.rank, &a.brief.brief_id).cmp(&(b.rank, &b.brief.brief_id)));
        let candidates = Self::merge(candidates);

        // One brief per leading publisher first, then fill.
        let mut chosen = vec![false; candidates.len()];
        let mut publishers = BTreeSet::new();
        let mut n = 0;
        for (i, c) in candidates.iter().enumerate() {
            if n < rules::MAX_NEWS && publishers.insert(c.publisher.clone()) {
                chosen[i] = true;
                n += 1;
            }
        }
        for flag in &mut chosen {
            if n < rules::MAX_NEWS && !*flag {
                *flag = true;
                n += 1;
            }
        }
        let (mut news, mut briefs, mut keys) = (Vec::new(), Vec::new(), Vec::new());
        for (c, keep) in candidates.into_iter().zip(chosen) {
            if !keep {
                continue;
            }
            let Some((brief_keys, drafts)) = self.build(&c, &reports, &vocabulary) else {
                continue;
            };
            for &i in &c.reports {
                self.evidence.insert(reports[i].obs.id);
            }
            let key = format!("news:{}", c.brief.brief_id);
            ledger.insert(
                key.clone(),
                LedgerItem {
                    key,
                    kind: "news".into(),
                    source_id: reports[c.reports[0]].obs.obs.source_id.clone(),
                    label: c.brief.brief_id.clone(),
                    facts: brief_keys.headline.clone(),
                    active: true,
                    last_revision: None,
                    last_publication_id: None,
                },
            );
            self.drafts.extend(drafts);
            news.push(NewsItem {
                story_id: c.brief.brief_id.clone(),
                // Filled with the headline claim's text once claims exist.
                title: String::new(),
                cve_ids: c.brief.cve_ids.clone(),
                published_unix: c.brief.published_unix,
                credit_ids: Vec::new(),
                overflow_credit_ids: Vec::new(),
                unconfirmed: (c.brief.basis == BriefBasis::AttributedReport)
                    .then(|| self.cfg.hedges.unconfirmed_clause.clone()),
                display: None,
                kicker: None,
                product: None,
            });
            briefs.push(c.brief);
            keys.push(brief_keys);
        }
        (news, briefs, keys)
    }

    /// One proposal per story key: the best ranked keeps its id and rank
    /// and takes the others' reports and CVE ids.
    fn merge(candidates: Vec<Proposal<'a>>) -> Vec<Proposal<'a>> {
        let mut out: Vec<Proposal<'a>> = Vec::new();
        for c in candidates {
            let Some(first) = out.iter_mut().find(|m| m.key == c.key) else {
                out.push(c);
                continue;
            };
            for i in c.reports {
                if !first.reports.contains(&i) {
                    first.reports.push(i);
                }
            }
            let cves = [first.brief.cve_ids.as_slice(), &c.brief.cve_ids].concat();
            first.brief.cve_ids = normalize_cves(&cves);
        }
        out
    }

    /// What a cluster can air as, decided before anything is credited;
    /// `None` leaves it discovery-only with its reason recorded.
    fn plan(
        &mut self,
        cluster: Vec<usize>,
        reports: &[Report<'a>],
        kev: &KevState<'a>,
        cards: &[VulnerabilityCard],
        vocabulary: &Vocabulary,
        aired: &BTreeMap<&str, u64>,
    ) -> Option<Proposal<'a>> {
        let lead = &reports[cluster[0]];
        let group = self
            .cfg
            .source(&lead.obs.obs.source_id)?
            .attribution
            .publisher_group
            .clone();
        let id = sha256_hex(format!("{group}\u{1f}{}", lead.news.native_id).as_bytes());
        let brief_id = format!("story-{}", &id[..16]);
        let cves_of = |members: &[usize]| {
            let cves: Vec<String> = members
                .iter()
                .flat_map(|&i| reports[i].item.ids.iter().chain(&reports[i].news.cves))
                .cloned()
                .collect();
            normalize_cves(&cves)
        };
        let mut cves = cves_of(&cluster);
        let kev_hit = cves.iter().find_map(|c| {
            kev.fresh
                .then(|| kev.members.get(c))
                .flatten()
                .map(|o| (c.clone(), *o))
        });
        let card = cves
            .iter()
            .find_map(|c| cards.iter().find(|k| &k.cve_id == c));
        let (plan, rank, scope, cluster) = if let Some((cve, obs)) = kev_hit {
            let Payload::Kev(k) = &obs.obs.payload else {
                return None;
            };
            (Plan::Kev { cve, obs }, 0, vendor_scope(&k.vendor), cluster)
        } else if let Some(c) = card {
            let scope = c.vendor.as_deref().map_or(Scope::Enterprise, vendor_scope);
            (Plan::Card(c.cve_id.clone()), 1, scope, cluster)
        } else {
            let (plan, kept) = self.template_plan(&cluster, reports, vocabulary)?;
            cves = cves_of(&kept);
            let Plan::Template { vendor, .. } = &plan else {
                return None;
            };
            let scope = vendor_scope(vendor);
            (plan, 2, scope, kept)
        };
        let last_aired = aired
            .get(format!("news:{brief_id}").as_str())
            .copied()
            .unwrap_or(0);
        Some(Proposal {
            rank: (rank, Reverse(lead.item.at), last_aired),
            key: plan.key(),
            publisher: group,
            reports: cluster,
            plan,
            brief: NewsBrief {
                brief_id,
                headline_claim_id: String::new(),
                body_claim_ids: Vec::new(),
                scope,
                basis: if rank == 2 {
                    BriefBasis::AttributedReport
                } else {
                    BriefBasis::Structured
                },
                cve_ids: cves,
                published_unix: Some(lead.item.at),
            },
        })
    }

    /// Credit a chosen proposal and draft its claims.
    fn build(
        &mut self,
        p: &Proposal<'a>,
        reports: &[Report<'a>],
        vocabulary: &Vocabulary,
    ) -> Option<(BriefKeys, Vec<ClaimDraft>)> {
        let members: Vec<&Report<'a>> = p.reports.iter().map(|&i| &reports[i]).collect();
        let lead = members[0];
        let brief_id = &p.brief.brief_id;
        let headline_key = format!("brief:{brief_id}:headline");
        let reporting_key = format!("brief:{brief_id}:reporting");
        let story = Story {
            representative: lead.obs,
            all: members.iter().map(|r| r.obs).collect(),
            time: lead.item.at,
        };
        let name = |d: &Self, id: &String, spoken: bool| {
            d.book.get(id).map(|c| {
                if spoken {
                    c.spoken_name.clone()
                } else {
                    c.display_name.clone()
                }
            })
        };
        // The rule, version and signal that admitted the lead report.
        let rule = &self.cfg.relevance;
        let relevance = rule
            .admit(&lead.obs.obs.source_id, &lead.news.title, &lead.news.cves)
            .map(|s| rule.stamp(&s));
        let mut drafts = Vec::new();
        let mut body = Vec::new();
        let headline = match &p.plan {
            Plan::Kev { cve, obs } => {
                let Payload::Kev(k) = &obs.obs.payload else {
                    return None;
                };
                let candidate = Candidate {
                    priority: 0,
                    domain: Domain::KnownExploitation,
                    obs,
                };
                let credited = self.credit(&headline_key, &[candidate], 1)?;
                let issuer = credited.ids.first().and_then(|id| name(self, id, false))?;
                let what = vendor_product(Some(&k.vendor), Some(&k.product))?;
                let added = rules::month_day(&k.date_added, false)?;
                drafts.push(ClaimDraft {
                    kind: ClaimKind::External,
                    key: headline_key.clone(),
                    lineage_key: headline_key.clone(),
                    predicate: "brief_headline",
                    // The forecast voice of the ticker and the narration's
                    // `vulnerabilities.kev_product` line.
                    text: format!(
                        "An exploitation watch for {what}: {issuer} added {cve} to its known exploited list on {added}."
                    ),
                    value: serde_json::json!({"cve": cve, "kev_date_added": k.date_added}),
                    credit_ids: credited.ids,
                });
                if p.brief.cve_ids.iter().any(|c| c == cve) {
                    body.push(format!("vulnerability:{cve}"));
                }
                headline_key
            }
            Plan::Card(cve) => format!("vulnerability:{cve}"),
            Plan::Template {
                template,
                entity,
                vendor,
            } => {
                let credited = self.story_credit(&headline_key, &story)?;
                let credit_ids: Vec<String> =
                    credited.ids.into_iter().chain(credited.overflow).collect();
                let outlets: Vec<String> = credit_ids
                    .iter()
                    .filter_map(|id| name(self, id, true))
                    .collect();
                if outlets.is_empty() {
                    return None;
                }
                // The entity is the vendor: name its product when the
                // reports name exactly one.
                let texts: Vec<String> = members
                    .iter()
                    .map(|r| {
                        format!(
                            "{} {}",
                            r.news.title,
                            r.news.excerpt.as_deref().unwrap_or_default()
                        )
                    })
                    .collect();
                let subject = (entity.eq_ignore_ascii_case(vendor))
                    .then(|| named_product(vendor, &texts, vocabulary))
                    .flatten()
                    .unwrap_or_else(|| entity.clone());
                let detail = self.cfg.briefs.cve_detail(&p.brief.cve_ids);
                drafts.push(ClaimDraft {
                    kind: ClaimKind::External,
                    key: headline_key.clone(),
                    lineage_key: headline_key.clone(),
                    predicate: "brief_headline",
                    text: template.fill(
                        &outlet_list(&outlets, self.cfg.provenance.max_display_credits),
                        &subject,
                        &detail,
                    ),
                    // No structured record backs a template brief: the page
                    // says the hedge rule's clause once (`NewsItem::unconfirmed`).
                    value: serde_json::json!({"topic": template.topic, "entity": entity,
                                              "subject": subject, "cve_ids": p.brief.cve_ids,
                                              "outlets": outlets, "relevance": relevance,
                                              "brief_rule": self.cfg.briefs.rule_id,
                                              "hedge_rule": self.cfg.hedges.rule_id}),
                    credit_ids,
                });
                headline_key
            }
        };
        if p.brief.basis == BriefBasis::Structured {
            let reporting = self.story_credit(&reporting_key, &story)?;
            let names: Vec<String> = (reporting.ids.iter().chain(&reporting.overflow))
                .filter_map(|id| name(self, id, false))
                .collect();
            let verb = if names.len() > 1 { "are" } else { "is" };
            let names = [outlet_list(&names, self.cfg.provenance.max_display_credits)];
            drafts.push(ClaimDraft {
                kind: ClaimKind::External,
                key: reporting_key.clone(),
                lineage_key: reporting_key.clone(),
                predicate: "reported",
                text: format!("{} {verb} reporting on it.", names.join(" and ")),
                value: serde_json::json!({"cve_ids": p.brief.cve_ids, "relevance": relevance,
                                          "brief_rule": self.cfg.briefs.rule_id}),
                credit_ids: reporting
                    .ids
                    .iter()
                    .chain(&reporting.overflow)
                    .cloned()
                    .collect(),
            });
            body.push(reporting_key);
        }
        Some((BriefKeys { headline, body }, drafts))
    }

    fn discovery_only<T>(
        &mut self,
        members: &[usize],
        reports: &[Report<'a>],
        why: &str,
    ) -> Option<T> {
        for &i in members {
            self.rejected
                .insert((reports[i].obs.evidence_id(), why.to_string()));
        }
        None
    }
}
