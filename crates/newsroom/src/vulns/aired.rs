//! What an aired card or patch item rests on: contested fields with their
//! attributed alternatives, guidance validity, and the ledger rows later
//! corrections compare against.

use serde_json::json;
use station_contracts::publication::{
    AttributedValue, PatchItem, VulnerabilityCard, WithheldField,
};

use super::fixes::fix_statement;
use crate::derive::Deriver;
use crate::resolver::{Candidate, Domain, credit_for_observation};
use crate::rules;
use crate::store::{LedgerItem, StoredObservation};

impl<'a> Deriver<'a> {
    /// A contested field: each origin family's value, credited, so the
    /// ledger can show attributed alternatives (02 "Resolver contract", 2).
    pub(super) fn withheld_field(
        &mut self,
        cve: &str,
        field: &str,
        sides: &[(&'a StoredObservation, String)],
        disagreement: &str,
    ) -> WithheldField {
        let mut alternatives = Vec::new();
        let mut names = Vec::new();
        for (o, value) in sides {
            self.evidence.insert(o.id);
            names.push(format!("{} ({value})", o.obs.source_id));
            if let Some(credit) = credit_for_observation(self.cfg, o) {
                let lineage = self
                    .lineage
                    .entry(format!("vulnerability:{cve}"))
                    .or_default();
                lineage.evidence_ids.insert(o.public_evidence_id());
                lineage
                    .credit_evidence
                    .insert(credit.id.clone(), o.public_evidence_id());
                alternatives.push(AttributedValue {
                    credit_id: credit.id.clone(),
                    value: value.clone(),
                });
                self.keep(vec![credit]);
            }
        }
        WithheldField {
            field: field.into(),
            reason: format!("{} {disagreement}", names.join(" and ")),
            alternatives,
        }
    }

    /// When the observation ages out of the validity rule for its kind.
    pub(super) fn valid_until(&self, o: &StoredObservation) -> Option<i64> {
        let source = self.cfg.source(&o.obs.source_id)?;
        Some(o.last_received + rules::evidence_max_age(source, &o.obs.payload))
    }
}

/// What an aired card rests on, for later correction: the CVSS, EPSS and
/// fix facts with the source each came from.
pub(super) fn card_ledger_item(
    card: &VulnerabilityCard,
    candidates: &[Candidate<'_>],
) -> LedgerItem {
    let source_of = |domain: Domain| {
        candidates
            .iter()
            .find(|c| c.domain == domain)
            .map(|c| (c.obs.obs.source_id.clone(), c.obs.obs.record_id.clone()))
    };
    let cvss = source_of(Domain::Severity)
        .zip(card.cvss_score)
        .map(|((s, r), score)| {
            json!({"source": s, "record": r, "version": card.cvss_version,
               "score": score, "vector": card.cvss_vector})
        });
    let epss = source_of(Domain::Probability).zip(card.epss_probability).map(|((s, r), p)| {
        json!({"source": s, "record": r, "date": card.epss_date, "probability": p})
    });
    let first_source = candidates.first().map(|c| c.obs.obs.source_id.clone());
    LedgerItem {
        key: format!("card:{}", card.cve_id),
        kind: "card".into(),
        source_id: first_source.unwrap_or_default(),
        label: card.cve_id.clone(),
        facts: json!({"cvss": cvss, "epss": epss, "fix_available": card.fix_available}).to_string(),
        active: true,
        last_revision: None,
        last_publication_id: None,
    }
}

/// What an aired patch item stated: the fixed version one record gave for
/// one affected product (`index` into its affected list).
pub(super) fn patch_ledger_item(
    o: &StoredObservation,
    index: usize,
    item: &PatchItem,
) -> LedgerItem {
    let product = fix_statement(o)
        .and_then(|f| f.affected.get(index))
        .map(|a| a.product.clone());
    LedgerItem {
        key: format!("patch:{}:{}:{index}", o.obs.source_id, o.obs.record_id),
        kind: "patch".into(),
        source_id: o.obs.source_id.clone(),
        label: format!("{} {} ({})", item.vendor, item.product, item.advisory_id),
        facts: json!({"record": o.obs.record_id, "product": product,
                      "fixed_version": item.fixed_version})
        .to_string(),
        active: true,
        last_revision: None,
        last_publication_id: None,
    }
}
