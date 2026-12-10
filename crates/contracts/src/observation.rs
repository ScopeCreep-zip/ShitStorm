//! The observation envelope parsers emit and the newsroom ingests:
//! `intelligence/observation.schema.json` version 2, field for field. The
//! payload is a closed tagged union selected by `kind`; every optional field
//! is serialized as `null`, never omitted, as the schema requires.

use serde::{Deserialize, Serialize};

mod digest;
mod validate;

pub use digest::{canonical_json, content_digest, lower_hex, sha256_hex};
pub use validate::{ObservationError, is_cve, is_date, validate};

pub const OBSERVATION_SCHEMA_VERSION: u32 = 2;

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
    /// Provider measurement or update time, not polling time.
    pub observed_at: Option<String>,
    /// Day-precision facts (KEV dateAdded, EPSS score date), `YYYY-MM-DD`.
    pub effective_date: Option<String>,
    /// [`content_digest`]: SHA-256 over the canonical record without
    /// `schema_version`, `revision`, `received_at` and `digest` (02 "Polling
    /// and persistence").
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
    Vendor(Vendor),
    Outage(Outage),
    Traffic(Traffic),
    Advisory(Advisory),
    News(News),
    Media(Media),
    Dependency(Dependency),
}

impl Payload {
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Payload::Kev(_) => "kev",
            Payload::Vulnerability(_) => "vulnerability",
            Payload::Epss(_) => "epss",
            Payload::Vendor(_) => "vendor",
            Payload::Outage(_) => "outage",
            Payload::Traffic(_) => "traffic",
            Payload::Advisory(_) => "advisory",
            Payload::News(_) => "news",
            Payload::Media(_) => "media",
            Payload::Dependency(_) => "dependency",
        }
    }
}

/// The catalog's ransomware field: "Known", or anything else as unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RansomwareUse {
    Known,
    Unknown,
}

/// A CISA Known Exploited Vulnerabilities catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kev {
    pub cve: String,
    pub catalog_version: String,
    /// `YYYY-MM-DD`; the catalog date, not when exploitation began.
    pub date_added: String,
    pub vendor: String,
    pub product: String,
    pub name: String,
    pub required_action: String,
    pub due_date: Option<String>,
    pub ransomware_use: RansomwareUse,
}

/// One row of the FIRST EPSS daily dataset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Epss {
    pub cve: String,
    /// 0.0..=1.0 estimated probability of exploitation in the next 30 days.
    pub probability: f64,
    pub percentile: f64,
    pub score_date: String,
    pub model_version: String,
}

/// The record's lifecycle state. A rejected or withdrawn record is kept as
/// a revision so a published statement about it can be withdrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordState {
    Published,
    Rejected,
    Withdrawn,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AffectedStatus {
    Affected,
    Unaffected,
    Unknown,
}

/// One affected product or package, with the issuer's original version text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Affected {
    /// Package ecosystem (npm, PyPI...) for package records.
    pub ecosystem: Option<String>,
    pub vendor: Option<String>,
    pub product: String,
    pub version_text: Option<String>,
    pub status: AffectedStatus,
    pub fixed_version: Option<String>,
}

/// An attributed severity score: system ("CVSS 3.1"), score, vector and who
/// assessed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Severity {
    pub system: String,
    pub score: f64,
    pub vector: Option<String>,
    pub assessor: String,
}

/// A vulnerability record (CVE List, NVD, OSV, GitHub Advisory Database).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vulnerability {
    /// CVE id, or the database's own id (GHSA-...) with CVE `aliases`.
    pub id: String,
    pub aliases: Vec<String>,
    pub state: RecordState,
    pub description: Option<String>,
    pub affected: Vec<Affected>,
    pub severity: Vec<Severity>,
    pub references: Vec<String>,
}

/// A vendor's structured advisory about its own products.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vendor {
    pub advisory_id: String,
    pub title: String,
    pub affected: Vec<Affected>,
    pub cves: Vec<String>,
    pub guidance: Option<String>,
    pub url: Option<String>,
}

/// The provider's explicit incident state. `Unknown` when it states none
/// the contract knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentState {
    Investigating,
    Identified,
    Monitoring,
    Resolved,
    Unknown,
    Scheduled,
}

/// A provider's statement about an incident on its own service, or a
/// provider-attributed connectivity outage annotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outage {
    pub incident_id: String,
    /// As the provider names itself; the trusted display name comes from
    /// the registry.
    pub provider: String,
    pub title: String,
    pub state: IncidentState,
    pub components: Vec<String>,
    pub region_ids: Vec<String>,
    pub observed_impact: Option<String>,
    /// Provider-stated cause, if any. Never inferred.
    pub cause: Option<String>,
    pub url: Option<String>,
    /// The provider's latest update time for the incident.
    pub update_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    Complete,
    Partial,
    Unknown,
}

/// One provider-measured series value over a window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traffic {
    pub region_id: String,
    pub signal: String,
    pub unit: String,
    pub start: String,
    pub end: String,
    pub value: Option<f64>,
    pub coverage: Coverage,
    pub model: Option<String>,
}

/// An official advisory (CERT, agency or vendor bulletin) as feed metadata.
/// The title never qualifies as confirmed exploitation or an exact
/// remediation statement (02 "Acquisition contracts").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_field_names,
    reason = "The advisory ID field is part of the public Rust and serialized observation contracts"
)]
pub struct Advisory {
    pub advisory_id: String,
    pub title: String,
    pub cves: Vec<String>,
    /// The feed's summary as bounded plain text.
    pub excerpt: Option<String>,
    pub url: Option<String>,
    /// Structured guidance; `None` unless the issuer supplies it as a field.
    pub guidance: Option<String>,
}

/// What a news item is, when the registry or feed says; never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentClass {
    Reporting,
    Opinion,
    Research,
    VendorMarketing,
    Unknown,
}

/// A news feed item: discovery evidence, never a broadcast text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct News {
    pub native_id: String,
    pub title: String,
    pub excerpt: Option<String>,
    pub url: Option<String>,
    pub cves: Vec<String>,
    pub content_class: ContentClass,
}

/// Coverage counts for one fixed query over one interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub query_id: String,
    pub start: String,
    pub end: String,
    pub matched: u64,
    pub total: u64,
    /// The coverage index the counts come from.
    pub index: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    Software,
    Infrastructure,
    Identity,
    Operational,
    DataCustody,
    Distribution,
    Financial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applicability {
    Qualified,
    Unknown,
    NotApplicable,
}

/// A qualified potential relationship between two entities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub parent: String,
    pub child: String,
    pub kind: DependencyKind,
    pub applicability: Applicability,
    pub as_of: String,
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
