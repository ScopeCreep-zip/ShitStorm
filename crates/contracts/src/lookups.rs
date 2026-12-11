//! Records the newsroom asks the broker to fetch by name: the CVE Program
//! record of each CVE on air whose card has no CVE record yet, so its
//! CVSS score is not called unknown merely because the hourly delta
//! release never carried it; and every CVE on air, for the enrichment
//! sources (NIST NVD's own score, OSV's package record), with the ids in
//! other databases that OSV lists as aliases of a card's CVE (its package
//! records: the CVE-keyed record names no package); and the countries
//! IODA relates each network outage on air to. The newsroom owns
//! `spool/lookups/` and replaces each file by rename after each
//! publication; the broker only reads them, and fetches only from the
//! origin the registry entry names.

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
    /// For OSV's lookup: the ids in other databases ("GHSA-…", "PYSEC-…")
    /// that OSV lists as aliases of a card's CVE record, at most
    /// [`ALIAS_LOOKUPS_PER_CVE`] a CVE.
    #[serde(default)]
    pub osv_alias_ids: Vec<String>,
}

/// Most alias records asked for per card's CVE.
pub const ALIAS_LOOKUPS_PER_CVE: usize = 2;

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

    /// The well-formed database ids of `osv_alias_ids`, at most
    /// [`ALIAS_LOOKUPS_PER_CVE`] for each of [`CVE_LOOKUPS_MAX`] cards.
    #[must_use]
    pub fn valid_osv_alias_ids(&self) -> Vec<&str> {
        self.osv_alias_ids
            .iter()
            .map(String::as_str)
            .filter(|id| is_database_id(id))
            .take(CVE_LOOKUPS_MAX * ALIAS_LOOKUPS_PER_CVE)
            .collect()
    }
}

/// An id in a vulnerability database other than the CVE List, as OSV
/// names records: an upper-case prefix, a hyphen, then letters, digits and
/// hyphens ("GHSA-rvqx-wpfh-mfx7", "PYSEC-2025-36"), at most 64 bytes.
/// Never a CVE id, and nothing that could add a path segment or a query.
#[must_use]
pub fn is_database_id(s: &str) -> bool {
    let Some((prefix, rest)) = s.split_once('-') else {
        return false;
    };
    s.len() <= 64
        && (2..=16).contains(&prefix.len())
        && prefix.bytes().all(|b| b.is_ascii_uppercase())
        && prefix != "CVE"
        && !rest.is_empty()
        && !rest.ends_with('-')
        && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn valid(ids: &[String]) -> Vec<&str> {
    ids.iter()
        .map(String::as_str)
        .filter(|id| is_cve_id(id))
        .take(CVE_LOOKUPS_MAX)
        .collect()
}

/// Relative to the state directory: the networks whose related countries
/// the newsroom asks for (docs/08 "Network outages placed by country").
pub const NETWORK_LOOKUPS_PATH: &str = "spool/lookups/networks.json";
pub const NETWORK_LOOKUPS_VERSION: u32 = 1;
/// Most networks asked for at once: the outage view's bound.
pub const NETWORK_LOOKUPS_MAX: usize = 64;

/// The autonomous system numbers, as digits ("327934"), of the network
/// outages on air whose related countries the newsroom holds no answer
/// for, or none younger than its refresh interval.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkLookups {
    pub version: u32,
    pub asns: Vec<String>,
}

impl NetworkLookups {
    /// The well-formed AS numbers, at most [`NETWORK_LOOKUPS_MAX`];
    /// anything else in the file is ignored, never requested.
    #[must_use]
    pub fn valid_ids(&self) -> Vec<&str> {
        self.asns
            .iter()
            .map(String::as_str)
            .filter(|id| is_asn(id))
            .take(NETWORK_LOOKUPS_MAX)
            .collect()
    }
}

/// An AS number as digits: 1 to 10 digits, no leading zero.
#[must_use]
pub fn is_asn(s: &str) -> bool {
    (1..=10).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) && !s.starts_with('0')
}

/// The spool line a lookup of a network's related countries yields:
/// the countries IODA relates AS `asn` to, as it answered at
/// `received_at`. An empty list is IODA's answer that it relates the
/// network to no country. The line starts with its version key, which
/// tells it from an observation or a sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkCountries {
    #[expect(
        clippy::struct_field_names,
        reason = "the wire key `network_countries_version` leads the line; ingest tells it apart by it"
    )]
    pub network_countries_version: u32,
    pub source_id: String,
    pub asn: String,
    pub countries: Vec<crate::publication::NetworkCountry>,
    pub received_at: String,
}

pub const NETWORK_COUNTRIES_VERSION: u32 = 1;
/// The JSON key that tells a network-countries line from the others.
pub const NETWORK_COUNTRIES_KEY: &str = "network_countries_version";
/// Most countries one answer may relate a network to: every alpha-2 code.
pub const NETWORK_COUNTRIES_MAX: usize = 249;

impl NetworkCountries {
    /// A well-formed line: an AS number, distinct alpha-2 codes, and
    /// bounded names free of control characters.
    #[must_use]
    pub fn valid(&self) -> bool {
        let codes_ok = self.countries.iter().enumerate().all(|(i, c)| {
            c.code.len() == 2
                && c.code.bytes().all(|b| b.is_ascii_uppercase())
                && self.countries[..i].iter().all(|o| o.code != c.code)
                && !c.name.trim().is_empty()
                && c.name.chars().count() <= 200
                && !c.name.chars().any(char::is_control)
        });
        self.network_countries_version == NETWORK_COUNTRIES_VERSION
            && is_asn(&self.asn)
            && self.countries.len() <= NETWORK_COUNTRIES_MAX
            && codes_ok
    }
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
            osv_alias_ids: vec![
                "GHSA-rvqx-wpfh-mfx7".into(),
                "PYSEC-2025-36".into(),
                "CVE-2025-3248".into(),
                "GHSA-rvqx/../x".into(),
                "pysec-2025-36".into(),
                "GHSA-".into(),
                "PYSEC-2025-36?x=1".into(),
            ],
        };
        assert_eq!(file.valid_ids(), ["CVE-2026-145693"]);
        assert_eq!(file.valid_enrich_ids(), ["CVE-2026-80325"]);
        assert_eq!(
            file.valid_osv_alias_ids(),
            ["GHSA-rvqx-wpfh-mfx7", "PYSEC-2025-36"]
        );
    }

    #[test]
    fn only_plain_as_numbers_are_requested() {
        let file = NetworkLookups {
            version: NETWORK_LOOKUPS_VERSION,
            asns: vec![
                "327934".into(),
                "AS4773".into(),
                "0".into(),
                "01".into(),
                "1/../x".into(),
                "12345678901".into(),
                "61317".into(),
            ],
        };
        assert_eq!(file.valid_ids(), ["327934", "61317"]);
    }
}
