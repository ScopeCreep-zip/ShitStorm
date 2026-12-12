//! Typed view of `production/layouts.json`: the canonical 1920x1080
//! geometry, palette, type roles, the eleven composition layers, the
//! per-product recipes and the motion rules (04 "Graphics composition",
//! 04:137).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::Fallback;

pub const LAYOUTS_PATH: &str = "production/layouts.json";

/// `[x, y, width, height]` in frame pixels.
pub type Region = [i32; 4];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layouts {
    pub version: u32,
    pub canvas: [u32; 2],
    pub regions: BTreeMap<String, Region>,
    pub palette: BTreeMap<String, String>,
    pub type_sizes: TypeSizes,
    pub rules: Rules,
    pub templates: BTreeMap<String, LayoutTemplate>,
    pub layers: Vec<LayerSpec>,
    pub semantic_styles: BTreeMap<String, BTreeMap<String, SemanticStyle>>,
    pub motion: Motion,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypeSizes {
    pub headline: u32,
    pub condition: u32,
    pub secondary: u32,
    pub body: u32,
    pub ticker: u32,
    pub metadata: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub minimum_page_seconds: u32,
    pub transition_frames: u32,
    pub source_credits_max: u32,
    pub source_credits_lines: u32,
    pub shadow_offset_px: [i32; 2],
    pub bevel_px: u32,
    pub gradient_bands: u32,
    pub image_filter: String,
    pub pagination: String,
    pub warning: String,
    pub font: String,
    /// Product ID (or `briefing_intro`) to its own minimum page seconds.
    pub minimum_page_exceptions: BTreeMap<String, u32>,
    pub title_safe_px: [i32; 2],
    pub caption_guard_samples: u32,
    pub minimum_credit_lines: u32,
    pub row_height: u32,
    pub row_gap: u32,
    pub line_height_multiplier: f64,
    pub body_reading_wpm: u32,
    pub asset_approval_required: bool,
    pub development_sprites_only: bool,
    pub source_credits: String,
    pub transition: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutTemplate {
    pub template_id: String,
    pub mode: String,
    pub items_per_page: u32,
    pub required_fields: Vec<String>,
    pub regions: Vec<String>,
    pub development_icon: String,
    /// Visual reference frames (`references/visual/`) the template follows.
    pub reference_ids: Vec<String>,
    pub fallback: Fallback,
    pub recipe: Recipe,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub kind: String,
    pub title: String,
    pub fields: Vec<String>,
    pub composition: String,
    /// `cut` or `wipe`; the key into `Motion`.
    pub motion: String,
    #[serde(default)]
    pub routes: BTreeMap<String, String>,
    #[serde(default)]
    pub title_override: BTreeMap<String, String>,
    #[serde(default)]
    pub phase_seconds: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerSpec {
    pub z: u32,
    pub id: String,
    pub lifetime: String,
    pub region: String,
    pub operations: Vec<String>,
    pub persists: bool,
    #[serde(default)]
    pub enabled_only_for_sidebar_template: bool,
    #[serde(default)]
    pub replaces_content_and_symbols: bool,
    #[serde(default)]
    pub never_covers_credits_captions_clock: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticStyle {
    pub label: String,
    pub production_asset_id: String,
    pub development_asset_id: String,
    pub requires_calibrated_severe: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub cut: Cut,
    pub wipe: Wipe,
    pub dissolve: Restricted,
    pub slide: Restricted,
    pub ticker: Ticker,
    pub clock: Clock,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    pub frames: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wipe {
    pub frames: u32,
    pub close: [u32; 2],
    pub swap_at: u32,
    pub open: [u32; 2],
    pub geometry: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restricted {
    pub frames: u32,
    pub allowed: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ticker {
    pub pixels_per_second: u32,
    pub direction: String,
    pub gap_px: u32,
    pub rule: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub refresh_frames: u32,
    pub timezone: String,
    pub format: String,
}

/// The key of the briefing intro's minimum in `minimum_page_exceptions`.
pub const BRIEFING_INTRO: &str = "briefing_intro";

impl Layouts {
    /// Minimum seconds a page of `product_id` stays on screen (04:43:
    /// 10 s, the ident 8 s).
    #[must_use]
    pub fn minimum_page_seconds(&self, product_id: &str) -> u32 {
        self.rules
            .minimum_page_exceptions
            .get(product_id)
            .copied()
            .unwrap_or(self.rules.minimum_page_seconds)
    }

    /// Frames of the transition that opens a page of `product_id`.
    #[must_use]
    pub fn transition_frames(&self, product_id: &str) -> u32 {
        match self
            .templates
            .get(product_id)
            .map(|t| t.recipe.motion.as_str())
        {
            Some("wipe") => self.motion.wipe.frames,
            _ => self.motion.cut.frames,
        }
    }
}
