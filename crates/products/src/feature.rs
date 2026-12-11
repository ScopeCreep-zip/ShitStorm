//! The rotating feature (04 §5: "Feature rotation deterministic by eligible
//! product and history"). The slot airs the rotation's mode for the block
//! (`station_playout::feature_mode`, by block index), so every mode keeps
//! its turn in six blocks; a mode with nothing of its own to show airs its
//! catalog fallback in its turn rather than giving the turn to another
//! mode (docs/08 "Fixed feature minutes").

use station_contracts::publication::Period;
use station_playout::FeatureMode;

use crate::history::period_at;
use crate::{Audience, Built, Compiler};

/// The catalog product a mode airs as: the history pages are pages of
/// `trends`, the strategic outlook keeps the slot's own id.
pub(crate) fn aired_product(mode: &FeatureMode) -> &str {
    match mode {
        FeatureMode::Product(id) => id,
        FeatureMode::History => "trends",
        FeatureMode::Strategic => "feature",
    }
}

impl Compiler<'_> {
    pub(crate) fn feature_title(&self, mode: &FeatureMode) -> String {
        match mode {
            FeatureMode::Product(id) => self.title(id),
            FeatureMode::Strategic => "Strategic outlook".to_string(),
            FeatureMode::History => crate::history::HISTORY_TITLE.to_string(),
        }
    }

    /// What Up next calls the feature of `block`: the mode's title, for
    /// the history pages the period they show ("History: past month"), and
    /// for a mode with nothing to show the title of the fallback it airs.
    fn feature_listing(&self, mode: &FeatureMode, block: u64) -> String {
        if !self.eligible_mode(mode, block) {
            return self.fallback_title(aired_product(mode));
        }
        let period = self
            .live
            .and_then(|p| p.views.history.as_ref())
            .and_then(|view| period_at(view, block, self.design))
            .map(|h| h.period);
        match (mode, period) {
            (FeatureMode::History, Some(period)) => history_listing(period),
            _ => self.feature_title(mode),
        }
    }

    /// The mode's own content.
    pub(crate) fn feature_built(&mut self, mode: &FeatureMode, frames: u64) -> Built {
        let title = self.feature_title(mode);
        match mode {
            FeatureMode::Product(id) => match id.as_str() {
                "media" => Built::Data(self.media(&title)),
                "trends" => Built::Data(self.trend(&title)),
                "regional" => Built::Data(self.radar(&title, true)),
                "education" => Built::Local(self.tips(&title, Audience::Education, frames)),
                _ => Built::Data(None),
            },
            FeatureMode::Strategic => Built::Data(self.strategic(&title)),
            FeatureMode::History => Built::Data(self.history(self.rundown.block_index)),
        }
    }

    /// Whether `mode` has content of its own in `block`.
    fn eligible_mode(&self, mode: &FeatureMode, block: u64) -> bool {
        let title = self.feature_title(mode);
        match mode {
            FeatureMode::Product(id) => match id.as_str() {
                "media" => self.media(&title).is_some(),
                "trends" => self.trend(&title).is_some(),
                "regional" => self.radar(&title, true).is_some(),
                "education" => !self.station.tips.is_empty(),
                _ => false,
            },
            FeatureMode::Strategic => self.strategic(&title).is_some(),
            FeatureMode::History => self.history(block).is_some(),
        }
    }

    /// Set this block's feature, and what Up next lists for the next
    /// block's, by the same rules its compile will use.
    pub(crate) fn choose_features(&mut self) {
        if !self.rundown.cues.iter().any(|c| c.product_id == "feature") {
            return;
        }
        let block = self.rundown.block_index;
        let next = station_playout::feature_mode(self.design, block + 1);
        self.next_listing = Some(self.feature_listing(&next, block + 1));
        self.feature = Some(station_playout::feature_mode(self.design, block));
    }
}

/// The Up next row of a history airing.
fn history_listing(period: Period) -> String {
    format!("History: past {}", period.noun())
}
