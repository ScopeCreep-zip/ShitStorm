//! The KEV trend series and the per-source health rows of a publication.

use serde::{Deserialize, Serialize};

/// KEV catalog additions per UTC day, oldest first, completed days only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KevTrend {
    pub days: Vec<KevDay>,
    pub last_7_days: u32,
    pub previous_7_days: u32,
    pub catalog_total: u32,
    pub credit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KevDay {
    pub date: String,
    pub additions: u32,
    /// The count comes from a complete catalog retrieved after the day
    /// ended. `false` is a gap to draw as missing, never as zero.
    #[serde(default)]
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Current,
    Stale,
    /// Enabled, but never fetched successfully.
    Unavailable,
    /// Not enabled in the registry and has never delivered anything.
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceHealth {
    pub source_id: String,
    pub display_name: String,
    pub freshness: Freshness,
    /// Last accepted fetch; `None` when there has been none.
    pub last_success_unix: Option<i64>,
}
