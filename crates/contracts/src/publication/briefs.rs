//! News desk briefs and consumer advisory pages: views whose text lives in
//! `Publication::claims`, bound by claim id.

use serde::{Deserialize, Serialize};

use super::Scope;

/// A news desk brief (product-page schema `brief`): one item per page. The
/// headline and body are station claims in `Publication::claims`: either
/// built from structured evidence about a CVE the reporting names, with an
/// attributed "reporting on it" claim credited to the publishers, or an
/// attributed low-risk template over the matched topic and a recognised
/// entity. Never the publisher's sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsBrief {
    pub brief_id: String,
    pub headline_claim_id: String,
    /// At most eight.
    pub body_claim_ids: Vec<String>,
    pub scope: Scope,
    pub basis: BriefBasis,
    pub cve_ids: Vec<String>,
    /// Newest report time in the cluster.
    pub published_unix: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BriefBasis {
    /// The headline rests on structured evidence (KEV, CVE record).
    Structured,
    /// An attributed low-risk report built from a reviewed template.
    AttributedReport,
}

/// A consumer advisory page (product-page schema `advisory`): an advisory
/// from `Views::advisories` whose issuer and product match a reviewed
/// consumer category, with the reviewed action. The title claim names the
/// issuer and category; it never states exploitation or exact remediation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumerAdvisory {
    pub advisory_id: String,
    pub title_claim_id: String,
    pub body_claim_ids: Vec<String>,
    pub action_claim_ids: Vec<String>,
}
