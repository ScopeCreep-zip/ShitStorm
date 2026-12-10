//! The observation envelope parsers emit and the newsroom ingests.
//! Mirrors `intelligence/observation.schema.json`; the payload is a closed
//! tagged union selected by `kind`.

use serde::{Deserialize, Serialize};

pub const OBSERVATION_SCHEMA_VERSION: u32 = 1;

// Fields added after the first release are omitted from the serialized
// payload while they hold their default, so the payload digest of a record
// that does not use them is unchanged.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes the field by reference"
)]
fn is_false(b: &bool) -> bool {
    !*b
}

/// One immutable observation per source-record revision. Timestamps are
/// RFC 3339 UTC strings; unknown timestamps are `None`, never invented.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub schema_version: u32,
    /// Registry id of the source (`intelligence/source-registry.json`).
    pub source_id: String,
    /// The provider's own stable identifier for this record.
    pub record_id: String,
    /// Provider revision marker (version, lastModified, catalog version...).
    pub revision: String,
    /// When the broker retrieved the bytes this record came from.
    pub received_at: String,
    /// When the described event happened, if the provider says.
    pub event_at: Option<String>,
    pub published_at: Option<String>,
    /// Provider measurement time, not polling time.
    pub observed_at: Option<String>,
    /// Day-precision facts (KEV dateAdded, EPSS score date), `YYYY-MM-DD`.
    pub effective_date: Option<String>,
    /// SHA-256 (lowercase hex) of the canonical payload JSON.
    pub digest: String,
    #[serde(flatten)]
    pub payload: Payload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Payload {
    Kev(Kev),
    Vulnerability(Vulnerability),
    Epss(Epss),
    Vendor(VendorFix),
    ServiceStatus(ServiceStatus),
    Outage(Outage),
    Advisory(Advisory),
    News(News),
    Media(Media),
}

impl Payload {
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Payload::Kev(_) => "kev",
            Payload::Vulnerability(_) => "vulnerability",
            Payload::Epss(_) => "epss",
            Payload::Vendor(_) => "vendor",
            Payload::ServiceStatus(_) => "service_status",
            Payload::Outage(_) => "outage",
            Payload::Advisory(_) => "advisory",
            Payload::News(_) => "news",
            Payload::Media(_) => "media",
        }
    }
}

/// A CISA Known Exploited Vulnerabilities catalog entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kev {
    pub cve_id: String,
    pub vendor_project: String,
    pub product: String,
    pub vulnerability_name: String,
    /// `YYYY-MM-DD`; the catalog date, not when exploitation began.
    pub date_added: String,
    pub due_date: Option<String>,
    pub required_action: String,
    /// `Some(true)` only when the catalog says "Known"; "Unknown" is `None`.
    pub known_ransomware_use: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cvss {
    /// "3.1", "4.0"...
    pub version: String,
    pub base_score: f64,
    pub vector: String,
    /// Who issued the score (CNA name, "NVD", ...).
    pub issuer: String,
}

/// CISA's SSVC decision points as published in the CVE record's ADP container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ssvc {
    /// "none" | "poc" | "active"
    pub exploitation: String,
    /// "yes" | "no"
    pub automatable: String,
    /// "partial" | "total"
    pub technical_impact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffectedProduct {
    pub vendor: String,
    pub product: String,
}

/// The CVE record's `cveMetadata.state`. A rejected record is kept as a
/// revision so a published statement about the CVE can be withdrawn
/// (02 "Acquisition contracts", CVE List).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordState {
    #[default]
    Published,
    Rejected,
}

impl RecordState {
    #[must_use]
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes the field by reference"
    )]
    pub fn is_published(&self) -> bool {
        *self == RecordState::Published
    }
}

/// CVE record metadata (CVE List or NVD).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vulnerability {
    pub cve_id: String,
    pub title: Option<String>,
    pub cvss: Option<Cvss>,
    pub ssvc: Option<Ssvc>,
    pub affected: Vec<AffectedProduct>,
    #[serde(default, skip_serializing_if = "RecordState::is_published")]
    pub state: RecordState,
}

/// One row of the FIRST EPSS daily dataset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Epss {
    pub cve_id: String,
    /// 0.0..=1.0 estimated probability of exploitation in the next 30 days.
    pub probability: f64,
    pub percentile: f64,
    pub score_date: String,
    pub model_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remediation {
    VendorFix,
    Mitigation,
    Workaround,
    NoneAvailable,
    NoFixPlanned,
    Unknown,
}

/// A vendor's statement about a fix for its own product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorFix {
    pub vendor: String,
    pub product: String,
    pub advisory_id: String,
    pub cve_ids: Vec<String>,
    pub fixed_version: Option<String>,
    pub remediation: Remediation,
    /// The issuer withdrew the statement.
    #[serde(default, skip_serializing_if = "is_false")]
    pub withdrawn: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentStatus {
    Investigating,
    Identified,
    Monitoring,
    Resolved,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentImpact {
    Unknown,
    None,
    Maintenance,
    Minor,
    Major,
    Critical,
}

/// A provider's own statement about an incident on its own service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceStatus {
    /// Trusted display name comes from the registry, not from the feed.
    pub incident_id: String,
    pub name: String,
    pub status: IncidentStatus,
    pub impact: IncidentImpact,
    pub components: Vec<String>,
    pub started_at: Option<String>,
    pub updated_at: Option<String>,
    pub resolved_at: Option<String>,
    /// The provider's component identifiers (02 "Statuspage").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component_ids: Vec<String>,
    /// The provider's update history, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<IncidentUpdate>,
}

/// One provider update to an incident: its explicit status and time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncidentUpdate {
    pub update_id: String,
    pub status: IncidentStatus,
    pub at: Option<String>,
}

/// A measured connectivity outage for a geography or network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outage {
    pub event_id: String,
    /// "country" | "region" | "network"
    pub entity_type: String,
    /// ISO 3166-1 alpha-2 for countries, ASN for networks, provider code otherwise.
    pub entity_code: String,
    pub entity_name: String,
    /// Provider-stated scope such as "nationwide" or "regional".
    pub scope: Option<String>,
    /// Provider-stated cause category, if any. Never inferred.
    pub cause: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    /// Provider-stated coverage of the measurement, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<String>,
    /// Units of the provider's measurement, as published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<String>,
}

/// An official advisory (CERT, agency or vendor bulletin) as feed metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_field_names,
    reason = "The advisory ID field is part of the public Rust and serialized observation contracts"
)]
pub struct Advisory {
    pub advisory_id: String,
    pub title: String,
    pub url: Option<String>,
    pub cve_ids: Vec<String>,
    /// The feed's update time; the envelope's `published_at` is the
    /// publication time, kept separately.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// The feed's permitted summary, markup removed and bounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// The issuer withdrew or retracted the advisory.
    #[serde(default, skip_serializing_if = "is_false")]
    pub withdrawn: bool,
}

/// News feed metadata: headline, link and identifiers only, never body text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct News {
    pub guid: String,
    pub title: String,
    pub url: Option<String>,
    pub cve_ids: Vec<String>,
    /// The feed's update time, kept apart from `published_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

pub const RECEIPT_RECORD_VERSION: u32 = 1;

/// What one contact with a provider produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckOutcome {
    /// New bytes were retrieved (and, in the parser's copy, accepted).
    Fetched,
    /// HTTP 304.
    NotModified,
    /// HTTP 200 with bytes identical to the last accepted body.
    Unchanged,
}

/// One acquisition receipt as it travels broker -> parser -> newsroom.
///
/// The broker writes a record (`<receipt_id>.check.json`) for a 304 or an
/// unchanged body, which spool no body; the parser passes those through and
/// writes one for every body it accepts (`<receipt_id>.receipt.json` beside
/// the observations). A check moves a source's successful-check time only:
/// it is monitoring freshness, never evidence time (02 "Polling and
/// persistence").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRecord {
    pub record_version: u32,
    pub source_id: String,
    pub receipt_id: String,
    /// When the broker contacted the provider, RFC 3339 UTC.
    pub retrieved_at: String,
    pub outcome: CheckOutcome,
    pub http_status: u16,
    /// SHA-256 of the body; `None` for a 304.
    pub sha256: Option<String>,
    /// Observations the parser emitted; `None` in the broker's copy.
    pub observations: Option<u64>,
    /// The parser build that handled the receipt; `None` in the broker's copy.
    pub parser_version: Option<String>,
    /// The URL the bytes were read from: `https://`, without query, fragment
    /// or credentials (02 "Data flow": the receipt's original locator).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<String>,
}

/// Coverage counts for one fixed query over one interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub query_id: String,
    pub interval_start: String,
    pub interval_end: String,
    pub matched: u64,
    pub total: u64,
}
