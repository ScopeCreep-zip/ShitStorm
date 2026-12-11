//! Typed views of the station's design contracts and the cross-contract checks
//! that must hold before anything is compiled into a rundown.
//!
//! The JSON files are owned by the design documents in `docs/`; this crate only
//! reads them. Unknown fields are rejected so a contract cannot drift silently.

pub mod aired;
pub mod extension;
pub mod layouts;
pub mod locator;
pub mod lookups;
pub mod media;
pub mod observation;
pub mod on_air;
pub mod owasp_guidance;
pub mod publication;
pub mod scene;
pub mod sentence;
pub mod spool_file;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PRODUCTS_PATH: &str = "production/products.json";
pub const FLAVORS_PATH: &str = "production/flavors.json";
pub const TRANSMISSION_PATH: &str = "production/transmission-profile.json";

/// The feature-rotation entry that is a mode of the feature slot rather than a
/// product of its own (see `design/PacketWeather-v0.21/04-production.md`, 04:106).
pub const STRATEGIC_MODE: &str = "strategic";

/// The station's history feature mode (docs/08 "History feature"): the
/// history pages of `trends` on a turn of their own, like the strategic
/// outlook a mode of the feature slot rather than a product.
pub const HISTORY_MODE: &str = "history";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fallback {
    /// Local station identity; needs no data.
    Continuity,
    /// Explicit "data unavailable / unknown" scene.
    SourceStatus,
    /// Approved evergreen guidance.
    Evergreen,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvenanceContract {
    pub required_for_external_or_derived_claims: bool,
    pub publication_revision_shared_with_narration: bool,
    pub fallback: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    pub id: String,
    pub title: String,
    pub input: String,
    pub template: String,
    pub asset_group: String,
    pub duration_seconds: u32,
    pub fallback: Fallback,
    pub views: Vec<String>,
    pub payload_type: String,
    /// JSON pointer into `contracts/product-page.schema.json`.
    pub payload_schema: String,
    /// Recipe id in `production/layouts.json`.
    pub layout_id: String,
    pub development_icon: String,
    pub provenance_contract: ProvenanceContract,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductCatalog {
    pub schema_version: u32,
    pub status: String,
    pub products: Vec<Product>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub product_id: String,
    pub start_second: u32,
    pub duration_seconds: u32,
    pub fallback: Fallback,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flavor {
    pub schema_version: u32,
    pub fps: u32,
    pub block_seconds: u32,
    pub block_start_minutes: Vec<u32>,
    pub slots: Vec<Slot>,
    /// The rotation's mode names in clock order. A station addition is an
    /// object naming its docs/08 decision (`{"mode": "history",
    /// "station_addition": "..."}`), so the package verifier, which
    /// asserts the design's five modes, can leave it out.
    #[serde(deserialize_with = "rotation_modes")]
    pub feature_rotation: Vec<String>,
    pub briefing_parts_seconds: Vec<u32>,
    #[serde(default)]
    pub feature_mode_note: Option<String>,
}

/// A feature-rotation entry: the design's bare mode name, or a station
/// addition with the decision that records it.
#[derive(Deserialize)]
#[serde(untagged)]
enum RotationEntry {
    Design(String),
    Station(StationMode),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StationMode {
    mode: String,
    /// Required, so an addition without its docs/08 decision fails to load.
    #[serde(rename = "station_addition")]
    _decision: String,
}

fn rotation_modes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let entries = Vec::<RotationEntry>::deserialize(d)?;
    Ok(entries
        .into_iter()
        .map(|e| match e {
            RotationEntry::Design(mode) | RotationEntry::Station(StationMode { mode, .. }) => mode,
        })
        .collect())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransmissionProfile {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub sample_rate: u32,
    pub channels: u32,
    pub video_codec: String,
    pub profile: String,
    pub pixel_format: String,
    pub color_primaries: String,
    pub color_transfer: String,
    pub color_space: String,
    pub color_range: String,
    pub video_bps: u32,
    pub gop_frames: u32,
    pub audio_codec: String,
    pub audio_bps: u32,
    pub master_lufs: f64,
    pub stream_lufs: f64,
    pub stream_max_dbtp: f64,
    pub transport: String,
    pub session_limit_hours: u32,
    pub planned_session_rotation_hours: u32,
    pub safe_margin_percent: u32,
    pub status: String,
}

#[derive(Debug)]
pub enum LoadError {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, serde_json::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(path, err) => write!(f, "{}: {err}", path.display()),
            LoadError::Parse(path, err) => write!(f, "{}: {err}", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

fn load_json<T: for<'de> Deserialize<'de>>(root: &Path, relative: &str) -> Result<T, LoadError> {
    let path = root.join(relative);
    let text = fs::read_to_string(&path).map_err(|e| LoadError::Io(path.clone(), e))?;
    serde_json::from_str(&text).map_err(|e| LoadError::Parse(path, e))
}

/// The contracts playout depends on, loaded together so they can be checked
/// against each other.
#[derive(Debug, Clone)]
pub struct Design {
    pub catalog: ProductCatalog,
    pub flavor: Flavor,
    pub transmission: TransmissionProfile,
    pub layouts: layouts::Layouts,
}

impl Design {
    /// Load the contracts from a repository root. This does not validate them.
    pub fn load(root: &Path) -> Result<Self, LoadError> {
        Ok(Self {
            catalog: load_json(root, PRODUCTS_PATH)?,
            flavor: load_json(root, FLAVORS_PATH)?,
            transmission: load_json(root, TRANSMISSION_PATH)?,
            layouts: load_json(root, layouts::LAYOUTS_PATH)?,
        })
    }

    #[must_use]
    pub fn product(&self, id: &str) -> Option<&Product> {
        self.catalog.products.iter().find(|p| p.id == id)
    }

    /// Problems between the catalog, the clock and `layouts.json`: every
    /// product has a recipe, and the briefing parts are the recipe's phases.
    fn layout_problems(&self) -> Vec<String> {
        let mut problems: Vec<String> = self
            .catalog
            .products
            .iter()
            .filter(|p| !self.layouts.templates.contains_key(&p.id))
            .map(|p| format!("product `{}` has no layout recipe", p.id))
            .collect();
        let phases = self
            .layouts
            .templates
            .get("briefing")
            .map(|t| t.recipe.phase_seconds.as_slice());
        let parts = self.flavor.briefing_parts_seconds.as_slice();
        if phases != Some(parts) {
            problems.push(format!(
                "briefing parts {parts:?} differ from the layout phases {phases:?}"
            ));
        }
        problems
    }

    /// Check every cross-contract invariant and return all violations found.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut problems = self.layout_problems();
        let flavor = &self.flavor;
        let tx = &self.transmission;

        let mut by_id: BTreeMap<&str, &Product> = BTreeMap::new();
        for product in &self.catalog.products {
            if by_id.insert(&product.id, product).is_some() {
                problems.push(format!("duplicate product id `{}`", product.id));
            }
            if product.duration_seconds == 0 {
                problems.push(format!("product `{}` has zero duration", product.id));
            }
            if !product
                .provenance_contract
                .required_for_external_or_derived_claims
            {
                problems.push(format!(
                    "product `{}` does not require provenance",
                    product.id
                ));
            }
        }

        // The clock: contiguous slots that fill the block exactly.
        let mut cursor = 0u32;
        let mut slotted: BTreeSet<&str> = BTreeSet::new();
        for (index, slot) in flavor.slots.iter().enumerate() {
            if slot.start_second != cursor {
                problems.push(format!(
                    "slot {index} (`{}`) starts at {}s, expected {cursor}s",
                    slot.product_id, slot.start_second
                ));
            }
            cursor = slot.start_second.saturating_add(slot.duration_seconds);
            if !slotted.insert(&slot.product_id) {
                problems.push(format!(
                    "product `{}` is scheduled twice in a block",
                    slot.product_id
                ));
            }
            match by_id.get(slot.product_id.as_str()) {
                None => problems.push(format!(
                    "slot {index} names unknown product `{}`",
                    slot.product_id
                )),
                Some(product) => {
                    if product.duration_seconds != slot.duration_seconds {
                        problems.push(format!(
                            "slot `{}` lasts {}s but the catalog says {}s",
                            slot.product_id, slot.duration_seconds, product.duration_seconds
                        ));
                    }
                    if product.fallback != slot.fallback {
                        problems.push(format!(
                            "slot `{}` fallback differs from the catalog",
                            slot.product_id
                        ));
                    }
                }
            }
        }
        if cursor != flavor.block_seconds {
            problems.push(format!(
                "slots cover {cursor}s of a {}s block",
                flavor.block_seconds
            ));
        }

        // Blocks must tile the hour so wall-clock anchors repeat every hour.
        if flavor.block_seconds == 0 || 3600 % flavor.block_seconds != 0 {
            problems.push(format!(
                "block length {}s does not divide an hour",
                flavor.block_seconds
            ));
        } else {
            let expected: Vec<u32> = (0..3600 / flavor.block_seconds)
                .map(|n| n * flavor.block_seconds / 60)
                .collect();
            if !flavor.block_seconds.is_multiple_of(60) || flavor.block_start_minutes != expected {
                problems.push(format!(
                    "block_start_minutes {:?} do not match a {}s block (expected {expected:?})",
                    flavor.block_start_minutes, flavor.block_seconds
                ));
            }
        }

        // Security on the 8s: the briefing begins at minute :x8 of every block.
        match flavor.slots.iter().find(|s| s.product_id == "briefing") {
            None => problems.push("no `briefing` slot in the clock".to_string()),
            Some(slot) => {
                if slot.start_second % 60 != 0 || (slot.start_second / 60) % 10 != 8 {
                    problems.push(format!(
                        "briefing starts {}s into the block, not on an :x8 minute",
                        slot.start_second
                    ));
                }
                let parts: u32 = flavor.briefing_parts_seconds.iter().sum();
                if parts != slot.duration_seconds {
                    problems.push(format!(
                        "briefing parts total {parts}s but the slot lasts {}s",
                        slot.duration_seconds
                    ));
                }
            }
        }

        // Feature rotation entries are catalog products or the strategic or
        // history mode.
        if flavor.feature_rotation.is_empty() {
            problems.push("feature_rotation is empty".to_string());
        }
        if !slotted.contains("feature") {
            problems.push("no `feature` slot in the clock".to_string());
        }
        let mut seen_modes = BTreeSet::new();
        for mode in &flavor.feature_rotation {
            if !seen_modes.insert(mode.as_str()) {
                problems.push(format!("feature mode `{mode}` is listed twice"));
            }
            if mode != STRATEGIC_MODE && mode != HISTORY_MODE && !by_id.contains_key(mode.as_str())
            {
                problems.push(format!("feature mode `{mode}` is not a catalog product"));
            } else if slotted.contains(mode.as_str()) {
                problems.push(format!("feature mode `{mode}` already has its own slot"));
            }
        }

        // Media timing: integer frames and an integer number of samples per frame.
        if tx.fps_den != 1 || tx.fps_num != flavor.fps {
            problems.push(format!(
                "clock runs at {} fps but the transmission profile says {}/{}",
                flavor.fps, tx.fps_num, tx.fps_den
            ));
        }
        if flavor.fps == 0 || !tx.sample_rate.is_multiple_of(flavor.fps.max(1)) {
            problems.push(format!(
                "{} Hz audio is not a whole number of samples per frame at {} fps",
                tx.sample_rate, flavor.fps
            ));
        }
        if flavor.fps != 0 && !tx.gop_frames.is_multiple_of(flavor.fps) {
            problems.push(format!(
                "GOP of {} frames is not a whole number of seconds at {} fps",
                tx.gop_frames, flavor.fps
            ));
        }
        if tx.planned_session_rotation_hours >= tx.session_limit_hours {
            problems.push(
                "planned session rotation is not inside the platform session limit".to_string(),
            );
        }

        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems)
        }
    }
}
