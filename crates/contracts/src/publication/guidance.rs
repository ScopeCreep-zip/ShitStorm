//! Dated authoritative guidance behind a patch item and the action-urgency
//! output (03 "Preparedness contract").

use serde::{Deserialize, Serialize};

use super::Scope;

/// Whether a recommendation binds anyone (03 "Preparedness contract").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Obligation {
    Recommendation,
    Policy,
    Requirement,
    Unknown,
}

/// The station's grade of how soon guidance asks for action (impact-vector
/// `preparedness[].urgency`), read from the issuer's own timeline: never a
/// weather input (docs/08 "Action urgency").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Urgency {
    Routine,
    Accelerated,
    Immediate,
}

/// A dated recommendation record behind a patch item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recommendation {
    /// Registry display name of the issuing source.
    pub issuer: String,
    /// The issuer's advisory or catalog identifier.
    pub reference: String,
    pub published_unix: Option<i64>,
    /// Who the action is addressed to, when the issuer's role defines it.
    pub affected_population: Option<String>,
    pub action: Option<String>,
    /// The station's short reviewed sentence for `action` (kept whole),
    /// shown on screen in its place; built from the record's fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// What `action` asks, upper case, at most two screen lines of 32
    /// characters once its issuer leads it ("APPLY VENDOR MITIGATIONS OR
    /// STOP USING THE PRODUCT"), from the reviewed table of the issuer's
    /// own phrasings; `None` when the action is none of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_action: Option<String>,
    /// `YYYY-MM-DD`.
    pub deadline: Option<String>,
    pub obligation: Obligation,
    /// The station's grade of the issuer's timeline; `None` is unknown.
    #[serde(default)]
    pub urgency: Option<Urgency>,
    /// The station audiences the record applies to, from the reviewed
    /// vendor table; empty when it binds a population no audience is.
    #[serde(default)]
    pub audiences: Vec<Scope>,
    /// The issuer's earlier revision this record replaces.
    pub supersedes: Option<String>,
    /// After this instant the record no longer supports a current
    /// recommendation: its evidence ages out of the newsroom's validity rule.
    #[serde(default)]
    pub valid_until_unix: Option<i64>,
}
