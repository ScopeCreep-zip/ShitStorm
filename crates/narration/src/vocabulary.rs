//! The reviewed narration vocabulary (`production/narration/vocabulary.json`):
//! which registry sources may be named for each kind of claim, and the plain
//! names of package ecosystems.
//!
//! A vulnerability card or patch item lists every source behind it, but each
//! spoken sentence states one claim and must name only the sources that
//! support that claim (02 "Publication, rendering and narration"). The
//! newsroom fills each field from one adapter (the KEV catalog date from
//! `kev`, the exploitation probability from `epss`, and so on), so the
//! credit's `source_id` tells which claim it supports.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::format;

/// A kind of claim a card or patch item states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Claim {
    /// Known exploited vulnerabilities catalog membership, date added,
    /// remediation deadline and ransomware use.
    KnownExploitation,
    /// The EPSS exploitation probability.
    Probability,
    /// The CVSS base score.
    Severity,
    /// The vendor and product named by a vulnerability record.
    Affected,
    /// A vendor-stated fixed version.
    Fix,
    /// The reviewed action line on a vulnerability card (OWASP guidance, docs/08).
    Action,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VocabularyFile {
    version: u32,
    claim_sources: BTreeMap<Claim, Vec<String>>,
    definite_article: Vec<String>,
    ecosystems: BTreeMap<String, String>,
    /// Reviewer documentation inside the file.
    #[serde(rename = "note")]
    _note: String,
}

#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    pub version: u32,
    claim_sources: BTreeMap<Claim, Vec<String>>,
    definite_article: Vec<String>,
    /// Lower-case ecosystem identifier -> plain name ("pip" -> "Python package").
    ecosystems: BTreeMap<String, String>,
}

impl Vocabulary {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let file: VocabularyFile =
            serde_json::from_slice(bytes).map_err(|e| format!("vocabulary: {e}"))?;
        let mut ecosystems = BTreeMap::new();
        for (id, name) in file.ecosystems {
            let plain = format::clean_text(&name, 40)
                .filter(|n| {
                    n.chars()
                        .all(|c| c.is_alphanumeric() || c == ' ' || c == '.')
                })
                .ok_or_else(|| format!("vocabulary: ecosystem name {name:?} is not plain text"))?;
            if ecosystems.insert(id.to_lowercase(), plain).is_some() {
                return Err(format!("vocabulary: ecosystem {id:?} is listed twice"));
            }
        }
        for (claim, ids) in &file.claim_sources {
            if ids.is_empty() {
                return Err(format!("vocabulary: claim {claim:?} names no source"));
            }
        }
        Ok(Vocabulary {
            version: file.version,
            claim_sources: file.claim_sources,
            definite_article: file.definite_article,
            ecosystems,
        })
    }

    /// Whether a credit from registry source `source_id` supports `claim`.
    #[must_use]
    pub fn supports(&self, claim: Claim, source_id: &str) -> bool {
        self.claim_sources
            .get(&claim)
            .is_some_and(|ids| ids.iter().any(|id| id == source_id))
    }

    /// Whether the source's name takes "the" in running speech ("the CVE
    /// Program").
    #[must_use]
    pub fn takes_article(&self, source_id: &str) -> bool {
        self.definite_article.iter().any(|id| id == source_id)
    }

    /// Plain name of a package ecosystem identifier, if it is one.
    #[must_use]
    pub fn ecosystem(&self, identifier: &str) -> Option<&str> {
        self.ecosystems
            .get(&identifier.trim().to_lowercase())
            .map(String::as_str)
    }
}
