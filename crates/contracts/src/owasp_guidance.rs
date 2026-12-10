//! The reviewed OWASP guidance snapshot (`production/owasp-guidance.json`).
//!
//! `tools/owasp-guidance.py` builds the file at build time from pinned OWASP
//! and MITRE sources and the hand-written actions in
//! `tools/owasp-guidance/reviewed.json`; nothing fetches guidance at run time
//! (docs/08 "OWASP guidance"). It maps the weakness (CWE) a vulnerability
//! record names, and the product category its evidence falls in, to OWASP
//! documents, each with one plain-language action sentence the station wrote
//! and the audience it is for.
//!
//! [`OwaspGuidance::from_json`] refuses a snapshot that cites a non-OWASP or
//! non-https document, names an unpinned project, or leaves a CWE of its
//! pinned evidence (the KEV catalog, the CVE sample, the CWE Top 25) neither
//! mapped nor listed as a gap.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;

use crate::extension::is_cwe_id;

use crate::publication::Scope;

pub const OWASP_GUIDANCE_PATH: &str = "production/owasp-guidance.json";

/// The snapshot as shipped; a configured copy is read with `from_json`.
pub const SHIPPED_OWASP_GUIDANCE: &str = include_str!("../../../production/owasp-guidance.json");

/// Longest action sentence, so one fits a vulnerability card line pair.
pub const MAX_ACTION_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidanceError(String);

impl fmt::Display for GuidanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{OWASP_GUIDANCE_PATH}: {}", self.0)
    }
}

impl std::error::Error for GuidanceError {}

/// An OWASP project the snapshot cites, pinned to one commit.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidanceProject {
    /// "Cheat Sheet Series", "Top 10", ... (without "OWASP").
    pub name: String,
    /// The release cited on air: a release number or a snapshot date.
    pub version: String,
    /// SPDX identifier.
    pub licence: String,
    /// The attribution the project asks for, kept for the public credits page.
    pub attribution: String,
    /// `owner/name` on GitHub.
    pub repository: String,
    pub tag: Option<String>,
    pub commit: String,
}

/// One OWASP document and the action the station takes from it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidanceEntry {
    /// Key in [`OwaspGuidance::projects`].
    pub project: String,
    pub title: String,
    /// `https` on owasp.org (or a subdomain) or github.com/OWASP; no query,
    /// fragment or credentials, so it can be a credit's `public_url`.
    pub url: String,
    /// One sentence, written by the station, not copied from the document.
    pub action: String,
    pub audience: Scope,
    /// SHA-256 of the document's source file at the project's commit.
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CweGuidance {
    /// The CWE entry name at the pinned CWE content version.
    pub name: String,
    pub guidance: Vec<GuidanceEntry>,
}

/// A CWE the evidence names for which no OWASP document fits.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidanceGap {
    pub name: String,
    pub reason: String,
}

/// A product or topic category and the guidance that applies to all of it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidanceCategory {
    pub id: String,
    pub label: String,
    /// Observation kinds that are in the category whatever they name.
    pub evidence_kinds: Vec<String>,
    /// Package ecosystems (GitHub advisory `vendor` records) in the category.
    pub ecosystems: Vec<String>,
    /// Phrases matched on whole words, case-insensitive, in the evidence's
    /// vendor, product and name or title.
    pub terms: Vec<String>,
    /// Phrases that cancel a term match.
    pub exclusions: Vec<String>,
    /// CVSS attack-vector values (`N`, `A`, `L`, `P`) the category's
    /// guidance needs; empty for none. A card whose vector states none of
    /// them, or that has no vector, is outside the category.
    pub attack_vector: Vec<String>,
    /// CVSS user-interaction values (`N`; 3.1 `R`; 4.0 `P`, `A`), as above.
    pub user_interaction: Vec<String>,
    pub guidance: Vec<GuidanceEntry>,
}

impl GuidanceCategory {
    /// Whether a card with CVSS `vector` meets the category's attack-vector
    /// and user-interaction conditions.
    #[must_use]
    pub fn applies_to_vector(&self, vector: Option<&str>) -> bool {
        let metric = |name: &str| {
            vector?
                .split('/')
                .find_map(|m| m.strip_prefix(name)?.strip_prefix(':'))
        };
        let meets = |allowed: &[String], name: &str| {
            allowed.is_empty() || metric(name).is_some_and(|v| allowed.iter().any(|a| a == v))
        };
        meets(&self.attack_vector, "AV") && meets(&self.user_interaction, "UI")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KevPin {
    pub repository: String,
    pub commit: String,
    pub sha256: String,
    pub catalog_version: String,
    pub records: u32,
    pub cwes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CveSamplePin {
    pub repository: String,
    pub commit: String,
    /// SHA-256 over the sorted `"<CVE id> <record sha256>"` lines.
    pub sha256: String,
    pub records: u32,
    pub cwes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CwePin {
    pub content_version: String,
    pub top25_year: u16,
    pub top25: Vec<String>,
}

/// The evidence the CWE coverage was generated from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuidanceEvidence {
    pub kev: KevPin,
    pub cve_sample: CveSamplePin,
    pub cwe: CwePin,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwaspGuidance {
    pub version: String,
    pub library_id: String,
    pub note: String,
    pub generated_by: String,
    /// `{project}` and `{version}` are replaced from the cited project.
    pub credit_format: String,
    pub projects: BTreeMap<String, GuidanceProject>,
    pub evidence: GuidanceEvidence,
    pub cwe: BTreeMap<String, CweGuidance>,
    pub gaps: BTreeMap<String, GuidanceGap>,
    pub categories: Vec<GuidanceCategory>,
}

/// What a category is matched against: one observation's kind, its
/// vendor/product/name text, and its package ecosystem if it has one.
#[derive(Debug, Clone, Copy)]
pub struct GuidanceQuery<'a> {
    pub kind: &'a str,
    pub text: &'a str,
    pub ecosystem: Option<&'a str>,
}

fn invalid(msg: String) -> GuidanceError {
    GuidanceError(msg)
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `https://` on owasp.org, a subdomain of it, or github.com/OWASP/, with no
/// credentials, port, query or fragment.
pub fn is_owasp_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.contains(['?', '#', '@', ' ']) {
        return false;
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host == "github.com" {
        return path.starts_with("OWASP/");
    }
    host == "owasp.org"
        || host
            .strip_suffix(".owasp.org")
            .is_some_and(|sub| !sub.is_empty() && !sub.contains(':'))
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn contains_phrase(haystack: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && haystack.windows(phrase.len()).any(|w| w == phrase)
}

impl GuidanceEntry {
    fn validate(
        &self,
        projects: &BTreeMap<String, GuidanceProject>,
        at: &str,
    ) -> Result<(), GuidanceError> {
        if !projects.contains_key(&self.project) {
            return Err(invalid(format!("{at}: unknown project {:?}", self.project)));
        }
        if self.title.trim().is_empty() {
            return Err(invalid(format!("{at}: empty title")));
        }
        if !is_owasp_url(&self.url) {
            return Err(invalid(format!(
                "{at}: {:?} is not an https owasp.org or github.com/OWASP URL",
                self.url
            )));
        }
        let a = &self.action;
        let one_sentence = a.ends_with('.') && !a[..a.len() - 1].contains(". ");
        if !one_sentence
            || a.chars().count() > MAX_ACTION_CHARS
            || !a.starts_with(char::is_uppercase)
        {
            return Err(invalid(format!(
                "{at}: action must be one capitalised sentence of at most {MAX_ACTION_CHARS} characters"
            )));
        }
        if !is_hex(&self.source_sha256, 64) {
            return Err(invalid(format!("{at}: source_sha256 is not a SHA-256")));
        }
        Ok(())
    }
}

impl OwaspGuidance {
    pub fn from_json(text: &str) -> Result<Self, GuidanceError> {
        let g: Self = serde_json::from_str(text).map_err(|e| invalid(e.to_string()))?;
        g.validate()?;
        Ok(g)
    }

    fn validate(&self) -> Result<(), GuidanceError> {
        if self.version.is_empty() || self.library_id.is_empty() {
            return Err(invalid("version and library_id are required".into()));
        }
        if !self.credit_format.contains("{project}") || !self.credit_format.contains("{version}") {
            return Err(invalid(
                "credit_format must name {project} and {version}".into(),
            ));
        }
        for (id, p) in &self.projects {
            let floating = ["", "latest", "main", "master", "head"];
            if floating.contains(&p.version.to_lowercase().as_str()) || !is_hex(&p.commit, 40) {
                return Err(invalid(format!(
                    "project {id}: version and a 40-hex commit must pin one release"
                )));
            }
            if p.licence.is_empty() || p.attribution.is_empty() || !p.repository.contains('/') {
                return Err(invalid(format!(
                    "project {id}: licence, attribution and repository are required"
                )));
            }
        }
        let ev = &self.evidence;
        if !is_hex(&ev.kev.commit, 40)
            || !is_hex(&ev.cve_sample.commit, 40)
            || !is_hex(&ev.kev.sha256, 64)
            || !is_hex(&ev.cve_sample.sha256, 64)
            || ev.cwe.content_version.is_empty()
        {
            return Err(invalid(
                "evidence pins need commits, SHA-256 digests and a CWE version".into(),
            ));
        }
        for (cwe, c) in &self.cwe {
            if !is_cwe_id(cwe) || c.guidance.is_empty() {
                return Err(invalid(format!("{cwe}: not a CWE id, or no guidance")));
            }
            if self.gaps.contains_key(cwe) {
                return Err(invalid(format!("{cwe}: both mapped and listed as a gap")));
            }
            for (i, e) in c.guidance.iter().enumerate() {
                e.validate(&self.projects, &format!("{cwe}[{i}]"))?;
            }
        }
        for (cwe, gap) in &self.gaps {
            if !is_cwe_id(cwe) || gap.reason.trim().is_empty() {
                return Err(invalid(format!("gap {cwe}: not a CWE id, or no reason")));
            }
        }
        let evidence_cwes = ev
            .kev
            .cwes
            .iter()
            .chain(&ev.cve_sample.cwes)
            .chain(&ev.cwe.top25);
        let unresolved: BTreeSet<&String> = evidence_cwes
            .filter(|c| !self.cwe.contains_key(*c) && !self.gaps.contains_key(*c))
            .collect();
        if !unresolved.is_empty() {
            return Err(invalid(format!(
                "evidence CWEs neither mapped nor listed as gaps: {unresolved:?}"
            )));
        }
        let mut ids = BTreeSet::new();
        for c in &self.categories {
            if !ids.insert(c.id.as_str()) {
                return Err(invalid(format!("category {}: duplicate id", c.id)));
            }
            if c.evidence_kinds.is_empty() && c.ecosystems.is_empty() && c.terms.is_empty() {
                return Err(invalid(format!("category {}: matches nothing", c.id)));
            }
            let phrases = c.terms.iter().chain(&c.exclusions);
            if c.guidance.is_empty() || phrases.clone().any(|t| tokens(t).is_empty()) {
                return Err(invalid(format!(
                    "category {}: no guidance, or an empty phrase",
                    c.id
                )));
            }
            let known = |list: &[String], values: &[&str]| {
                list.iter().all(|v| values.contains(&v.as_str()))
            };
            if !known(&c.attack_vector, &["N", "A", "L", "P"])
                || !known(&c.user_interaction, &["N", "R", "P", "A"])
            {
                return Err(invalid(format!(
                    "category {}: an attack_vector or user_interaction value is not a CVSS value",
                    c.id
                )));
            }
            for (i, e) in c.guidance.iter().enumerate() {
                e.validate(&self.projects, &format!("category {}[{i}]", c.id))?;
            }
        }
        Ok(())
    }

    /// The guidance for one CWE id (`CWE-79`); `None` for a gap or an id the
    /// snapshot does not know.
    #[must_use]
    pub fn for_cwe(&self, cwe: &str) -> Option<&CweGuidance> {
        self.cwe.get(cwe)
    }

    /// The categories an observation falls in, in file order.
    pub fn categories<'s>(
        &'s self,
        query: &GuidanceQuery<'_>,
    ) -> impl Iterator<Item = &'s GuidanceCategory> {
        let text = tokens(query.text);
        let ecosystem = query.ecosystem.map(str::to_lowercase);
        let kind = query.kind.to_string();
        self.categories.iter().filter(move |c| {
            let by_kind = c.evidence_kinds.contains(&kind);
            let by_ecosystem = ecosystem
                .as_ref()
                .is_some_and(|e| c.ecosystems.iter().any(|x| x.eq_ignore_ascii_case(e)));
            let hit = |list: &[String]| list.iter().any(|t| contains_phrase(&text, &tokens(t)));
            let by_term = hit(&c.terms) && !hit(&c.exclusions);
            by_kind || by_ecosystem || by_term
        })
    }

    /// "Guidance: OWASP Top 10 2025" for an entry of this snapshot.
    #[must_use]
    pub fn credit_line(&self, entry: &GuidanceEntry) -> Option<String> {
        let p = self.projects.get(&entry.project)?;
        Some(
            self.credit_format
                .replace("{project}", &p.name)
                .replace("{version}", &p.version),
        )
    }
}
