//! The aired-items index: a narrow, read-only projection of playout's
//! as-aired log for the newsroom (02:77, 02:185: a correction names what
//! actually aired). Playout owns `aired/` and replaces `aired/items.json`
//! by rename after each live page that drew publication items; the newsroom
//! may read it and nothing else of playout's state.
//!
//! Keys are the item ids pages carry in `evidence_ids` (`cve:<CVE>`,
//! `patch:<advisory>`, `advisory:<id>`, `incident:<id>`, ...), so only the
//! items a template actually drew are recorded.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::scene::{AiredPage, AiredVariant};

/// Relative to the state directory.
pub const AIRED_INDEX_PATH: &str = "aired/items.json";
pub const AIRED_INDEX_VERSION: u32 = 1;
/// Most items kept; the oldest airings are dropped first.
pub const AIRED_INDEX_MAX: usize = 2048;

/// The last publication revision an item aired in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiredItem {
    pub publication_id: String,
    pub publication_revision: u64,
    /// When the page carrying it left the air.
    pub aired_unix: i64,
}

/// What a correction can say about the statement it corrects having aired.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AiredStatus {
    /// Last aired in this revision, at this time.
    Aired(AiredItem),
    /// Playout's index has no airing of the item.
    NotYetAired,
    /// The index could not be read, or the item kind is not one pages
    /// carry; also every correction issued before the index existed.
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiredIndex {
    pub version: u32,
    pub items: BTreeMap<String, AiredItem>,
}

impl Default for AiredIndex {
    fn default() -> Self {
        AiredIndex {
            version: AIRED_INDEX_VERSION,
            items: BTreeMap::new(),
        }
    }
}

impl AiredIndex {
    /// Note the items a page drew. Only live pages of a publication count:
    /// a fallback page carries no publication statement. Returns whether
    /// anything changed.
    pub fn record(&mut self, page: &AiredPage) -> bool {
        let (AiredVariant::Live, Some(id), Some(revision)) = (
            page.variant,
            page.publication_id.as_ref(),
            page.publication_revision,
        ) else {
            return false;
        };
        let aired = AiredItem {
            publication_id: id.clone(),
            publication_revision: revision,
            aired_unix: page.end_unix,
        };
        let mut changed = false;
        for item in &page.evidence_ids {
            if self.items.get(item) != Some(&aired) {
                self.items.insert(item.clone(), aired.clone());
                changed = true;
            }
        }
        if self.items.len() > AIRED_INDEX_MAX {
            let mut by_age: Vec<(i64, String)> = self
                .items
                .iter()
                .map(|(k, v)| (v.aired_unix, k.clone()))
                .collect();
            by_age.sort();
            for (_, k) in by_age.into_iter().take(self.items.len() - AIRED_INDEX_MAX) {
                self.items.remove(&k);
            }
        }
        changed
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let index: AiredIndex =
            serde_json::from_str(text).map_err(|e| format!("{AIRED_INDEX_PATH}: {e}"))?;
        if index.version != AIRED_INDEX_VERSION {
            return Err(format!(
                "{AIRED_INDEX_PATH}: unsupported version {}",
                index.version
            ));
        }
        Ok(index)
    }
}
