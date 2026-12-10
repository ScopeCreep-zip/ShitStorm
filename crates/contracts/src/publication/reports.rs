//! Provider statements said beside a current condition.

use serde::{Deserialize, Serialize};

/// A provider's own statement about an incident that establishes no harm
/// (degraded performance, or no component status): "Cloudflare reports
/// SSL Certificate Provisioning Delays".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderReport {
    /// Registry display name of the provider.
    pub provider: String,
    /// The provider's incident title.
    pub statement: String,
    pub credit_ids: Vec<String>,
}
