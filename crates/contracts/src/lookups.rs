//! Records the newsroom asks the broker to fetch by name: the CVE Program
//! record of each CVE on air whose card has no CVE record yet, so its
//! CVSS score is not called unknown merely because the hourly delta
//! release never carried it; and every CVE on air, for the enrichment
//! sources (NIST NVD's own score, OSV's package record). The newsroom owns `spool/lookups/` and
//! replaces the file by rename after each publication; the broker only
//! reads it, and fetches only from the origin its registry entry names.

use serde::{Deserialize, Serialize};

/// Relative to the state directory.
pub const CVE_LOOKUPS_PATH: &str = "spool/lookups/cve-records.json";
pub const CVE_LOOKUPS_VERSION: u32 = 1;
/// Most ids asked for at once: the vulnerability views' card bound.
pub const CVE_LOOKUPS_MAX: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CveLookups {
    pub version: u32,
    pub cve_ids: Vec<String>,
    /// Every card's CVE, for the lookups of the enrichment sources.
    #[serde(default)]
    pub enrich_ids: Vec<String>,
}

impl CveLookups {
    /// The ids that are well-formed CVE ids, at most [`CVE_LOOKUPS_MAX`];
    /// anything else in the file is ignored, never requested.
    #[must_use]
    pub fn valid_ids(&self) -> Vec<&str> {
        valid(&self.cve_ids)
    }

    /// [`Self::valid_ids`] of `enrich_ids`.
    #[must_use]
    pub fn valid_enrich_ids(&self) -> Vec<&str> {
        valid(&self.enrich_ids)
    }
}

fn valid(ids: &[String]) -> Vec<&str> {
    ids.iter()
        .map(String::as_str)
        .filter(|id| is_cve_id(id))
        .take(CVE_LOOKUPS_MAX)
        .collect()
}

/// `CVE-YYYY-NNNN` with 4 to 19 sequence digits, as the KEV schema bounds it.
#[must_use]
pub fn is_cve_id(s: &str) -> bool {
    let b = s.as_bytes();
    (13..=28).contains(&b.len())
        && &b[..4] == b"CVE-"
        && b[4..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_well_formed_ids_are_requested() {
        let file = CveLookups {
            version: CVE_LOOKUPS_VERSION,
            cve_ids: vec![
                "CVE-2026-145693".into(),
                "CVE-2026-12".into(),
                "../../etc/passwd".into(),
                "CVE-2026-80325?x=1".into(),
            ],
            enrich_ids: vec!["CVE-2026-80325&x".into(), "CVE-2026-80325".into()],
        };
        assert_eq!(file.valid_ids(), ["CVE-2026-145693"]);
        assert_eq!(file.valid_enrich_ids(), ["CVE-2026-80325"]);
    }
}
