//! Up next: what comes after the up-next slot, in the order it airs.

use station_contracts::scene::{PageBody, UpNextEntry};
use station_playout::Cue;

use crate::{Compiler, Draft};

impl Compiler<'_> {
    /// What Up next calls a cue: the feature slot by the mode it airs, for
    /// this block or the next; the station ID by the station's name, as
    /// its page is titled.
    pub(crate) fn cue_title(&self, cue: &Cue, next_block: bool) -> String {
        match (cue.product_id.as_str(), next_block) {
            ("feature", true) => self
                .next_listing
                .clone()
                .unwrap_or_else(|| self.title(&cue.product_id)),
            ("feature", false) => self.feature.as_ref().map_or_else(
                || self.title(&cue.product_id),
                |mode| self.feature_title(mode),
            ),
            ("station-id", _) => self.station.name.clone(),
            _ => self.title(&cue.product_id),
        }
    }

    /// Every slot after `cue` to the end of the block, then every slot of
    /// the next block but its own Up next, in the order they air and
    /// without clock times, since each lasts what its content needs
    /// (docs/08 "Up next lists everything", "Content sets the pace");
    /// tiling continues the rows onto a second page when one does not hold
    /// them.
    pub(crate) fn up_next(&self, cue: &Cue) -> Draft {
        let later = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.slot_index > cue.slot_index)
            .map(|c| self.cue_title(c, false));
        let next_block = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.product_id != cue.product_id)
            .map(|c| self.cue_title(c, true));
        let entries = later
            .chain(next_block)
            .map(|title| UpNextEntry { title })
            .collect();
        Draft::local(self.title(&cue.product_id), PageBody::UpNext { entries })
    }
}
