//! Corrections (02 "Corrections and as-aired evidence ledger"): compare what
//! earlier publications said, as recorded in the ledger of published items,
//! against what the evidence says now, and issue a correction where an aired
//! statement no longer holds. History is never rewritten: the correction
//! names the last publication that carried the statement, and the revision
//! in which it last aired or that it has not aired (`aired`).
//!
//! What can be corrected: a KEV entry gone from a complete fresh catalog; on
//! an aired vulnerability card, a rejected or withdrawn vulnerability
//! record, a revised CVSS score or vector from the same issuer, a revised
//! EPSS score for the same date, or fix statements that no longer state a
//! fix; a fix record whose fixed version changed or that was withdrawn; a
//! withdrawn advisory (by a local tombstone, see `legacy`); a provider's
//! revised impact rating on an aired incident.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde_json::Value;
use station_contracts::observation::{Payload, RecordState};
use station_contracts::publication::CorrectionItem;

use crate::derive::{Deriver, KevState};
use crate::resolver::{credit_for_source, evidence_time, vulnerability_cves};
use crate::rules;
use crate::status::Incident;
use crate::store::{LedgerItem, Prior, StoredCorrection, StoredObservation};
use crate::timeutil::format_rfc3339;
use crate::util::sha256_hex;
use crate::vulns::{cvss_version, fix_statement};

/// What changed: the statement withdrawn, its replacement, the evidence
/// time and the ledger row to keep unless the item is still on air (then
/// the row with its current facts wins).
type Change = (String, Option<String>, Option<i64>, LedgerItem);

fn retired(item: &LedgerItem) -> LedgerItem {
    LedgerItem {
        active: false,
        ..item.clone()
    }
}

impl<'a> Deriver<'a> {
    /// The current (not superseded) revision of a provider record.
    fn current(&self, source_id: &str, record_id: &str) -> Option<&'a StoredObservation> {
        self.all
            .iter()
            .find(|o| !o.superseded && o.obs.source_id == source_id && o.obs.record_id == record_id)
    }

    fn kev_change(&self, item: &LedgerItem, kev: &KevState<'a>, name: &str) -> Option<Change> {
        let cve = item.key.strip_prefix("kev:").unwrap_or(&item.key);
        // Only a fresh, complete snapshot of the same catalog can establish
        // that an entry is gone.
        if kev.source_id.as_deref() != Some(item.source_id.as_str())
            || !kev.fresh
            || !kev.complete
            || kev.members.contains_key(cve)
        {
            return None;
        }
        let retrieved = kev.snapshot_unix.unwrap_or(self.as_of);
        Some((
            format!(
                "{cve}: listed in the {name} Known Exploited Vulnerabilities catalog, added {}",
                item.facts
            ),
            Some(format!(
                "{cve}: not in the {name} catalog as retrieved {}",
                format_rfc3339(retrieved)
            )),
            Some(retrieved),
            retired(item),
        ))
    }

    /// The fix status the live fix statements establish now: a stated fix,
    /// or nothing known.
    fn fix_now(&self, cve: &str) -> Option<bool> {
        self.live
            .iter()
            .filter_map(|o| fix_statement(o))
            .any(|f| f.states_fix() && f.cves.iter().any(|c| c.eq_ignore_ascii_case(cve)))
            .then_some(true)
    }

    fn card_change(&mut self, item: &LedgerItem) -> Option<Change> {
        let cve = item.label.clone();
        let facts: Value = serde_json::from_str(&item.facts).ok()?;
        // A rejected CVE record withdraws the whole card.
        let rejected = self.all.iter().find(|o| {
            !o.superseded
                && matches!(&o.obs.payload, Payload::Vulnerability(v)
                    if v.state == RecordState::Rejected && vulnerability_cves(v).contains(&cve))
        });
        if let Some(o) = rejected {
            self.evidence.insert(o.id);
            return Some((
                format!("{cve}: reported as a published CVE record"),
                Some(format!("{cve}: the CVE record was rejected")),
                evidence_time(o),
                retired(item),
            ));
        }
        let mut changes = Vec::new();
        let mut evidence = None;
        if let Some(cvss) = facts.get("cvss").filter(|v| !v.is_null()) {
            let source = cvss["source"].as_str().unwrap_or_default();
            let record = cvss["record"].as_str().unwrap_or_default();
            if let Some(o) = self.current(source, record)
                && let Payload::Vulnerability(v) = &o.obs.payload
                && let Some((c, version)) = v.severity.iter().find_map(|c| {
                    cvss_version(c)
                        .filter(|version| Some(*version) == cvss["version"].as_str())
                        .map(|version| (c, version))
                })
                && let Some(aired) = cvss["score"].as_f64()
                // CVSS gives scores to one decimal, so any revision moves
                // the score by at least 0.1.
                && (c.score - aired).abs() >= 0.05
            {
                // The aired claim is the base score; a vector (its temporal
                // metrics included) never aired, so it is neither corrected
                // nor said (docs/08 "Corrections cover aired claims").
                self.evidence.insert(o.id);
                evidence = evidence.max(evidence_time(o));
                changes.push((
                    format!("CVSS {version} base score {aired}"),
                    format!("CVSS {version} base score {}", c.score),
                ));
            }
        }
        if let Some(epss) = facts.get("epss").filter(|v| !v.is_null()) {
            let source = epss["source"].as_str().unwrap_or_default();
            let record = epss["record"].as_str().unwrap_or_default();
            if let Some(o) = self.current(source, record)
                && let Payload::Epss(e) = &o.obs.payload
                && Some(e.score_date.as_str()) == epss["date"].as_str()
                && Some(e.probability) != epss["probability"].as_f64()
            {
                self.evidence.insert(o.id);
                evidence = evidence.max(evidence_time(o));
                changes.push((
                    format!("EPSS {} on {}", epss["probability"], e.score_date),
                    format!("EPSS {} on {}", e.probability, e.score_date),
                ));
            }
        }
        // Only a stated fix can be contradicted: nothing in schema version 2
        // states that none exists.
        if let (Some(was), Some(now)) = (facts["fix_available"].as_bool(), self.fix_now(&cve))
            && was != now
        {
            let words = |b: bool| {
                if b {
                    "fix available"
                } else {
                    "no fix available"
                }
            };
            changes.push((words(was).into(), words(now).into()));
        }
        if changes.is_empty() {
            return None;
        }
        let (was, now): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
        Some((
            format!("{cve}: {}", was.join("; ")),
            Some(format!("{cve}: {}", now.join("; "))),
            evidence,
            // If the card is still on air its current facts replace this row.
            retired(item),
        ))
    }

    fn patch_change(&mut self, item: &LedgerItem) -> Option<Change> {
        let facts: Value = serde_json::from_str(&item.facts).ok()?;
        let o = self.current(&item.source_id, facts["record"].as_str()?)?;
        let was = facts["fixed_version"].as_str();
        let replacement = if o.withdrawn() {
            "withdrawn by the issuer".to_string()
        } else {
            // The fixed versions the record now gives for the same product.
            let product = facts["product"].as_str()?;
            let fix = fix_statement(o)?;
            let now: Vec<&str> = fix
                .affected
                .iter()
                .filter(|a| a.product == product)
                .filter_map(|a| a.fixed_version.as_deref())
                .collect();
            if was.is_some_and(|w| now.contains(&w)) {
                return None;
            }
            match now.first() {
                Some(f) => format!("fixed version revised to {f}"),
                None => "fixed version no longer stated".to_string(),
            }
        };
        self.evidence.insert(o.id);
        let stated = was.map_or_else(
            || "no fixed version".to_string(),
            |f| format!("fixed in {f}"),
        );
        Some((
            format!("{}: {stated}", item.label),
            Some(format!("{}: {replacement}", item.label)),
            evidence_time(o),
            retired(item),
        ))
    }

    fn incident_change(
        &mut self,
        item: &LedgerItem,
        incidents: &BTreeMap<(String, String), Incident<'a>>,
    ) -> Option<Change> {
        // Silence is not a retraction.
        let incident = incidents
            .iter()
            .find_map(|((s, id), i)| (format!("incident:{s}:{id}") == item.key).then_some(i))?;
        let now = incident.status.observed_impact.as_deref().unwrap_or("none");
        if now == item.facts {
            return None;
        }
        self.evidence.insert(incident.obs.id);
        Some((
            format!("{}: provider rating {}", item.label, item.facts),
            Some(format!("{}: provider rating revised to {now}", item.label)),
            incident.updated,
            LedgerItem {
                active: now != "none",
                facts: now.into(),
                ..item.clone()
            },
        ))
    }

    fn advisory_change(&mut self, item: &LedgerItem) -> Option<Change> {
        let o = self.current(&item.source_id, &item.facts)?;
        if !o.withdrawn() {
            return None;
        }
        self.evidence.insert(o.id);
        Some((
            format!("{}: published advisory", item.label),
            Some(format!("{}: withdrawn by the issuer", item.label)),
            evidence_time(o),
            retired(item),
        ))
    }

    pub(crate) fn corrections(
        &mut self,
        prior: &Prior,
        kev: &KevState<'a>,
        incidents: &BTreeMap<(String, String), Incident<'a>>,
        ledger: &mut BTreeMap<String, LedgerItem>,
    ) -> (Vec<CorrectionItem>, Vec<StoredCorrection>) {
        let mut new = Vec::new();
        for item in prior.ledger.iter().filter(|i| i.active) {
            let Some(source) = self.cfg.source(&item.source_id) else {
                continue;
            };
            let name = source.attribution.display_name.clone();
            let change = match item.kind.as_str() {
                "kev" => self.kev_change(item, kev, &name),
                "card" => self.card_change(item),
                "patch" => self.patch_change(item),
                "advisory" => self.advisory_change(item),
                "incident" => self.incident_change(item, incidents),
                _ => None,
            };
            let Some((withdrawn, replacement, evidence_unix, update)) = change else {
                continue;
            };
            let Some(credit) = credit_for_source(self.cfg, &item.source_id, evidence_unix) else {
                continue;
            };
            let id = sha256_hex(
                format!(
                    "{}\u{1f}{}\u{1f}{}\u{1f}{}",
                    item.key, item.facts, withdrawn, self.as_of
                )
                .as_bytes(),
            );
            ledger.entry(item.key.clone()).or_insert(update);
            new.push(StoredCorrection {
                item: CorrectionItem {
                    correction_id: format!("corr-{}", &id[..16]),
                    withdrawn,
                    replacement,
                    issued_unix: self.as_of,
                    credit_ids: vec![credit.id.clone()],
                    prior_publication_id: item.last_publication_id.clone(),
                    prior_revision: item.last_revision,
                    aired: crate::aired::status(prior.aired.as_ref(), item),
                },
                credits: vec![credit],
            });
        }
        let mut shown: Vec<&StoredCorrection> = prior
            .corrections
            .iter()
            .filter(|c| {
                c.item.issued_unix <= self.as_of
                    && self.as_of - c.item.issued_unix < rules::CORRECTION_LIFETIME
                    && !c.credits.is_empty()
                    && c.credits
                        .iter()
                        .all(|k| self.cfg.source(&k.source_id).is_some())
            })
            .chain(new.iter())
            .collect();
        shown.sort_by(|a, b| {
            (Reverse(a.item.issued_unix), &a.item.correction_id)
                .cmp(&(Reverse(b.item.issued_unix), &b.item.correction_id))
        });
        shown.dedup_by(|a, b| a.item.correction_id == b.item.correction_id);
        shown.truncate(rules::MAX_CORRECTIONS);
        let mut items = Vec::new();
        for c in shown {
            let Some(item) = c.item.aired_form() else {
                continue;
            };
            self.keep(c.credits.clone());
            items.push(item);
        }
        (items, new)
    }
}
