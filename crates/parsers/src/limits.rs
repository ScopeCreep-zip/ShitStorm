//! Resource bounds. Byte budgets come from `config/runtime-profile.json`;
//! record caps are parser-owned ceilings well above today's real sizes.

use std::path::Path;

use serde::Deserialize;

const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Limits {
    /// Largest body (as spooled) a non-archive adapter will read.
    pub small_body_max_bytes: u64,
    /// Largest decompressed size for a small body (EPSS gzip).
    pub small_expanded_max_bytes: u64,
    /// Largest archive file accepted.
    pub bulk_body_max_bytes: u64,
    /// Largest total extraction from an archive.
    pub bulk_expanded_max_bytes: u64,
    pub kev_max_records: usize,
    pub epss_max_records: usize,
    pub feed_max_items: usize,
    pub xml_max_nodes: u32,
    pub xml_max_depth: usize,
    pub incidents_max: usize,
    pub advisories_max: usize,
    pub outages_max: usize,
    pub timeline_max_bins: usize,
    pub archive_max_entries: usize,
    /// Entry ceiling for the inner archive of the midnight baseline, which
    /// holds every CVE record (about 300,000 in 2026).
    pub baseline_max_entries: usize,
    pub archive_entry_max_bytes: u64,
    /// Largest declared-to-compressed size ratio of one archive entry. CVE
    /// JSON deflates about tenfold; a bomb is orders of magnitude beyond.
    pub archive_max_ratio: u64,
    /// Largest expanded CSV of one GDELT GKG batch. Busy batches expanded
    /// to 22 MB on 10 December 2026.
    pub gkg_entry_max_bytes: u64,
    /// Most rows (documents) in one GKG batch; 1,645 on 10 December 2026.
    pub gkg_max_records: usize,
    /// Resolved incidents older than this many days are not re-emitted.
    pub recent_days: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            small_body_max_bytes: 32 * MIB,
            small_expanded_max_bytes: 32 * MIB,
            bulk_body_max_bytes: 1024 * MIB,
            bulk_expanded_max_bytes: 4096 * MIB,
            kev_max_records: 20_000,
            epss_max_records: 2_000_000,
            feed_max_items: 5_000,
            xml_max_nodes: 1_000_000,
            xml_max_depth: 32,
            incidents_max: 1_000,
            advisories_max: 200,
            outages_max: 1_000,
            timeline_max_bins: 10_000,
            archive_max_entries: 200_000,
            baseline_max_entries: 600_000,
            archive_entry_max_bytes: 8 * MIB,
            archive_max_ratio: 200,
            gkg_entry_max_bytes: 128 * MIB,
            gkg_max_records: 100_000,
            recent_days: 7,
        }
    }
}

#[derive(Deserialize)]
struct Profile {
    acquisition: Acquisition,
}

#[derive(Deserialize)]
struct Acquisition {
    #[serde(rename = "small_expanded_max_mib")]
    small_expanded: u64,
    #[serde(rename = "bulk_compressed_max_mib")]
    bulk_compressed: u64,
    #[serde(rename = "bulk_expanded_max_mib")]
    bulk_expanded: u64,
}

impl Limits {
    /// Byte budgets from `<config>/config/runtime-profile.json`.
    pub fn from_profile(config_dir: &Path) -> Result<Self, String> {
        let path = config_dir.join("config/runtime-profile.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let profile: Profile =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let a = profile.acquisition;
        if a.small_expanded == 0 || a.bulk_compressed == 0 || a.bulk_expanded == 0 {
            return Err(format!(
                "{}: acquisition budgets must be positive",
                path.display()
            ));
        }
        Ok(Limits {
            // The broker stores small bodies already content-decoded, so the
            // expanded budget bounds what can legitimately be in the spool.
            small_body_max_bytes: a.small_expanded.saturating_mul(MIB),
            small_expanded_max_bytes: a.small_expanded.saturating_mul(MIB),
            bulk_body_max_bytes: a.bulk_compressed.saturating_mul(MIB),
            bulk_expanded_max_bytes: a.bulk_expanded.saturating_mul(MIB),
            ..Limits::default()
        })
    }
}
