//! Up next: what comes after the up-next slot, in the order it airs.

use station_contracts::scene::{BlockPlan, PageBody, UpNextEntry};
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
    /// the next block but its own Up next, in the order they air (docs/08
    /// "Up next lists everything"). Each row names its block and slot; its
    /// start time is the station's to fill, since scenes not yet compiled
    /// last what their content needs (docs/08 "Up next times"). Tiling
    /// continues the rows onto a second page when one does not hold them.
    pub(crate) fn up_next(&self, cue: &Cue) -> Draft {
        let block = self.rundown.block_index;
        let row = |c: &Cue, next_block: bool| UpNextEntry {
            title: self.cue_title(c, next_block),
            block_index: block + u64::from(next_block),
            slot_index: c.slot_index,
            starts_unix: None,
        };
        let later = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.slot_index > cue.slot_index)
            .map(|c| row(c, false));
        let next_block = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.product_id != cue.product_id)
            .map(|c| row(c, true));
        let entries = later.chain(next_block).collect();
        Draft::local(self.title(&cue.product_id), PageBody::UpNext { entries })
    }
}

/// The Unix second the scene of `slot_index` in `plan` starts airing, as
/// the as-aired log records it (the block's start plus the whole seconds
/// of frames before it): its first page that is not a full-screen
/// bulletin, since a bulletin placed at the scene's head delays the
/// programme the row names. `None` when the plan has no such scene.
#[must_use]
pub fn scene_starts_unix(plan: &BlockPlan, slot_index: usize, fps: u64) -> Option<i64> {
    let scene = plan.scenes.iter().find(|s| s.slot_index == slot_index)?;
    let first = scene
        .pages
        .iter()
        .find(|p| !matches!(p.body, PageBody::Bulletin { .. }))?;
    let seconds = first.start_frame / fps.max(1);
    Some((plan.block_start_unix + seconds).cast_signed())
}

/// Fill the start of every Up next row of `plan` with `starts` (block
/// index, slot index); returns the rows left without one, as (block, slot,
/// title), for the caller to log.
pub fn time_up_next(
    plan: &mut BlockPlan,
    starts: impl Fn(u64, usize) -> Option<i64>,
) -> Vec<(u64, usize, String)> {
    let mut unknown = Vec::new();
    for page in plan.scenes.iter_mut().flat_map(|s| &mut s.pages) {
        let PageBody::UpNext { entries } = &mut page.body else {
            continue;
        };
        for entry in entries {
            entry.starts_unix = starts(entry.block_index, entry.slot_index);
            if entry.starts_unix.is_none() {
                unknown.push((entry.block_index, entry.slot_index, entry.title.clone()));
            }
        }
    }
    unknown
}
