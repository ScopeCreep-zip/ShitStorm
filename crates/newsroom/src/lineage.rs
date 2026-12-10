//! Crediting a published item and recording its lineage: every eligible
//! evidence id, the newest evidence time, the earliest expiry and the
//! independent origin count. The claim store and the public ledger are built
//! from the lineage, so a claim names all of its evidence, not only the two
//! credits that fit on screen (02 "Resolver contract", step 3).

use std::collections::{BTreeMap, BTreeSet};

use crate::derive::Deriver;
use crate::resolver::{self, Candidate, evidence_time};
use crate::rules;

/// Display credits and the overflow credits for every further eligible
/// origin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Credited {
    pub ids: Vec<String>,
    pub overflow: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lineage {
    /// Public evidence ids (`<source>:<digest prefix>`) of every eligible
    /// observation behind the item.
    pub evidence_ids: BTreeSet<String>,
    pub evidence_unix: Option<i64>,
    /// Earliest instant at which some eligible evidence ages out.
    pub expires_unix: Option<i64>,
    /// Distinct origin families among the eligible evidence.
    pub origins: usize,
    /// The best-ranked evidence is from a listed authority for its domain.
    pub authoritative: bool,
    /// Credit id -> the public evidence id it credits (best-ranked first).
    pub credit_evidence: BTreeMap<String, String>,
}

/// Lineage per published item, keyed by the item's ledger claim id
/// (`news:<story id>`, `vulnerability:<CVE>`, ...).
pub type LineageBook = BTreeMap<String, Lineage>;

impl<'a> Deriver<'a> {
    pub(crate) fn credit(
        &mut self,
        key: &str,
        candidates: &[Candidate<'a>],
        max: usize,
    ) -> Option<Credited> {
        self.credit_about(key, None, candidates, max)
    }

    /// Resolve credits for an item about `subject`; `None` means the item is
    /// withheld. Rejections are kept for the publication ledger.
    pub(crate) fn credit_about(
        &mut self,
        key: &str,
        subject: Option<&str>,
        candidates: &[Candidate<'a>],
        max: usize,
    ) -> Option<Credited> {
        let res = resolver::resolve_for(self.cfg, candidates, subject, self.as_of, max);
        self.rejected.extend(
            res.rejected
                .iter()
                .map(|(id, r)| (id.clone(), r.code().to_string())),
        );
        if res.credits.is_empty() {
            return None;
        }
        let first = !self.lineage.contains_key(key);
        let entry = self.lineage.entry(key.to_string()).or_default();
        for c in candidates
            .iter()
            .filter(|c| res.eligible.contains(&c.obs.id))
        {
            entry.evidence_ids.insert(c.obs.public_evidence_id());
            if let Some(credit) = resolver::credit_for_observation(self.cfg, c.obs) {
                entry
                    .credit_evidence
                    .entry(credit.id)
                    .or_insert_with(|| c.obs.public_evidence_id());
            }
            entry.evidence_unix = entry.evidence_unix.max(evidence_time(c.obs));
            if let Some(source) = self.cfg.source(&c.obs.obs.source_id) {
                let expiry =
                    c.obs.last_received + rules::evidence_max_age(source, &c.obs.obs.payload);
                entry.expires_unix = Some(entry.expires_unix.map_or(expiry, |e| e.min(expiry)));
            }
        }
        entry.origins = entry.origins.max(res.origins);
        if first {
            entry.authoritative = res.authoritative;
        }
        self.evidence.extend(res.eligible);
        let overflow = self.keep(res.overflow);
        Some(Credited {
            ids: self.keep(res.credits),
            overflow,
        })
    }

    pub(crate) fn keep(
        &mut self,
        credits: Vec<station_contracts::publication::Credit>,
    ) -> Vec<String> {
        let mut ids = Vec::new();
        for c in credits {
            ids.push(c.id.clone());
            self.book.insert(c.id.clone(), c);
        }
        ids
    }
}
