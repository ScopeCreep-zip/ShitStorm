//! `contracts/impact-vector.schema.json`: the typed shape of one vector.
//! EffectEntry entries are kept as raw JSON so results carry them exactly as
//! given; they are checked through [`EffectEntry`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vector {
    pub version: u32,
    pub event_id: String,
    pub scope: String,
    pub region_id: Option<String>,
    pub as_of: String,
    pub conflicts: Conflicts,
    pub predicates: Predicates,
    pub dimensions: Dimensions,
    pub qualified_exposure: Qualified,
    pub practical_feasibility: Qualified,
    pub preparedness: Vec<Preparedness>,
    pub strategic: Vec<Strategy>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Conflicts {
    pub conditions: bool,
    pub outlook: bool,
    pub preparedness: bool,
    pub strategic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Predicate {
    pub evidence_ids: Vec<String>,
    pub known_at: String,
    pub valid_until: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Predicates {
    pub coverage_complete: Option<Predicate>,
    pub review_no_broad_harm: Option<Predicate>,
    pub observed_harm: Option<Predicate>,
    pub recovery: Option<Predicate>,
    pub research: Option<Predicate>,
    pub credible_hazard: Option<Predicate>,
    pub confirmed_activity: Option<Predicate>,
    pub official_warning: Option<Predicate>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Phases {
    pub potential: Vec<Value>,
    pub realized: Vec<Value>,
}

/// The ten dimensions, in the schema's order (results list effects in it).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Dimensions {
    pub technical_harm: Phases,
    pub direct_reach: Phases,
    pub indirect_reach: Phases,
    pub human_consequences: Phases,
    pub functional_criticality: Phases,
    pub physical_consequences: Phases,
    pub economic_consequences: Phases,
    pub strategic_consequences: Phases,
    pub propagation: Phases,
    pub persistence: Phases,
}

impl Dimensions {
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Phases)> {
        [
            ("technical_harm", &self.technical_harm),
            ("direct_reach", &self.direct_reach),
            ("indirect_reach", &self.indirect_reach),
            ("human_consequences", &self.human_consequences),
            ("functional_criticality", &self.functional_criticality),
            ("physical_consequences", &self.physical_consequences),
            ("economic_consequences", &self.economic_consequences),
            ("strategic_consequences", &self.strategic_consequences),
            ("propagation", &self.propagation),
            ("persistence", &self.persistence),
        ]
        .into_iter()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Qualified {
    pub value: String,
    pub evidence_ids: Vec<String>,
    pub known_at: String,
    pub valid_until: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preparedness {
    pub claim_id: String,
    pub issuer_id: String,
    pub scope: String,
    pub action: String,
    pub obligation: String,
    pub urgency: String,
    pub deadline: Option<String>,
    pub known_at: String,
    pub valid_until: String,
    pub evidence_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Strategy {
    pub claim_id: String,
    pub significance: String,
    pub phase: String,
    pub scope: String,
    pub evidence_ids: Vec<String>,
    pub known_at: String,
    pub valid_until: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EffectEntry {
    #[serde(rename = "claim_id")]
    _claim_id: String,
    pub evidence_ids: Vec<String>,
    pub known_at: String,
    pub valid_from: String,
    pub valid_until: String,
    pub confidence: String,
    #[serde(rename = "basis")]
    _basis: String,
    #[serde(rename = "description")]
    _description: String,
    pub quantity: Value,
    pub effect: String,
}

/// The interval fields every timed record shares.
pub(super) struct Window<'a> {
    pub evidence_ids: &'a [String],
    pub known_at: &'a str,
    pub valid_from: Option<&'a str>,
    pub valid_until: &'a str,
}

impl Predicate {
    pub(super) fn window(&self) -> Window<'_> {
        Window {
            evidence_ids: &self.evidence_ids,
            known_at: &self.known_at,
            valid_from: None,
            valid_until: &self.valid_until,
        }
    }
}

impl Qualified {
    pub(super) fn window(&self) -> Window<'_> {
        Window {
            evidence_ids: &self.evidence_ids,
            known_at: &self.known_at,
            valid_from: None,
            valid_until: &self.valid_until,
        }
    }
}

impl Preparedness {
    pub(super) fn window(&self) -> Window<'_> {
        Window {
            evidence_ids: &self.evidence_ids,
            known_at: &self.known_at,
            valid_from: None,
            valid_until: &self.valid_until,
        }
    }
}

impl Strategy {
    pub(super) fn window(&self) -> Window<'_> {
        Window {
            evidence_ids: &self.evidence_ids,
            known_at: &self.known_at,
            valid_from: None,
            valid_until: &self.valid_until,
        }
    }
}

impl EffectEntry {
    pub(super) fn window(&self) -> Window<'_> {
        Window {
            evidence_ids: &self.evidence_ids,
            known_at: &self.known_at,
            valid_from: Some(&self.valid_from),
            valid_until: &self.valid_until,
        }
    }
}
