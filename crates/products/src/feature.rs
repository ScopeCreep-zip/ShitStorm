//! The rotating feature (04 §5: "Feature rotation deterministic by eligible
//! product and history"). The clock's mode for the block
//! (`station_playout::feature_mode`) is only where the search starts: the
//! slot airs the eligible mode that aired least recently, ties going to the
//! clock order from that start. A mode is eligible when it has content of
//! its own to show (education always does). With no history this is the
//! clock's mode when eligible, else the next eligible one.

use station_contracts::STRATEGIC_MODE;
use station_playout::FeatureMode;

use crate::rotation::AiredHistory;
use crate::{Audience, Built, Compiler};

/// The history key a mode airs under: the product the slot shows, or the
/// slot itself for the strategic outlook, which keeps the slot's id.
fn history_key(mode: &FeatureMode) -> &str {
    match mode {
        FeatureMode::Product(id) => id,
        FeatureMode::Strategic => "feature",
    }
}

impl Compiler<'_> {
    pub(crate) fn feature_title(&self, mode: &FeatureMode) -> String {
        match mode {
            FeatureMode::Product(id) => self.title(id),
            FeatureMode::Strategic => "Strategic outlook".to_string(),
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
        }
    }

    fn eligible_mode(&self, mode: &FeatureMode) -> bool {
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
        }
    }

    fn pick_feature(&self, block_index: u64, history: &AiredHistory) -> FeatureMode {
        let rotation = &self.design.flavor.feature_rotation;
        let mode_of = |name: &String| {
            if name == STRATEGIC_MODE {
                FeatureMode::Strategic
            } else {
                FeatureMode::Product(name.clone())
            }
        };
        let clock = station_playout::feature_mode(self.design, block_index);
        let start = rotation
            .iter()
            .position(|name| mode_of(name) == clock)
            .unwrap_or(0);
        rotation[start..]
            .iter()
            .chain(&rotation[..start])
            .map(mode_of)
            .enumerate()
            .filter(|(_, mode)| self.eligible_mode(mode))
            .min_by_key(|(order, mode)| {
                (
                    history
                        .product_last_aired(history_key(mode))
                        .unwrap_or(i64::MIN),
                    *order,
                )
            })
            .map_or(clock, |(_, mode)| mode)
    }

    /// Choose this block's feature and the one the next block will air if
    /// nothing changes, for the up-next listing.
    pub(crate) fn choose_features(&mut self) {
        if !self.rundown.cues.iter().any(|c| c.product_id == "feature") {
            return;
        }
        let block = self.rundown.block_index;
        let this = self.pick_feature(block, self.history);
        let mut after = self.history.clone();
        after.record_product(
            history_key(&this),
            self.rundown.block_start_unix.cast_signed(),
        );
        self.next_feature = Some(self.pick_feature(block + 1, &after));
        self.feature = Some(this);
    }
}
