//! Vulnerability cards and patch items: the CVE join (02 "Metrics and
//! conditions"), withheld fields where credited sources disagree, the EPSS
//! 7-day change, and the recommendation record behind each patch item
//! (03 "Preparedness contract").

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use station_contracts::extension::Facts;
use station_contracts::observation::{Payload, RansomwareUse, Severity};
use station_contracts::publication::{
    Obligation, PatchItem, Recommendation, Scope, VulnerabilityCard,
};

use crate::claims::contest;
use crate::derive::{Deriver, KevState, kev_ledger_item, ts};
use crate::resolver::{Candidate, Domain, vulnerability_cves};
use crate::rules;
use crate::store::{LedgerItem, StoredObservation};
use crate::timeutil::{DAY, day_of, format_day, parse_date};
use crate::util::sanitize;

mod aired;
mod fixes;

use aired::{card_ledger_item, patch_ledger_item};
pub(crate) use fixes::fix_statement;
use fixes::shipper;

struct VulnerabilityEvidence<'a> {
    records: BTreeMap<String, Vec<&'a StoredObservation>>,
    epss: BTreeMap<String, &'a StoredObservation>,
    fixes: BTreeMap<String, Vec<&'a StoredObservation>>,
}

/// Patch ordering: (no deadline, deadline, newest first, advisory, product).
type PatchKey = (bool, String, Reverse<i64>, String, String);

/// A dated recommendation that bears on action urgency: (scopes, obligation,
/// evidence).
pub(crate) type RecommendationInput<'a> = (Vec<Scope>, Obligation, &'a StoredObservation);

#[expect(
    clippy::cast_possible_truncation,
    reason = "The ranking key quantizes the EPSS probability to integer billionths"
)]
fn epss_sort_key(probability: f64) -> i64 {
    (probability * 1e9) as i64
}

/// The observation schema's bound on a KEV `requiredAction`.
const KEV_ACTION_MAX: usize = 1000;

fn text(s: &str) -> Option<String> {
    Some(sanitize(s, rules::MAX_TEXT_CHARS)).filter(|t| !t.is_empty())
}

/// The CVSS version a severity entry states (`"CVSS 3.1"` -> `"3.1"`).
pub(crate) fn cvss_version(s: &Severity) -> Option<&str> {
    s.system.strip_prefix("CVSS ")
}

impl<'a> Deriver<'a> {
    fn index_vulnerability_evidence(&self) -> VulnerabilityEvidence<'a> {
        let mut records: BTreeMap<String, Vec<&'a StoredObservation>> = BTreeMap::new();
        let mut epss: BTreeMap<String, &'a StoredObservation> = BTreeMap::new();
        let mut fixes: BTreeMap<String, Vec<&'a StoredObservation>> = BTreeMap::new();
        for &o in &self.live {
            match &o.obs.payload {
                Payload::Vulnerability(v) => {
                    for c in vulnerability_cves(v) {
                        records.entry(c).or_default().push(o);
                    }
                }
                Payload::Epss(e) => {
                    // Latest score date wins; never averaged or mixed.
                    let key = |x: &'a StoredObservation| match &x.obs.payload {
                        Payload::Epss(p) => {
                            (p.score_date.clone(), x.last_received, x.obs.digest.clone())
                        }
                        _ => (String::new(), 0, String::new()),
                    };
                    let slot = epss.entry(e.cve.to_uppercase()).or_insert(o);
                    if key(o) > key(slot) {
                        *slot = o;
                    }
                }
                _ => {}
            }
            if let Some(fix) = fix_statement(o)
                && fix.states_fix()
            {
                for c in fix.cves {
                    fixes.entry(c).or_default().push(o);
                }
            }
        }
        for list in records.values_mut() {
            list.sort_by_key(|o| {
                (
                    self.cfg.authority_rank("severity", &o.obs.source_id),
                    o.evidence_id(),
                )
            });
        }
        VulnerabilityEvidence {
            records,
            epss,
            fixes,
        }
    }

    /// The score seven days before `current`'s from the same source and
    /// model version, in percentage points of change. Older score revisions
    /// are superseded, so this reads the whole snapshot, not `live`.
    fn epss_change(&mut self, current: &'a StoredObservation) -> Option<f64> {
        let Payload::Epss(now) = &current.obs.payload else {
            return None;
        };
        let target = format_day(parse_date(&now.score_date)? - 7);
        let prior = self.all.iter().find(|o| {
            o.obs.source_id == current.obs.source_id
                && o.first_received <= self.as_of
                && matches!(&o.obs.payload, Payload::Epss(e)
                    if e.cve.eq_ignore_ascii_case(&now.cve)
                        && e.score_date == target
                        && e.model_version == now.model_version)
        })?;
        let Payload::Epss(then) = &prior.obs.payload else {
            return None;
        };
        self.evidence.insert(prior.id);
        Some((now.probability - then.probability) * 100.0)
    }

    pub(crate) fn vulnerability_cards(
        &mut self,
        kev: &KevState<'a>,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> Vec<VulnerabilityCard> {
        let VulnerabilityEvidence {
            records,
            epss,
            fixes,
        } = self.index_vulnerability_evidence();

        // KEV entries first, most recently added first; then by EPSS.
        let cves: BTreeSet<&String> = kev.members.keys().chain(records.keys()).collect();
        let mut order: Vec<(u8, Reverse<i64>, Reverse<i64>, &String)> = cves
            .into_iter()
            .map(|cve| {
                let added = kev.members.get(cve).and_then(|o| match &o.obs.payload {
                    Payload::Kev(k) => parse_date(&k.date_added),
                    _ => None,
                });
                let prob = epss.get(cve).and_then(|o| match &o.obs.payload {
                    Payload::Epss(e) => Some(epss_sort_key(e.probability)),
                    _ => None,
                });
                (
                    u8::from(!kev.members.contains_key(cve)),
                    Reverse(added.unwrap_or(i64::MIN)),
                    Reverse(prob.unwrap_or(-1)),
                    cve,
                )
            })
            .collect();
        order.sort();

        let mut cards = Vec::new();
        for (_, _, _, cve) in order {
            if cards.len() == rules::MAX_VULNERABILITY_CARDS {
                break;
            }
            let mut candidates = Vec::new();
            let mut card = VulnerabilityCard {
                cve_id: cve.clone(),
                ..VulnerabilityCard::default()
            };
            if let Some(&o) = kev.members.get(cve)
                && let Payload::Kev(k) = &o.obs.payload
            {
                card.vendor = text(&k.vendor);
                card.product = text(&k.product);
                card.name = text(&k.name);
                card.kev_date_added = Some(k.date_added.clone());
                card.kev_due_date.clone_from(&k.due_date);
                card.known_ransomware_use =
                    (k.ransomware_use == RansomwareUse::Known).then_some(true);
                card.kev_forensic_triage = o.facts.iter().find_map(|f| match f {
                    Facts::KevTriage { forensic_triage } => Some(*forensic_triage),
                    _ => None,
                });
                candidates.push(Candidate {
                    priority: 0,
                    domain: Domain::KnownExploitation,
                    obs: o,
                });
            }
            let recs: &[_] = records.get(cve).map_or(&[], Vec::as_slice);
            self.card_records(&mut card, &mut candidates, recs);
            Self::card_ssvc(&mut card, &mut candidates, recs);
            if let Some(&o) = epss.get(cve)
                && let Payload::Epss(e) = &o.obs.payload
            {
                card.epss_probability = Some(e.probability);
                card.epss_date = Some(e.score_date.clone());
                card.epss_model_version = text(&e.model_version);
                card.epss_change_7d = self.epss_change(o);
                candidates.push(Candidate {
                    priority: 3,
                    domain: Domain::Probability,
                    obs: o,
                });
            }
            if let Some(list) = fixes.get(cve) {
                Self::card_fixes(&mut card, &mut candidates, list);
            }
            let key = format!("vulnerability:{cve}");
            let Some(credited) = self.credit_about(&key, Some(cve), &candidates, usize::MAX) else {
                continue;
            };
            card.credit_ids = credited.ids;
            card.overflow_credit_ids = credited.overflow;
            if let (Some(added), Some(source)) = (&card.kev_date_added, &kev.source_id) {
                ledger.insert(format!("kev:{cve}"), kev_ledger_item(cve, source, added));
            }
            ledger.insert(format!("card:{cve}"), card_ledger_item(&card, &candidates));
            self.card_guidance(&card, kev.members.get(cve).copied(), recs);
            cards.push(card);
        }
        cards
    }

    /// Vendor, product and CVSS from vulnerability records. Two sources
    /// scoring the same CVSS version differently is a disagreement: the
    /// score is withheld.
    fn card_records(
        &mut self,
        card: &mut VulnerabilityCard,
        candidates: &mut Vec<Candidate<'a>>,
        recs: &[&'a StoredObservation],
    ) {
        let mut scored: Vec<(&'a StoredObservation, &Severity, &str)> = Vec::new();
        for &o in recs {
            let Payload::Vulnerability(v) = &o.obs.payload else {
                continue;
            };
            if card.vendor.is_none()
                && let Some(a) = v.affected.first()
            {
                card.vendor = shipper(a).and_then(text);
                card.product = text(&a.product);
            }
            if let Some((c, version)) = v
                .severity
                .iter()
                .find_map(|c| cvss_version(c).map(|version| (c, version)))
                && scored
                    .iter()
                    .all(|(s, _, _)| s.obs.source_id != o.obs.source_id)
            {
                scored.push((o, c, version));
            }
        }
        // Origin families scoring the first-ranked CVSS version disagree.
        let conflict = scored.first().and_then(|(_, _, first)| {
            let same_version: Vec<_> = scored
                .iter()
                .filter(|(_, _, version)| version == first)
                .map(|(o, c, _)| (*o, c.score.to_string()))
                .collect();
            contest(self.cfg, &same_version)
        });
        match (scored.first(), conflict) {
            (Some((_, _, version)), Some(sides)) => {
                let version = sanitize(version, 16);
                let field = self.withheld_field(
                    &card.cve_id,
                    "cvss_score",
                    &sides,
                    &format!("give different CVSS {version} base scores"),
                );
                card.withheld.push(field);
            }
            (Some((o, c, version)), None) => {
                card.cvss_score = Some(c.score);
                card.cvss_version = text(version);
                card.cvss_issuer = text(&c.assessor);
                card.cvss_vector = c.vector.as_deref().and_then(text);
                candidates.push(Candidate {
                    priority: 2,
                    domain: Domain::Severity,
                    obs: o,
                });
            }
            (None, _) => {}
        }
        if card.cvss_score.is_none()
            && let Some(&o) = recs.first()
        {
            candidates.push(Candidate {
                priority: 2,
                domain: Domain::AffectedVersions,
                obs: o,
            });
        }
    }

    /// CISA's SSVC assessment from the highest-ranked live record that
    /// carries one (sidecar facts), credited as attributed evidence. The
    /// parser sends none for a rejected CVE record.
    fn card_ssvc(
        card: &mut VulnerabilityCard,
        candidates: &mut Vec<Candidate<'a>>,
        recs: &[&'a StoredObservation],
    ) {
        let found = recs.iter().find_map(|&o| {
            o.facts.iter().find_map(|f| match f {
                Facts::Ssvc(s) => Some((o, s)),
                _ => None,
            })
        });
        let Some((o, ssvc)) = found else {
            return;
        };
        card.ssvc = Some(ssvc.clone());
        if candidates.iter().all(|c| c.obs.id != o.id) {
            candidates.push(Candidate {
                priority: 2,
                domain: Domain::Attributed,
                obs: o,
            });
        }
    }

    /// Fix availability from fix statements: a stated fixed version
    /// establishes that a fix exists. Nothing in observation schema version
    /// 2 states that none exists, so there is no opposite to contest.
    fn card_fixes(
        card: &mut VulnerabilityCard,
        candidates: &mut Vec<Candidate<'a>>,
        list: &[&'a StoredObservation],
    ) {
        card.fix_available = (!list.is_empty()).then_some(true);
        for &o in list {
            candidates.push(Candidate {
                priority: 1,
                domain: Domain::AffectedVersions,
                obs: o,
            });
        }
    }

    /// The vendor's previous revision of the same advisory record, if held.
    fn superseded_revision(&self, o: &StoredObservation) -> Option<String> {
        self.all
            .iter()
            .filter(|x| {
                x.superseded
                    && x.obs.source_id == o.obs.source_id
                    && x.obs.record_id == o.obs.record_id
                    && x.obs.revision != o.obs.revision
                    && x.last_received <= o.first_received
            })
            .max_by_key(|x| (x.last_received, x.obs.digest.clone()))
            .map(|x| sanitize(&x.obs.revision, rules::MAX_TEXT_CHARS))
            .filter(|r| !r.is_empty())
    }

    fn vendor_recommendation(
        &self,
        o: &StoredObservation,
        reference: &str,
        published_unix: Option<i64>,
    ) -> Option<Recommendation> {
        Some(Recommendation {
            issuer: self
                .cfg
                .source(&o.obs.source_id)?
                .attribution
                .display_name
                .clone(),
            reference: reference.to_string(),
            published_unix,
            affected_population: None,
            action: None,
            summary: None,
            deadline: None,
            obligation: Obligation::Recommendation,
            supersedes: self.superseded_revision(o),
            valid_until_unix: self.valid_until(o),
        })
    }

    fn kev_recommendation(&self, kev: &'a StoredObservation) -> Option<Recommendation> {
        let Payload::Kev(k) = &kev.obs.payload else {
            return None;
        };
        let issuer = self
            .cfg
            .source(&kev.obs.source_id)?
            .attribution
            .display_name
            .clone();
        Some(Recommendation {
            summary: Some(rules::kev_action_summary(k.due_date.as_deref(), &issuer)),
            issuer,
            reference: k.cve.to_uppercase(),
            // The catalog entry's own day-precision date.
            published_unix: parse_date(&k.date_added).map(|d| d * DAY),
            affected_population: Some(rules::KEV_DEADLINE_POPULATION.into()),
            // Whole: the observation already bounds it (1,000 characters),
            // and a cut sentence is not the issuer's action.
            action: Some(sanitize(&k.required_action, KEV_ACTION_MAX)).filter(|t| !t.is_empty()),
            deadline: k.due_date.clone(),
            obligation: Obligation::Requirement,
            supersedes: None,
            valid_until_unix: self.valid_until(kev),
        })
    }

    /// KEV entries whose due date has not passed and no vendor item covers.
    fn kev_only_patches(
        &mut self,
        kev: &KevState<'a>,
        covered: &BTreeSet<String>,
        items: &mut Vec<(PatchKey, PatchItem, Vec<String>)>,
        guidance: &mut Vec<RecommendationInput<'a>>,
    ) {
        let today = day_of(self.as_of);
        for (cve, &o) in &kev.members {
            let Payload::Kev(k) = &o.obs.payload else {
                continue;
            };
            let Some(due) = &k.due_date else { continue };
            if covered.contains(cve) || parse_date(due).is_none_or(|d| d < today) {
                continue;
            }
            let candidates = [Candidate {
                priority: 0,
                domain: Domain::KnownExploitation,
                obs: o,
            }];
            let key = format!(
                "patch:{cve}:{}",
                sanitize(&k.product, rules::MAX_TEXT_CHARS)
            );
            let Some(credited) = self.credit(&key, &candidates, usize::MAX) else {
                continue;
            };
            let credit_ids = credited.ids;
            guidance.push((vec![Scope::Enterprise], Obligation::Requirement, o));
            let item = PatchItem {
                vendor: sanitize(&k.vendor, rules::MAX_TEXT_CHARS),
                product: sanitize(&k.product, rules::MAX_TEXT_CHARS),
                advisory_id: cve.clone(),
                cve_ids: vec![cve.clone()],
                fixed_version: None,
                deadline: Some(due.clone()),
                published_unix: None,
                credit_ids,
                recommendation: self.kev_recommendation(o),
            };
            let key = (
                false,
                due.clone(),
                Reverse(i64::MIN),
                cve.clone(),
                item.product.clone(),
            );
            items.push((key, item, vec![cve.clone()]));
        }
    }

    pub(crate) fn patches(
        &mut self,
        kev: &KevState<'a>,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> (Vec<PatchItem>, Vec<RecommendationInput<'a>>) {
        let mut items: Vec<(PatchKey, PatchItem, Vec<String>)> = Vec::new();
        let mut guidance: Vec<RecommendationInput<'a>> = Vec::new();
        let mut covered: BTreeSet<String> = BTreeSet::new();
        let today = day_of(self.as_of);
        let live = self.live.clone();
        for o in live {
            let Some(fix) = fix_statement(o) else {
                continue;
            };
            let time = Self::item_time(o);
            if time > self.as_of + rules::CLOCK_SKEW || self.as_of - time > rules::PATCH_WINDOW {
                continue;
            }
            // The deadline is the authority's own date, credited to it.
            let mut deadline: Option<(String, &'a StoredObservation)> = None;
            for c in &fix.cves {
                if let Some(&k) = kev.members.get(c)
                    && let Payload::Kev(entry) = &k.obs.payload
                    && let Some(due) = &entry.due_date
                    && deadline.as_ref().is_none_or(|(d, _)| due < d)
                {
                    deadline = Some((due.clone(), k));
                }
            }
            let advisory_id = sanitize(fix.advisory_id, rules::MAX_TEXT_CHARS);
            let published_unix = ts(o.obs.published_at.as_deref());
            let mut scoped: BTreeSet<String> = BTreeSet::new();
            // One item per affected product with a stated fixed version.
            for (index, a) in fix.affected.iter().enumerate() {
                let (Some(fixed), Some(vendor)) = (a.fixed_version.as_deref(), shipper(a)) else {
                    continue;
                };
                let mut candidates = vec![Candidate {
                    priority: 0,
                    domain: Domain::AffectedVersions,
                    obs: o,
                }];
                let mut kev_keys = Vec::new();
                if let Some((_, k)) = deadline {
                    candidates.push(Candidate {
                        priority: 1,
                        domain: Domain::KnownExploitation,
                        obs: k,
                    });
                    if let Payload::Kev(entry) = &k.obs.payload {
                        kev_keys.push(entry.cve.to_uppercase());
                    }
                }
                let product = sanitize(&a.product, rules::MAX_TEXT_CHARS);
                let fixed_version =
                    Some(sanitize(fixed, rules::MAX_TEXT_CHARS)).filter(|f| !f.is_empty());
                let key = format!("patch:{advisory_id}:{product}:{index}");
                let Some(credited) = self.credit(&key, &candidates, usize::MAX) else {
                    continue;
                };
                covered.extend(fix.cves.iter().cloned());
                // A dated vendor statement is a recommendation for the
                // product's users; a catalog deadline is the binding record
                // when present.
                if published_unix.is_some() && scoped.insert(vendor.to_lowercase()) {
                    guidance.push((rules::vendor_scopes(vendor), Obligation::Recommendation, o));
                }
                let recommendation = match &deadline {
                    Some((due, k)) => {
                        if parse_date(due).is_some_and(|d| d >= today) {
                            guidance.push((vec![Scope::Enterprise], Obligation::Requirement, k));
                        }
                        self.kev_recommendation(k)
                    }
                    None => self.vendor_recommendation(o, &advisory_id, published_unix),
                };
                let item = PatchItem {
                    vendor: sanitize(vendor, rules::MAX_TEXT_CHARS),
                    product,
                    advisory_id: advisory_id.clone(),
                    cve_ids: fix.cves.clone(),
                    fixed_version,
                    deadline: deadline.as_ref().map(|(d, _)| d.clone()),
                    published_unix,
                    credit_ids: credited.ids,
                    recommendation,
                };
                let sort = (
                    item.deadline.is_none(),
                    item.deadline.clone().unwrap_or_default(),
                    Reverse(time),
                    item.advisory_id.clone(),
                    item.product.clone(),
                );
                ledger.insert(
                    format!("patch:{}:{}:{index}", o.obs.source_id, o.obs.record_id),
                    patch_ledger_item(o, index, &item),
                );
                items.push((sort, item, kev_keys));
            }
        }
        self.kev_only_patches(kev, &covered, &mut items, &mut guidance);
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items.truncate(rules::MAX_PATCHES);
        let mut out = Vec::new();
        for (_, item, kev_keys) in items {
            for cve in kev_keys {
                if let (Some(&o), Some(source)) = (kev.members.get(&cve), &kev.source_id)
                    && let Payload::Kev(k) = &o.obs.payload
                {
                    ledger
                        .entry(format!("kev:{cve}"))
                        .or_insert_with(|| kev_ledger_item(&cve, source, &k.date_added));
                }
            }
            out.push(item);
        }
        (out, guidance)
    }
}
