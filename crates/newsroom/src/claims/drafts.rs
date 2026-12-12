//! Station-written claims drafted during derivation, and finding a claim by
//! the item key view items name it by.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{ClaimKind, ClaimRecord};

/// A station-written claim built during derivation (a brief's headline or
/// reporting claim, a consumer advisory page's title or action): its text
/// and credits are final; its id comes from the claim store's rule.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ClaimDraft {
    /// The claim's item key, which view items name it by.
    pub key: String,
    /// The item whose lineage (evidence ids, interval) the claim rests on.
    pub lineage_key: String,
    pub predicate: &'static str,
    pub text: String,
    pub value: Value,
    pub credit_ids: Vec<String>,
    /// `Local` for a reviewed station statement with no observation behind
    /// it (OWASP guidance); `External` for one resting on its lineage.
    pub kind: ClaimKind,
}

/// The first claim recorded for each item key: an item's own claim comes
/// before its contested-field claims.
pub fn ids_by_key(claims: &[ClaimRecord]) -> BTreeMap<&str, &ClaimRecord> {
    let mut out = BTreeMap::new();
    for c in claims {
        out.entry(c.item_key.as_str()).or_insert(c);
    }
    out
}
