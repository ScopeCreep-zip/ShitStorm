//! Station sidecar records: source facts the closed v0.21 observation schema
//! has no field for. Each names the observation it belongs to by source,
//! record and content digest, travels in the same spool file right after
//! it, and is stored beside it; the observation itself stays schema-exact.
//! docs/08 "Observation sidecars" lists what is carried and why.

use serde::{Deserialize, Serialize};

pub const EXTENSION_VERSION: u32 = 1;

/// The JSON key that tells a sidecar line from an observation line.
pub const EXTENSION_KEY: &str = "extension_version";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    #[expect(
        clippy::struct_field_names,
        reason = "the wire key `extension_version` leads every sidecar line; ingest tells sidecars from observations by it"
    )]
    pub extension_version: u32,
    pub source_id: String,
    pub record_id: String,
    /// The observation's `digest`; a sidecar for any other revision is
    /// refused.
    pub digest: String,
    pub facts: Facts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Facts {
    /// CISA's SSVC decision points from the CVE record's CISA-ADP
    /// container. Attributed display only: 03 forbids taking a publisher's
    /// decision values as a production predicate.
    Ssvc(Ssvc),
    /// KEV's `forensicTriage` (BOD 26-04). Sent only when the catalog
    /// states it: an entry without the field is unknown, never "no".
    KevTriage { forensic_triage: bool },
    /// The CWE ids the record names, in the record's order: KEV's `cwes`,
    /// a CVE record's CNA `problemTypes`. Sent only when there is at least
    /// one; they select OWASP guidance (docs/08 "OWASP guidance").
    Weaknesses { cwes: Vec<String> },
    /// Each affected component's status from a Statuspage incident, as
    /// the provider states it while the incident is listed. Sent only when
    /// at least one component has a documented status; the separately
    /// structured consequence the evidence rules ask of an outage
    /// (docs/08 "Provider incidents").
    Components { components: Vec<ComponentState> },
    /// The record's ids in other vulnerability databases, in the record's
    /// order (OSV: "GHSA-…", "PYSEC-…"), which the schema's CVE-only
    /// `aliases` cannot hold. Sent only when there is at least one; the
    /// newsroom asks OSV for the package records they name (docs/08
    /// "Observation sidecars").
    DatabaseAliases { ids: Vec<String> },
}

/// Most database ids one sidecar carries.
pub const DATABASE_ALIASES_MAX: usize = 16;

/// A valid database alias list: 1 to [`DATABASE_ALIASES_MAX`] distinct
/// well-formed ids.
pub fn database_aliases_valid(ids: &[String]) -> bool {
    let distinct = ids.iter().enumerate().all(|(i, c)| !ids[..i].contains(c));
    !ids.is_empty()
        && ids.len() <= DATABASE_ALIASES_MAX
        && distinct
        && ids.iter().all(|c| crate::lookups::is_database_id(c))
}

/// Most components one sidecar carries.
pub const COMPONENTS_MAX: usize = 64;
/// Longest component name carried.
pub const COMPONENT_NAME_MAX: usize = 200;

/// One component and the status its provider gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentState {
    pub name: String,
    pub status: ComponentStatus,
}

/// Statuspage's documented component statuses (Atlassian, "What is a
/// component"); a status outside them is not carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentStatus {
    Operational,
    UnderMaintenance,
    /// "Working but is slow or otherwise impacted in a minor way."
    DegradedPerformance,
    /// "Completely broken for a subset of customers."
    PartialOutage,
    /// "Completely unavailable."
    MajorOutage,
}

impl ComponentStatus {
    /// The status as Statuspage spells it; `None` for anything else.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "operational" => Some(Self::Operational),
            "under_maintenance" => Some(Self::UnderMaintenance),
            "degraded_performance" => Some(Self::DegradedPerformance),
            "partial_outage" => Some(Self::PartialOutage),
            "major_outage" => Some(Self::MajorOutage),
            _ => None,
        }
    }

    /// Customers cannot use the component: a partial or major outage.
    #[must_use]
    pub fn is_outage(self) -> bool {
        matches!(self, Self::PartialOutage | Self::MajorOutage)
    }
}

/// A valid components list: 1 to [`COMPONENTS_MAX`] components with
/// distinct, non-empty, bounded names free of control characters.
pub fn components_valid(components: &[ComponentState]) -> bool {
    let distinct = components
        .iter()
        .enumerate()
        .all(|(i, c)| components[..i].iter().all(|o| o.name != c.name));
    !components.is_empty()
        && components.len() <= COMPONENTS_MAX
        && distinct
        && components.iter().all(|c| {
            !c.name.trim().is_empty()
                && c.name.chars().count() <= COMPONENT_NAME_MAX
                && !c.name.chars().any(char::is_control)
        })
}

/// Most CWE ids one sidecar carries.
pub const WEAKNESSES_MAX: usize = 32;

/// `CWE-` followed by 1 to 7 digits, no leading zero.
pub fn is_cwe_id(s: &str) -> bool {
    s.strip_prefix("CWE-").is_some_and(|n| {
        (1..=7).contains(&n.len()) && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit())
    })
}

/// A valid weaknesses list: 1 to [`WEAKNESSES_MAX`] distinct CWE ids.
pub fn weaknesses_valid(cwes: &[String]) -> bool {
    let distinct = cwes.iter().enumerate().all(|(i, c)| !cwes[..i].contains(c));
    !cwes.is_empty()
        && cwes.len() <= WEAKNESSES_MAX
        && distinct
        && cwes.iter().all(|c| is_cwe_id(c))
}

/// The CWE ids among `candidates`, in order, without repeats, at most
/// [`WEAKNESSES_MAX`]. Non-CWE entries ("NVD-CWE-Other", free text) are
/// skipped: they name no weakness.
pub fn collect_cwes<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in candidates {
        let c = c.trim();
        if is_cwe_id(c) && !out.iter().any(|o| o == c) {
            out.push(c.to_string());
            if out.len() == WEAKNESSES_MAX {
                break;
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ssvc {
    /// The SSVC version the assessment states ("2.0.3").
    pub version: String,
    /// When CISA made the assessment, RFC 3339 UTC; `None` if unstated.
    pub assessed_at: Option<String>,
    /// The ADP container's `providerMetadata.shortName`.
    pub assessor: String,
    /// "none", "poc" or "active", as published.
    pub exploitation: String,
    /// "yes" or "no".
    pub automatable: String,
    /// "partial" or "total".
    pub technical_impact: String,
}
