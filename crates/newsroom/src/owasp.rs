//! The action line on a vulnerability card and the mobile action on a
//! consumer advisory page, taken from the reviewed OWASP guidance snapshot
//! (`production/owasp-guidance.json`; docs/08 "OWASP guidance").
//!
//! A line must fit the card (2026-12-10): an entry applies only when its
//! audience is one of the card's audiences, and a category's guidance only
//! when the card's CVSS vector meets the category's conditions. The first
//! CWE (KEV order, then the CVE records' order) with an applicable entry
//! gives it; every CWE entry is advice to whoever builds the software, so
//! only a card for a package developers build with (a package ecosystem)
//! takes one. Otherwise the first category the card falls in that applies
//! gives its first applicable entry: Virtual Patching only for a network
//! attack path with no user interaction. When nothing applies the card has
//! no action line: a gap, an unknown CWE or a card that fits no entry is
//! never filled with a generic one.

use station_contracts::extension::Facts;
use station_contracts::observation::Payload;
use station_contracts::owasp_guidance::{GuidanceEntry, GuidanceQuery, OwaspGuidance};
use station_contracts::publication::{Credit, Scope, VulnerabilityCard};

use crate::claims::{ClaimDraft, ClaimKind};
use crate::derive::Deriver;
use crate::rules;
use crate::store::StoredObservation;

/// The source id OWASP credits carry; not a registry source.
pub const OWASP_SOURCE_ID: &str = "owasp_guidance";
/// The claim predicate of a guidance action.
pub const PREDICATE: &str = "owasp_guidance";
/// The category whose consumer entry joins a consumer advisory page.
const MOBILE_CATEGORY: &str = "mobile";

/// The item key of a card's guidance claim.
pub(crate) fn card_key(cve: &str) -> String {
    format!("owasp:{cve}")
}

/// The CWE ids the card's evidence names, in catalog order, once each.
pub(crate) fn card_cwes(
    kev: Option<&StoredObservation>,
    records: &[&StoredObservation],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for o in kev.into_iter().chain(records.iter().copied()) {
        for f in &o.facts {
            if let Facts::Weaknesses { cwes } = f {
                for c in cwes {
                    if !out.contains(c) {
                        out.push(c.clone());
                    }
                }
            }
        }
    }
    out
}

/// The entry for a card, by the rule in the module documentation.
/// `audiences` are the card's; `vector` its CVSS vector, if known.
pub(crate) fn choose<'g>(
    guidance: &'g OwaspGuidance,
    cwes: &[String],
    audiences: &[Scope],
    vector: Option<&str>,
    query: &GuidanceQuery<'_>,
) -> Option<&'g GuidanceEntry> {
    let fits = |e: &&GuidanceEntry| audiences.contains(&e.audience);
    // Advice to whoever builds the software: only a package's card, whose
    // audience is developers alone, is spoken to that way.
    let builders = audiences == [Scope::Developer];
    let by_cwe = cwes
        .iter()
        .filter(|_| builders)
        .find_map(|c| guidance.for_cwe(c)?.guidance.iter().find(fits));
    by_cwe.or_else(|| {
        guidance
            .categories(query)
            .filter(|c| c.applies_to_vector(vector))
            .find_map(|c| c.guidance.iter().find(fits))
    })
}

/// The credit for an entry: `owasp:<project>:<first 12 hex of the
/// document's SHA-256>`.
pub(crate) fn credit(guidance: &OwaspGuidance, entry: &GuidanceEntry) -> Option<Credit> {
    let line = guidance.credit_line(entry)?;
    Some(Credit {
        id: format!("owasp:{}:{}", entry.project, entry.source_sha256.get(..12)?),
        source_id: OWASP_SOURCE_ID.into(),
        display_name: line,
        spoken_name: "OWASP".into(),
        // The snapshot pins versions and commits, not publication times.
        evidence_unix: None,
        advisory_id: Some(entry.title.clone()),
        public_url: Some(entry.url.clone()),
        retrospective: false,
    })
}

impl Deriver<'_> {
    /// Draft the guidance claim under `key` and book its credit; false when
    /// the entry's project is not in the snapshot.
    fn draft_guidance(
        &mut self,
        key: String,
        entry: &GuidanceEntry,
        value: serde_json::Value,
    ) -> bool {
        let guidance = &self.cfg.owasp;
        let (Some(credit), Some(line)) = (credit(guidance, entry), guidance.credit_line(entry))
        else {
            return false;
        };
        self.drafts.push(ClaimDraft {
            lineage_key: key.clone(),
            key,
            predicate: PREDICATE,
            text: format!("{} {line}.", entry.action),
            value,
            credit_ids: vec![credit.id.clone()],
            kind: ClaimKind::Local,
        });
        self.book.insert(credit.id.clone(), credit);
        true
    }

    /// Draft a card's guidance claim, if an entry applies.
    pub(crate) fn card_guidance(
        &mut self,
        card: &VulnerabilityCard,
        kev: Option<&StoredObservation>,
        records: &[&StoredObservation],
    ) {
        let cwes = card_cwes(kev, records);
        let text = [&card.vendor, &card.product, &card.name]
            .iter()
            .filter_map(|s| s.as_deref())
            .collect::<Vec<_>>()
            .join(" ");
        let ecosystem = records.iter().find_map(|o| match &o.obs.payload {
            Payload::Vulnerability(v) => v.affected.iter().find_map(|a| a.ecosystem.as_deref()),
            _ => None,
        });
        // A package in an ecosystem is built with by developers; any other
        // product is run by its vendor's audiences, who cannot change it.
        let audiences = if ecosystem.is_some() {
            vec![Scope::Developer]
        } else {
            card.vendor
                .as_deref()
                .map_or_else(|| vec![Scope::Enterprise], rules::vendor_scopes)
        };
        let query = GuidanceQuery {
            kind: if kev.is_some() {
                "kev"
            } else {
                "vulnerability"
            },
            text: &text,
            ecosystem,
        };
        let guidance = &self.cfg.owasp;
        let vector = card.cvss_vector.as_deref();
        let Some(entry) = choose(guidance, &cwes, &audiences, vector, &query).cloned() else {
            return;
        };
        let cwe = cwes
            .iter()
            .find(|c| {
                guidance
                    .for_cwe(c)
                    .is_some_and(|g| g.guidance.contains(&entry))
            })
            .cloned();
        let value = serde_json::json!({"cve": card.cve_id, "cwe": cwe, "project": entry.project,
                                       "document": entry.title, "library": guidance.library_id});
        self.draft_guidance(card_key(&card.cve_id), &entry, value);
    }

    /// Draft the mobile category's consumer action for an advisory page
    /// whose title falls in that category; returns the claim key.
    pub(crate) fn consumer_guidance(&mut self, advisory_id: &str, title: &str) -> Option<String> {
        let guidance = &self.cfg.owasp;
        let query = GuidanceQuery {
            kind: "advisory",
            text: title,
            ecosystem: None,
        };
        let entry = guidance
            .categories(&query)
            .find(|c| c.id == MOBILE_CATEGORY)?
            .guidance
            .iter()
            .find(|e| e.audience == Scope::Consumer)?
            .clone();
        let key = format!("consumer:{advisory_id}:owasp");
        let value = serde_json::json!({"advisory_id": advisory_id, "category": MOBILE_CATEGORY,
                                       "project": entry.project, "document": entry.title,
                                       "library": guidance.library_id});
        self.draft_guidance(key.clone(), &entry, value)
            .then_some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::owasp_guidance::SHIPPED_OWASP_GUIDANCE;

    fn guidance() -> OwaspGuidance {
        OwaspGuidance::from_json(SHIPPED_OWASP_GUIDANCE).unwrap()
    }

    fn query<'a>(kind: &'a str, text: &'a str) -> GuidanceQuery<'a> {
        GuidanceQuery {
            kind,
            text,
            ecosystem: None,
        }
    }

    fn cwes(list: &[&str]) -> Vec<String> {
        list.iter().map(|c| (*c).to_string()).collect()
    }

    const SERVER: Option<&str> = Some("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H");

    #[test]
    fn a_developer_card_takes_the_first_cwe_line_for_its_audience() {
        let g = guidance();
        // CWE-254 is a gap: skipped, never filled; CWE-79 has guidance.
        let e = choose(
            &g,
            &cwes(&["CWE-254", "CWE-79"]),
            &[Scope::Developer],
            None,
            &query("vulnerability", "npm example"),
        )
        .unwrap();
        assert_eq!(e.title, "Cross Site Scripting Prevention Cheat Sheet");
    }

    /// The live board of 2026-12-10: developer injection advice on vendor
    /// products only their vendors can change, and a virtual patch for a
    /// local kernel race and a client app that needs a user action.
    #[test]
    fn guidance_fits_the_product_and_its_audience_or_is_left_out() {
        let g = guidance();
        let enterprise = [Scope::Enterprise];
        let kev = |text| query("kev", text);
        // .NET Framework, CWE-94, network, no user interaction: not the
        // developer line, but the virtual patch for a server.
        let e = choose(
            &g,
            &cwes(&["CWE-94"]),
            &enterprise,
            SERVER,
            &kev("Microsoft .NET Framework"),
        )
        .unwrap();
        assert_eq!(e.title, "Virtual Patching Cheat Sheet");
        // Linux kernel BPF race: local attack vector.
        let local = Some("CVSS:3.1/AV:L/AC:L/PR:L/UI:N/S:U/C:H/I:H/A:H");
        assert_eq!(
            choose(
                &g,
                &cwes(&["CWE-362"]),
                &enterprise,
                local,
                &kev("Linux Kernel")
            ),
            None
        );
        // WhatsApp: a user must act.
        let client = Some("CVSS:3.1/AV:N/AC:L/PR:L/UI:R/S:U/C:L/I:N/A:N");
        assert_eq!(
            choose(
                &g,
                &cwes(&["CWE-20"]),
                &enterprise,
                client,
                &kev("Meta Platforms WhatsApp")
            ),
            None
        );
        // CVSS 4.0 states user interaction the same way.
        let v4 = Some("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N");
        assert!(choose(&g, &[], &enterprise, v4, &kev("F5 BIG-IP APM")).is_some());
        // No vector: nothing clearly applies.
        assert_eq!(
            choose(&g, &[], &enterprise, None, &kev("Acronis Backup")),
            None
        );
        // Industrial control segmentation needs no vector.
        let e = choose(
            &g,
            &[],
            &[Scope::Enterprise, Scope::CriticalInfrastructure],
            None,
            &query("vulnerability", "Siemens SIMATIC S7"),
        )
        .unwrap();
        assert_eq!(e.title, "Network Segmentation Cheat Sheet");
    }

    #[test]
    fn a_gap_or_unknown_cwe_without_a_category_gives_nothing() {
        let g = guidance();
        let none = choose(
            &g,
            &cwes(&["CWE-254", "CWE-9999999"]),
            &[Scope::Developer],
            SERVER,
            &query("vulnerability", "Acme Widget"),
        );
        assert_eq!(none, None);
    }

    #[test]
    fn credits_name_the_project_document_and_url() {
        let g = guidance();
        let e = &g.for_cwe("CWE-79").unwrap().guidance[0];
        let c = credit(&g, e).unwrap();
        assert_eq!(
            c.id,
            format!("owasp:cheat-sheets:{}", &e.source_sha256[..12])
        );
        assert_eq!(
            (c.source_id.as_str(), c.spoken_name.as_str()),
            ("owasp_guidance", "OWASP")
        );
        assert!(
            c.display_name
                .starts_with("Guidance: OWASP Cheat Sheet Series"),
            "{}",
            c.display_name
        );
        assert_eq!(c.public_url.as_deref(), Some(e.url.as_str()));
        assert_eq!(c.advisory_id.as_deref(), Some(e.title.as_str()));
        assert_eq!(c.evidence_unix, None);
    }
}
