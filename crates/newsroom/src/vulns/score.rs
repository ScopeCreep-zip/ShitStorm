//! A card's CVSS score, or the typed reason it has none.

use station_contracts::observation::{Payload, Severity};
use station_contracts::publication::{ScoreUnknown, VulnerabilityCard};

use super::{shipper, text};
use crate::claims::contest;
use crate::derive::Deriver;
use crate::resolver::{Candidate, Domain};
use crate::rules;
use crate::store::StoredObservation;
use crate::util::sanitize;

/// The CVSS version a severity entry states (`"CVSS 3.1"` -> `"3.1"`).
pub(crate) fn cvss_version(s: &Severity) -> Option<&str> {
    s.system.strip_prefix("CVSS ")
}

impl<'a> Deriver<'a> {
    /// Vendor, product and CVSS from vulnerability records. Two sources
    /// scoring the same CVSS version differently is a disagreement: the
    /// score is withheld.
    pub(super) fn card_records(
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
                card.cvss_unknown = Some(ScoreUnknown::Withheld);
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
            (None, _) => {
                // Without a CVE Program record the score is not known to be
                // absent: the record is asked for (`lookups`). NVD's record
                // holds only NVD's own scores, so it is not that record.
                let held = recs.iter().any(|o| {
                    self.cfg.source(&o.obs.source_id).is_some_and(|s| {
                        s.role != "severity enrichment"
                            && rules::class_for_role(&s.role) == rules::SourceClass::CveRecords
                    })
                });
                card.cvss_unknown = Some(if held {
                    ScoreUnknown::NotScored
                } else {
                    ScoreUnknown::NotRetrieved
                });
            }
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
}
