//! Read-only views of the policy files the newsroom obeys. Only the fields
//! the newsroom uses are typed; the files are owned by the design documents.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::consumer::{CONSUMER_ACTIONS_PATH, ConsumerActions, SHIPPED_ACTIONS};
use crate::desk::hedges::{HEDGE_RULES_PATH, HedgeRules, SHIPPED_HEDGE_RULES};
use crate::desk::templates::{BRIEF_RULES_PATH, BriefRules, SHIPPED_BRIEF_RULES};
use crate::error::{Error, Result};
use crate::evidence::{EVIDENCE_RULES_PATH, EvidenceRules, SHIPPED_EVIDENCE_RULES};
use crate::export::SiteInputs;
use crate::relevance::{NewsRelevance, RELEVANCE_PATH, SHIPPED_RULE};
use station_contracts::owasp_guidance::{
    OWASP_GUIDANCE_PATH, OwaspGuidance, SHIPPED_OWASP_GUIDANCE,
};

pub const REGISTRY_PATH: &str = "intelligence/source-registry.json";
pub const IMPACT_POLICY_PATH: &str = "intelligence/impact-policy.json";
pub const PROVENANCE_POLICY_PATH: &str = "intelligence/provenance-policy.json";
pub const RUNTIME_PROFILE_PATH: &str = "config/runtime-profile.json";

#[derive(Debug, Clone, Deserialize)]
pub struct Attribution {
    pub display_name: String,
    pub spoken_name: String,
    pub publisher_group: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub id: String,
    #[serde(default)]
    pub role: String,
    /// The parser that reads the source's bodies (registry `adapter`).
    #[serde(default)]
    pub adapter: String,
    #[serde(default)]
    pub poll_minutes: u64,
    #[serde(default)]
    pub live_enabled: bool,
    pub attribution: Attribution,
}

#[derive(Debug, Clone, Deserialize)]
struct RegistryFile {
    sources: Vec<Source>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImpactPolicy {
    pub version: String,
    pub public_severe_labels_enabled: bool,
    pub media_allowed_in_classifier: bool,
    /// Dimension -> effect -> severity grade.
    pub effect_classes: BTreeMap<String, BTreeMap<String, String>>,
    /// The dimensions whose effects can grade severity.
    pub consequence_dimensions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProvenancePolicy {
    pub version: String,
    pub max_display_credits: usize,
    /// How derived statements are attributed ("PacketWeather CICM").
    pub derived_attribution: String,
    pub authority_domains: BTreeMap<String, Vec<String>>,
    pub public_export_allowlist: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RetentionDays {
    /// Rejected spool files are kept this long for diagnosis.
    pub raw_spool_max: i64,
    pub normalized_observations_target: i64,
    pub publication_ledger_target: i64,
    /// The station's daily aggregates (history pages) are kept this long.
    pub daily_aggregates_target: i64,
}

#[derive(Debug, Clone, Deserialize)]
struct Budgets {
    retention_days: RetentionDays,
}

#[derive(Debug, Clone, Deserialize)]
struct RuntimeProfile {
    budgets: Budgets,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub sources: BTreeMap<String, Source>,
    pub impact: ImpactPolicy,
    pub provenance: ProvenancePolicy,
    pub retention: RetentionDays,
    /// Station name and asset credits for the public site; empty unless
    /// read by `load`.
    pub site: SiteInputs,
    /// The cybersecurity relevance gate for news headlines.
    pub relevance: NewsRelevance,
    /// The reviewed consumer-advisory categories and actions.
    pub consumer: ConsumerActions,
    /// Per-kind evidence freshness and source rules.
    pub evidence: EvidenceRules,
    /// The reviewed news brief templates.
    pub briefs: BriefRules,
    /// The reviewed negation and hedge cues for news briefs.
    pub hedges: HedgeRules,
    /// The reviewed OWASP guidance snapshot for vulnerability actions.
    pub owasp: OwaspGuidance,
}

impl Config {
    /// Load from the directory that holds `config/`, `intelligence/`,
    /// `assets/` and `production/`.
    pub fn load(root: &Path) -> Result<Self> {
        let read = |rel: &str| -> Result<String> {
            fs::read_to_string(root.join(rel))
                .map_err(|e| Error::Invalid(format!("{}: {e}", root.join(rel).display())))
        };
        let mut cfg = Self::from_json(
            &read(REGISTRY_PATH)?,
            &read(IMPACT_POLICY_PATH)?,
            &read(PROVENANCE_POLICY_PATH)?,
            &read(RUNTIME_PROFILE_PATH)?,
        )?;
        cfg.site = SiteInputs::load(root)?;
        cfg.relevance = NewsRelevance::from_json(&read(RELEVANCE_PATH)?)?;
        cfg.consumer = ConsumerActions::from_json(&read(CONSUMER_ACTIONS_PATH)?)?;
        cfg.evidence = EvidenceRules::from_json(&read(EVIDENCE_RULES_PATH)?)?;
        cfg.briefs = BriefRules::from_json(&read(BRIEF_RULES_PATH)?)?;
        cfg.hedges = HedgeRules::from_json(&read(HEDGE_RULES_PATH)?)?;
        cfg.owasp = owasp(&read(OWASP_GUIDANCE_PATH)?)?;
        Ok(cfg)
    }

    pub fn from_json(
        registry: &str,
        impact: &str,
        provenance: &str,
        runtime_profile: &str,
    ) -> Result<Self> {
        let registry: RegistryFile = serde_json::from_str(registry)?;
        let impact: ImpactPolicy = serde_json::from_str(impact)?;
        let provenance: ProvenancePolicy = serde_json::from_str(provenance)?;
        let profile: RuntimeProfile = serde_json::from_str(runtime_profile)?;
        if impact.media_allowed_in_classifier {
            // The classifier has no media input at all; a policy asking for
            // one cannot be honoured, so refuse to run rather than ignore it.
            return Err(Error::Invalid(
                "impact policy sets media_allowed_in_classifier; this ruleset has no media input"
                    .into(),
            ));
        }
        if provenance.max_display_credits == 0 {
            return Err(Error::Invalid(
                "max_display_credits must be at least 1".into(),
            ));
        }
        let mut sources = BTreeMap::new();
        for s in registry.sources {
            if s.id.is_empty() || sources.insert(s.id.clone(), s).is_some() {
                return Err(Error::Invalid(
                    "registry has an empty or duplicate source id".into(),
                ));
            }
        }
        Ok(Config {
            sources,
            impact,
            provenance,
            retention: profile.budgets.retention_days,
            site: SiteInputs::default(),
            relevance: NewsRelevance::from_json(SHIPPED_RULE)?,
            consumer: ConsumerActions::from_json(SHIPPED_ACTIONS)?,
            evidence: EvidenceRules::from_json(SHIPPED_EVIDENCE_RULES)?,
            briefs: BriefRules::from_json(SHIPPED_BRIEF_RULES)?,
            hedges: HedgeRules::from_json(SHIPPED_HEDGE_RULES)?,
            owasp: owasp(SHIPPED_OWASP_GUIDANCE)?,
        })
    }

    pub fn source(&self, id: &str) -> Option<&Source> {
        self.sources.get(id)
    }

    /// Position of `source_id` in the policy's authority list for `domain`;
    /// unlisted sources rank after every listed one.
    pub fn authority_rank(&self, domain: &str, source_id: &str) -> usize {
        self.provenance
            .authority_domains
            .get(domain)
            .and_then(|list| list.iter().position(|s| s == source_id))
            .unwrap_or(usize::MAX)
    }

    /// Identifies the policies and ruleset a publication was derived under.
    pub fn policy_version(&self) -> String {
        format!(
            "cicm-{}+provenance-{}+{}+owasp-{}",
            self.impact.version,
            self.provenance.version,
            crate::rules::RULESET_VERSION,
            self.owasp.library_id
        )
    }
}

fn owasp(text: &str) -> Result<OwaspGuidance> {
    OwaspGuidance::from_json(text)
        .map_err(|e| Error::Invalid(format!("{OWASP_GUIDANCE_PATH}: {e}")))
}
