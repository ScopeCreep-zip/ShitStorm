//! The immutable publication snapshot. The publisher writes it; playout,
//! narration and the public export read it. Nothing downstream of this type
//! sees raw feed content.
//!
//! All times are UTC seconds since the Unix epoch. Every sourced item carries
//! `credit_ids` that resolve in `Publication::credits`; an item without a
//! resolvable credit must not air.

use serde::{Deserialize, Serialize};

mod briefs;
mod content;
mod correction;
mod guidance;
mod history;
mod label;
mod network;
mod reports;
mod series;
mod text_items;
pub use briefs::{BriefBasis, ConsumerAdvisory, NewsBrief};
pub use guidance::{Obligation, Recommendation, Urgency};
pub use history::{
    AudienceRecord, ConditionHistory, ConditionTime, DueHistory, HistoryView, KevHistory,
    KevRecord, Named, Period, PeriodHistory, RecordUnit, WeekPoint,
};
pub use label::vendor_product;
pub use network::NetworkCountry;
pub use reports::ProviderReport;
pub use series::{Freshness, KevDay, KevTrend, SourceHealth};
pub use text_items::{AdvisoryItem, ConsumerAdvice, NewsItem};

pub const PUBLICATION_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_field_names,
    reason = "The publication ID field is part of the public Rust and serialized publication contracts"
)]
pub struct Publication {
    pub schema_version: u32,
    pub publication_id: String,
    /// Monotonic; both graphics and speech for a scene use the same revision.
    pub revision: u64,
    pub created_unix: i64,
    /// After this instant nothing in the snapshot may air as current.
    pub valid_until_unix: i64,
    pub policy_version: String,
    pub credits: Vec<Credit>,
    /// The station-written claims pages bind to by id (product-page schema
    /// `brief`, `advisory`): exact text, its credits and how it is
    /// verified. Every claim id a view item names resolves here.
    #[serde(default)]
    pub claims: Vec<PublishedClaim>,
    pub views: Views,
}

/// One claim of this revision, as a page shows and speaks it. The text is
/// built by a fixed station template from typed evidence; it is never a
/// publisher's sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishedClaim {
    pub claim_id: String,
    pub text: String,
    /// `external`, `derived` or `local` (publication-provenance schema).
    pub kind: String,
    /// `confirmed`, `attributed`, `disputed`, `derived` or `local`.
    pub verification: String,
    /// Resolve in `Publication::credits`; display credits first.
    pub credit_ids: Vec<String>,
}

impl Publication {
    #[must_use]
    pub fn claim(&self, id: &str) -> Option<&PublishedClaim> {
        self.claims.iter().find(|c| c.claim_id == id)
    }

    #[must_use]
    pub fn credit(&self, id: &str) -> Option<&Credit> {
        self.credits.iter().find(|c| c.id == id)
    }

    #[must_use]
    pub fn is_current(&self, now_unix: i64) -> bool {
        now_unix < self.valid_until_unix
    }
}

/// A source credit. Names come from the registry, never from feed content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    pub id: String,
    pub source_id: String,
    pub display_name: String,
    pub spoken_name: String,
    /// Publication or measurement time of the supporting evidence.
    pub evidence_unix: Option<i64>,
    /// The issuer's advisory or catalog identifier, when the evidence is an
    /// advisory, a vendor statement or a CVE record.
    #[serde(default)]
    pub advisory_id: Option<String>,
    /// The issuer's own public page for the evidence: `https://` only, no
    /// query, fragment or credentials. Inert text on air, a link on the site.
    #[serde(default)]
    pub public_url: Option<String>,
    /// The evidence was published after the event it describes and is used
    /// with hindsight (02 "Claim-specific authority", historical impact).
    #[serde(default)]
    pub retrospective: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Views {
    pub conditions: Vec<ScopeAssessment>,
    pub vulnerabilities: Vec<VulnerabilityCard>,
    pub patches: Vec<PatchItem>,
    pub advisories: Vec<AdvisoryItem>,
    pub news: Vec<NewsItem>,
    #[serde(default)]
    pub briefs: Vec<NewsBrief>,
    #[serde(default)]
    pub consumer_advisories: Vec<ConsumerAdvisory>,
    pub incidents: Vec<IncidentItem>,
    pub outages: Vec<OutageItem>,
    pub media: Vec<MediaItem>,
    pub kev_trend: Option<KevTrend>,
    /// The trends product's history pages (docs/08 "History pages").
    #[serde(default)]
    pub history: Option<HistoryView>,
    pub bulletins: Vec<BulletinItem>,
    pub corrections: Vec<CorrectionItem>,
    pub source_health: Vec<SourceHealth>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Consumer,
    Enterprise,
    Developer,
    CriticalInfrastructure,
    InternetInfrastructure,
    EmergingTechnology,
}

impl Scope {
    pub const ALL: [Scope; 6] = [
        Scope::Consumer,
        Scope::Enterprise,
        Scope::Developer,
        Scope::CriticalInfrastructure,
        Scope::InternetInfrastructure,
        Scope::EmergingTechnology,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Scope::Consumer => "Consumers",
            Scope::Enterprise => "Enterprise",
            Scope::Developer => "Developers",
            Scope::CriticalInfrastructure => "Critical infrastructure",
            Scope::InternetInfrastructure => "Internet infrastructure",
            Scope::EmergingTechnology => "Emerging technology",
        }
    }
}

/// Realized consequences. Mirrors `intelligence/impact-policy.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrentCondition {
    Unknown,
    NoNewReports,
    NoWidespreadHarmEstablished,
    LocalizedIncident,
    SevereObserved,
    Recovering,
}

/// Why a scope's current condition is `unknown`, so narration can say why
/// visibility is poor. Set only when `current` is `Unknown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownReason {
    /// No source in the registry can state the scope's current conditions,
    /// enabled or not: the station does not monitor it.
    NotMonitored,
    /// No enabled source monitors the scope (or the publication omits it).
    NoCoverage,
    /// Monitoring exists but at least one monitor is not current.
    Stale,
    /// The rule table found the scope's evidence in material conflict.
    Conflict,
    /// An open provider incident has gone quiet or dropped out unresolved.
    IncidentUnconfirmed,
}

/// Prospective harm. Never an observed condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreatOutlook {
    Unknown,
    ResearchAdvisory,
    Watch,
    ScopedWarning,
    SevereThreatWarning,
}

/// How severe the prospective consequences could be: an attribute of the
/// threat outlook, never a sixth assessment (impact-policy
/// `potential_severity`). Set only from evidence that states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PotentialSeverity {
    Elevated,
    Severe,
}

/// Recommended response and timing (03 "Independent outputs"). `Unknown`
/// unless dated authoritative guidance applies to the scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionUrgency {
    #[default]
    Unknown,
    /// Dated guidance recommends an action; no obligation is established.
    Recommended,
    /// An authority has set a mandatory, dated obligation for some of the
    /// scope's population.
    Required,
}

/// Enduring implications for national capabilities, essential services and
/// international security. Needs attributed potential or realized strategic
/// evidence; `Unknown` otherwise.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategicSignificance {
    #[default]
    Unknown,
    Potential,
    Realized,
}

/// One audience scope's independent assessment. Derived by the station
/// (attributed on air to the station's model), supported by `credit_ids`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopeAssessment {
    pub scope: Scope,
    pub current: CurrentCondition,
    /// Set exactly when `current` is `Unknown`.
    #[serde(default)]
    pub unknown_reason: Option<UnknownReason>,
    pub outlook: ThreatOutlook,
    /// `None` is unknown; never derived without evidence that states it.
    #[serde(default)]
    pub potential_severity: Option<PotentialSeverity>,
    #[serde(default)]
    pub action_urgency: ActionUrgency,
    #[serde(default)]
    pub strategic_significance: StrategicSignificance,
    /// Number of events behind `current` / `outlook`, for the board.
    pub current_event_count: u32,
    pub outlook_event_count: u32,
    /// Newest evidence time supporting this assessment; `None` when unknown.
    pub evidence_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    /// Further eligible sources behind the assessment, for the source page
    /// and the ledger.
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
    /// The credits (of `credit_ids` and `overflow_credit_ids`) behind the
    /// current condition alone, so a sentence about it names only its own
    /// sources and never the outlook's (02 "Publication, rendering and
    /// narration"); empty when it rests on no source.
    #[serde(default)]
    pub current_credit_ids: Vec<String>,
    /// The credits behind the threat outlook alone.
    #[serde(default)]
    pub outlook_credit_ids: Vec<String>,
    /// The credits behind the action urgency alone.
    #[serde(default)]
    pub urgency_credit_ids: Vec<String>,
    /// The station's grade of the most urgent applicable guidance; `None`
    /// is unknown. It never moves either weather output.
    #[serde(default)]
    pub urgency_grade: Option<Urgency>,
    /// When the evidence behind `outlook` stops supporting it, so a later
    /// day shows the outlook only while it still holds (docs/08 "Extended
    /// Forecast"); `None` with no outlook evidence.
    #[serde(default)]
    pub outlook_valid_until_unix: Option<i64>,
    /// The provider statements behind a "no widespread harm established"
    /// condition, said beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub provider_reports: Vec<ProviderReport>,
}

impl ScopeAssessment {
    /// Every output unknown, no evidence: what a scope says with no data.
    #[must_use]
    pub fn unknown(scope: Scope) -> Self {
        ScopeAssessment {
            scope,
            current: CurrentCondition::Unknown,
            unknown_reason: Some(UnknownReason::NoCoverage),
            outlook: ThreatOutlook::Unknown,
            potential_severity: None,
            action_urgency: ActionUrgency::Unknown,
            strategic_significance: StrategicSignificance::Unknown,
            current_event_count: 0,
            outlook_event_count: 0,
            evidence_unix: None,
            credit_ids: Vec::new(),
            overflow_credit_ids: Vec::new(),
            current_credit_ids: Vec::new(),
            outlook_credit_ids: Vec::new(),
            urgency_credit_ids: Vec::new(),
            urgency_grade: None,
            outlook_valid_until_unix: None,
            provider_reports: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VulnerabilityCard {
    pub cve_id: String,
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub name: Option<String>,
    /// Date added to the KEV catalog (`YYYY-MM-DD`), if catalogued.
    pub kev_date_added: Option<String>,
    pub kev_due_date: Option<String>,
    /// `Some(true)` when the catalog says "Known"; `None` when it says
    /// "Unknown" or is silent. Never `Some(false)` from KEV.
    pub known_ransomware_use: Option<bool>,
    pub cvss_score: Option<f64>,
    pub cvss_version: Option<String>,
    pub cvss_issuer: Option<String>,
    /// The issuer's CVSS vector string, kept with the score (02 "Claim-specific
    /// authority": preserve vector and version).
    #[serde(default)]
    pub cvss_vector: Option<String>,
    /// Why `cvss_score` is `None`; `None` exactly when there is a score.
    #[serde(default)]
    pub cvss_unknown: Option<ScoreUnknown>,
    /// 0.0..=1.0 with the dataset date it came from.
    pub epss_probability: Option<f64>,
    pub epss_date: Option<String>,
    /// The EPSS model version the probability came from.
    #[serde(default)]
    pub epss_model_version: Option<String>,
    /// The score's percentile among all scored CVEs on `epss_date`, 0.0..=1.0;
    /// shown beside the probability, never alone (FIRST).
    #[serde(default)]
    pub epss_percentile: Option<f64>,
    /// Score on `epss_date` minus the score seven days earlier, in
    /// percentage points; `None` without both scores from one model version.
    #[serde(default)]
    pub epss_change_7d: Option<f64>,
    /// Vendor-stated fix availability; `None` means not established.
    pub fix_available: Option<bool>,
    /// CISA-ADP's SSVC points, attributed; never a predicate (03).
    #[serde(default)]
    pub ssvc: Option<crate::extension::Ssvc>,
    /// KEV's BOD 26-04 forensic-triage flag; `None` if unstated.
    #[serde(default)]
    pub kev_forensic_triage: Option<bool>,
    /// The OWASP guidance claim that says what to do (docs/08 "OWASP
    /// guidance"); `None` when no entry applies.
    #[serde(default)]
    pub action_claim_id: Option<String>,
    /// The weakness class of `name` in a reviewed short form
    /// ("AUTHORIZATION BYPASS"); `None` for a class the table lacks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<String>,
    /// CISA's required action as one screen line ("APPLY VENDOR
    /// MITIGATIONS"), from the reviewed table; `None` when it is none of
    /// its phrasings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kev_action: Option<String>,
    /// At most `max_display_credits` credits for the screen.
    pub credit_ids: Vec<String>,
    /// Further eligible sources behind the card's fields, for the source
    /// page and the ledger. Every field shown rests on `credit_ids` or here.
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
    /// Fields left `None` because credited sources disagreed.
    #[serde(default)]
    pub withheld: Vec<WithheldField>,
}

/// Why a card shows no CVSS score: never "N/A" for a CVE whose record
/// was simply not held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreUnknown {
    /// No CVE record for it is held yet; the station has asked the CVE
    /// Program for it.
    NotRetrieved,
    /// The records held carry no CVSS score.
    NotScored,
    /// Credited sources give different scores (`withheld` says which).
    Withheld,
}

/// A field the resolver withheld, and why (02 "Resolver contract", step 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WithheldField {
    pub field: String,
    pub reason: String,
    /// Each disagreeing source's value, credited, so the ledger can present
    /// attributed alternatives instead of a single unqualified value.
    #[serde(default)]
    pub alternatives: Vec<AttributedValue>,
}

/// One source's value for a contested field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttributedValue {
    pub credit_id: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchItem {
    pub vendor: String,
    pub product: String,
    pub advisory_id: String,
    pub cve_ids: Vec<String>,
    pub fixed_version: Option<String>,
    /// Remediation deadline published by an authority (e.g. KEV due date).
    pub deadline: Option<String>,
    pub published_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    #[serde(default)]
    pub recommendation: Option<Recommendation>,
    /// The issuer's recommendation to every other organization, beside a
    /// `recommendation` that binds only its own population: a KEV due date
    /// binds U.S. federal agencies (BOD 26-04) and CISA "strongly
    /// recommends" the fix to all organizations (docs/08 "Action urgency").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization_recommendation: Option<Recommendation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentPhase {
    /// Provider reports an ongoing disruption.
    Disruption,
    /// Provider reports a fix is in place and is monitoring.
    Recovering,
    Resolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentSeverity {
    Minor,
    Major,
    Critical,
}

/// A provider-reported service incident. The provider's severity is its own
/// label, not the station's assessment; `None` when the provider's record
/// states none (outage observations of schema version 2 carry no impact).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncidentItem {
    pub incident_id: String,
    pub provider: String,
    pub title: String,
    pub phase: IncidentPhase,
    pub provider_severity: Option<IncidentSeverity>,
    pub components: Vec<String>,
    /// The provider's stated status of each affected component, when its
    /// feed gives one (Statuspage); empty is unknown. Only a partial or
    /// major outage makes the incident observed harm (docs/08 "Provider
    /// incidents").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component_states: Vec<crate::extension::ComponentState>,
    pub started_unix: Option<i64>,
    pub updated_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutageItem {
    pub event_id: String,
    pub entity_type: String,
    pub entity_code: String,
    pub entity_name: String,
    pub scope: Option<String>,
    pub cause: Option<String>,
    pub ongoing: bool,
    pub started_unix: Option<i64>,
    pub ended_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
    /// Provider-stated coverage of the measurement (what was monitored).
    #[serde(default)]
    pub coverage: Option<String>,
    /// Units of the provider's measurement, as published.
    #[serde(default)]
    pub units: Option<String>,
    pub measured_by: Option<String>,
    /// The window a measured source's summary covers (IODA's `from` and
    /// `until`): when the drop was seen, not when it began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_start_unix: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_end_unix: Option<i64>,
    /// A network's related countries (`network`; empty when unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub countries: Vec<NetworkCountry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaItem {
    pub query_id: String,
    pub label: String,
    pub matched: u64,
    pub total: u64,
    pub window_start_unix: i64,
    pub window_end_unix: i64,
    pub credit_ids: Vec<String>,
    /// The provider's bins that make up the window, oldest first: the
    /// design's `points[]` (layouts.json `media`). A bin the provider did
    /// not report is absent, never a zero. Empty in publications from
    /// before the bins were published.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<MediaPoint>,
}

/// One provider bin of a media query: matched and monitored articles over
/// `start_unix..end_unix`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaPoint {
    pub start_unix: i64,
    pub end_unix: i64,
    pub matched: u64,
    pub total: u64,
}

/// An urgent bulletin admitted by policy from an allow-listed official issuer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BulletinItem {
    pub bulletin_id: String,
    pub headline: String,
    pub action: Option<String>,
    pub expires_unix: i64,
    pub credit_ids: Vec<String>,
    /// The audience the issuer addressed. A bulletin without one must not air.
    #[serde(default)]
    pub scope: Option<Scope>,
    /// The issuer's publication time.
    #[serde(default)]
    pub issued_unix: Option<i64>,
    /// Registry display name of the issuer.
    #[serde(default)]
    pub issuer: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionItem {
    pub correction_id: String,
    /// What the earlier publication said, and what replaces it.
    pub withdrawn: String,
    pub replacement: Option<String>,
    pub issued_unix: i64,
    pub credit_ids: Vec<String>,
    /// The last publication that carried the withdrawn statement.
    #[serde(default)]
    pub prior_publication_id: Option<String>,
    #[serde(default)]
    pub prior_revision: Option<u64>,
    /// Whether, and in which revision, the statement actually aired.
    #[serde(default)]
    pub aired: crate::aired::AiredStatus,
}
