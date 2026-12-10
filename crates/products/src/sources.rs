//! Which registered sources feed which product, and the source-status page
//! a product shows when it has nothing current (04 "Product binding":
//! source-status is the explicit missing/unknown fallback).
//!
//! The list comes from the registry (`intelligence/source-registry.json`)
//! through the reviewed role mapping (`production/source-products.json`),
//! never from the publication: a source the publication does not mention
//! is listed as not yet reported, never left out, and a disabled source is
//! listed as disabled whatever the publication says.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use station_contracts::publication::{Freshness, SourceHealth};
use station_contracts::scene::{PageBody, SourceRow, SourceState};

use crate::limits::LIMITS;
use crate::sourced::Credits;
use crate::station::{LoadError, read_json};
use crate::{Compiler, Draft};

pub const SOURCE_REGISTRY_PATH: &str = "intelligence/source-registry.json";
pub const SOURCE_PRODUCTS_PATH: &str = "production/source-products.json";
const CATALOG_PATH: &str = "production/products.json";

#[derive(Debug, Deserialize)]
struct RegistryFile {
    sources: Vec<RegistrySource>,
}

#[derive(Debug, Deserialize)]
struct RegistrySource {
    id: String,
    role: String,
    live_enabled: bool,
    attribution: RegistryAttribution,
}

#[derive(Debug, Deserialize)]
struct RegistryAttribution {
    display_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MappingFile {
    #[expect(
        dead_code,
        reason = "The mapping file must still supply schema_version under deny_unknown_fields"
    )]
    schema_version: u32,
    #[expect(
        dead_code,
        reason = "The mapping file must still supply status under deny_unknown_fields"
    )]
    status: String,
    roles: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    products: Vec<CatalogProduct>,
}

#[derive(Debug, Deserialize)]
struct CatalogProduct {
    id: String,
}

/// One registered source and the products it feeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredSource {
    pub id: String,
    pub display_name: String,
    pub enabled: bool,
    pub products: Vec<String>,
}

/// Every registered source, in registry order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceDirectory {
    pub sources: Vec<RegisteredSource>,
}

impl SourceDirectory {
    /// Load the registry and the role mapping. Every registry role must be
    /// mapped and every mapped product must be in the catalog, so a source
    /// can never drop off a status page unnoticed.
    pub fn load(root: &Path) -> Result<Self, LoadError> {
        let registry: RegistryFile = read_json(root, SOURCE_REGISTRY_PATH)?;
        let mapping: MappingFile = read_json(root, SOURCE_PRODUCTS_PATH)?;
        let catalog: CatalogFile = read_json(root, CATALOG_PATH)?;
        let invalid = |why: String| LoadError::Invalid(root.join(SOURCE_PRODUCTS_PATH), why);
        for products in mapping.roles.values() {
            if let Some(unknown) = products
                .iter()
                .find(|id| !catalog.products.iter().any(|p| &p.id == *id))
            {
                return Err(invalid(format!("`{unknown}` is not a catalog product")));
            }
        }
        let mut sources = Vec::with_capacity(registry.sources.len());
        for source in registry.sources {
            let products = mapping
                .roles
                .get(&source.role)
                .ok_or_else(|| invalid(format!("registry role `{}` is not mapped", source.role)))?;
            sources.push(RegisteredSource {
                id: source.id,
                display_name: source.attribution.display_name,
                enabled: source.live_enabled,
                products: products.clone(),
            });
        }
        Ok(Self { sources })
    }

    /// The rows of `product_id`'s source-status page: every source mapped
    /// to it, with what the publication's health view says, if anything.
    #[must_use]
    pub fn rows(&self, product_id: &str, health: &[SourceHealth]) -> Vec<SourceRow> {
        self.sources
            .iter()
            .filter(|s| s.products.iter().any(|p| p == product_id))
            .map(|source| {
                let reported = health.iter().find(|h| h.source_id == source.id);
                SourceRow {
                    source_id: source.id.clone(),
                    display_name: source.display_name.clone(),
                    state: state(source.enabled, reported),
                    last_success_unix: reported.and_then(|h| h.last_success_unix),
                }
            })
            .collect()
    }
}

impl Compiler<'_> {
    /// `product_id`'s source-status pages: every source that feeds it, a
    /// fixed number per page, as of the publication when there is one,
    /// starting at a page that moves with the block.
    pub(crate) fn source_status(&self, product_id: &str, title: &str) -> Vec<Draft> {
        let health = self
            .live
            .map_or(&[][..], |p| p.views.source_health.as_slice());
        let rows = self.station.sources.rows(product_id, health);
        let credits = Credits {
            as_of: self.live.map(|p| p.created_unix),
            ..Credits::default()
        };
        let page = |chunk: &[SourceRow]| {
            Draft::sourced(
                title,
                PageBody::SourceStatus {
                    product_title: title.to_string(),
                    sources: chunk.to_vec(),
                },
                credits.clone(),
            )
        };
        if rows.is_empty() {
            return vec![page(&[])];
        }
        // Pages the slot has no time for rotate to later blocks (04 "Scene
        // grammar"), so every source is listed over successive blocks.
        let mut pages: Vec<Draft> = rows.chunks(LIMITS.source_rows).map(page).collect();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The remainder is smaller than the page count, which is a usize"
        )]
        let shift = (self.rundown.block_index % pages.len() as u64) as usize;
        pages.rotate_left(shift);
        pages
    }
}

/// The publication's health entry is what the newsroom observed on its own
/// run, so it decides the state when there is one (`Freshness::Disabled`
/// when the newsroom has the source disabled). Without an entry the local
/// registry decides: disabled, or enabled and not yet reported. A source
/// that is unavailable now but succeeded before has old data: stale.
fn state(enabled: bool, reported: Option<&SourceHealth>) -> SourceState {
    match reported {
        None if enabled => SourceState::NotYetReported,
        None => SourceState::Disabled,
        Some(h) => match (h.freshness, h.last_success_unix) {
            (Freshness::Current, _) => SourceState::Ok,
            (Freshness::Stale, _) | (Freshness::Unavailable, Some(_)) => SourceState::Stale,
            (Freshness::Unavailable, None) => SourceState::NotYetReported,
            (Freshness::Disabled, _) => SourceState::Disabled,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn health(id: &str, freshness: Freshness, last: Option<i64>) -> SourceHealth {
        SourceHealth {
            source_id: id.into(),
            display_name: format!("Reported name of {id}"),
            freshness,
            last_success_unix: last,
        }
    }

    #[test]
    fn every_registry_source_feeds_some_product_and_lists_with_its_state() {
        let directory = SourceDirectory::load(&root()).unwrap();
        // The design's 48 sources, plus each marked station addition
        // (docs/08 "Unmonitored audiences").
        let registry: serde_json::Value = read_json(&root(), SOURCE_REGISTRY_PATH).unwrap();
        let additions = registry["sources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s.get("station_addition").is_some())
            .count();
        assert_eq!(directory.sources.len(), 48 + additions);
        // RIPEstat alone is kept off every status page (docs/08).
        let unlisted: Vec<&str> = directory
            .sources
            .iter()
            .filter(|s| s.products.is_empty())
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(unlisted, ["ripe"]);
        let radar = directory.rows("radar", &[]);
        assert!(radar.iter().any(|r| r.source_id == "ioda"));
        assert!(radar.iter().all(|r| r.source_id != "ripe"));

        let mut enabled = directory.clone();
        for source in &mut enabled.sources {
            source.enabled = source.id != "epss";
        }
        let rows = enabled.rows(
            "vulnerabilities",
            &[
                health("kev", Freshness::Current, Some(10)),
                health("nvd", Freshness::Stale, Some(5)),
                health("epss", Freshness::Current, Some(10)),
            ],
        );
        let find = |id: &str| rows.iter().find(|r| r.source_id == id).unwrap();
        assert_eq!(find("kev").state, SourceState::Ok);
        assert_eq!(find("kev").last_success_unix, Some(10));
        assert_eq!(find("nvd").state, SourceState::Stale);
        // The newsroom's own report wins over the local registry.
        assert_eq!(find("epss").state, SourceState::Ok);
        let rows = enabled.rows(
            "vulnerabilities",
            &[health("kev", Freshness::Disabled, None)],
        );
        assert_eq!(
            rows.iter().find(|r| r.source_id == "kev").unwrap().state,
            SourceState::Disabled
        );
        // Absent from the publication: listed, not yet reported.
        assert_eq!(find("cve").state, SourceState::NotYetReported);
        // Names come from the registry, not the publication.
        assert_eq!(find("kev").display_name, "CISA");
        // Only the product's own sources.
        assert!(rows.iter().all(|r| r.source_id != "bleeping"));
    }

    #[test]
    fn shipped_registry_lists_every_source_as_disabled() {
        let directory = SourceDirectory::load(&root()).unwrap();
        let rows = directory.rows("media", &[]);
        assert!(rows.len() >= 18, "{rows:?}");
        assert!(rows.iter().all(|r| r.state == SourceState::Disabled));
    }
}
