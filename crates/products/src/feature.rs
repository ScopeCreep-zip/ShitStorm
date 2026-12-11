//! The rotating feature (04 §5: "Feature rotation deterministic by eligible
//! product and history"). The clock's mode for the block
//! (`station_playout::feature_mode`) is only where the search starts: the
//! slot airs the eligible mode that aired least recently, ties going to the
//! clock order from that start. A mode is eligible when it has content of
//! its own to show (education always does). With no history this is the
//! clock's mode when eligible, else the next eligible one.

use station_contracts::HISTORY_MODE;
use station_contracts::publication::Period;
use station_playout::FeatureMode;

use crate::history::{choose_period, period_key};
use crate::rotation::AiredHistory;
use crate::{Audience, Built, Compiler};

/// The history key a mode airs under: the product the slot shows, the slot
/// itself for the strategic outlook, and the history mode's own key for
/// the history pages (`rotation::product_key`), which air as `trends`.
fn history_key(mode: &FeatureMode) -> &str {
    match mode {
        FeatureMode::Product(id) => id,
        FeatureMode::Strategic => "feature",
        FeatureMode::History => HISTORY_MODE,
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

    /// What Up next calls a mode: its title, and for the history pages the
    /// period they will show ("History: past month").
    pub(crate) fn feature_listing(&self, mode: &FeatureMode, period: Option<Period>) -> String {
        match (mode, period) {
            (FeatureMode::History, Some(period)) => format!("History: past {}", period.noun()),
            (FeatureMode::History, None) => "History".to_string(),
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
            FeatureMode::History => Built::Data(self.history()),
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
            FeatureMode::History => self.history().is_some(),
        }
    }

    fn pick_feature(&self, block_index: u64, history: &AiredHistory) -> FeatureMode {
        let rotation = &self.design.flavor.feature_rotation;
        let clock = station_playout::feature_mode(self.design, block_index);
        let start = rotation
            .iter()
            .position(|name| FeatureMode::named(name) == clock)
            .unwrap_or(0);
        rotation[start..]
            .iter()
            .chain(&rotation[..start])
            .map(|name| FeatureMode::named(name))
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

    /// The history period a history airing under `history` shows.
    fn period_under(&self, history: &AiredHistory) -> Option<Period> {
        let view = self.live?.views.history.as_ref()?;
        choose_period(view, history).map(|p| p.period)
    }

    /// Choose this block's feature and the one the next block will air if
    /// nothing changes, with the period a history airing next would show,
    /// for the up-next listing.
    pub(crate) fn choose_features(&mut self) {
        if !self.rundown.cues.iter().any(|c| c.product_id == "feature") {
            return;
        }
        let block = self.rundown.block_index;
        let this = self.pick_feature(block, self.history);
        let mut after = self.history.clone();
        let at = self.rundown.block_start_unix.cast_signed();
        after.record_product(history_key(&this), at);
        if this == FeatureMode::History
            && let Some(period) = self.period_under(self.history)
        {
            after.record(&period_key(period), at);
        }
        let next = self.pick_feature(block + 1, &after);
        self.next_period = (next == FeatureMode::History)
            .then(|| self.period_under(&after))
            .flatten();
        self.next_feature = Some(next);
        self.feature = Some(this);
    }
}
