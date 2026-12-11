//! The programming clock: turns the flavor contract into a frame- and
//! sample-indexed rundown for one ten-minute block.
//!
//! Everything here is a pure function of the design and a block index, so a
//! restarted station recomputes exactly where it should be without replaying
//! earlier scenes. Blocks are counted from the Unix epoch, which is aligned to
//! the hour, so block boundaries fall on :00, :10, :20 and so on in UTC.

use serde::Serialize;
use station_contracts::{Design, Fallback, HISTORY_MODE, STRATEGIC_MODE};

const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// Frame and sample rates shared by video and audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Timebase {
    pub fps: u32,
    pub sample_rate: u32,
}

impl Timebase {
    #[must_use]
    pub fn of(design: &Design) -> Self {
        Self {
            fps: design.flavor.fps,
            sample_rate: design.transmission.sample_rate,
        }
    }

    #[must_use]
    pub fn samples_per_frame(self) -> u64 {
        u64::from(self.sample_rate / self.fps)
    }

    /// Presentation time of a frame, computed from its index so rounding never
    /// accumulates.
    #[must_use]
    pub fn frame_pts_ns(self, frame: u64) -> u64 {
        wrapping_pts_ns(frame, self.fps)
    }

    #[must_use]
    pub fn sample_pts_ns(self, sample: u64) -> u64 {
        wrapping_pts_ns(sample, self.sample_rate)
    }
}

fn wrapping_pts_ns(index: u64, rate: u32) -> u64 {
    let nanos = u128::from(index) * u128::from(NANOS_PER_SECOND) / u128::from(rate);
    u64::try_from(nanos % (u128::from(u64::MAX) + 1)).expect("reduced to a 64-bit timestamp")
}

/// What the feature slot shows in a given block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureMode {
    Product(String),
    Strategic,
    /// The history pages of `trends` (docs/08 "History feature").
    History,
}

impl FeatureMode {
    /// The mode a `feature_rotation` entry names.
    #[must_use]
    pub fn named(name: &str) -> Self {
        match name {
            STRATEGIC_MODE => Self::Strategic,
            HISTORY_MODE => Self::History,
            product => Self::Product(product.to_string()),
        }
    }
}

/// One scheduled slot. Frame and sample ranges are half-open and relative to
/// the start of the block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cue {
    pub slot_index: usize,
    pub product_id: String,
    pub template: String,
    pub feature_mode: Option<FeatureMode>,
    pub fallback: Fallback,
    pub start_frame: u64,
    pub end_frame: u64,
    pub start_sample: u64,
    pub end_sample: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rundown {
    pub block_index: u64,
    /// UTC start of the block, seconds since the Unix epoch.
    pub block_start_unix: u64,
    pub timebase: Timebase,
    pub frames: u64,
    pub samples: u64,
    pub cues: Vec<Cue>,
}

/// Where the station should be at a given wall-clock instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Position {
    pub block_index: u64,
    pub slot_index: usize,
    pub frame_in_block: u64,
}

#[must_use]
pub fn block_index_at(design: &Design, unix_seconds: u64) -> u64 {
    unix_seconds / u64::from(design.flavor.block_seconds)
}

/// The feature shown in a block. Rotation depends only on the block index, so
/// it survives restarts without stored history. Skipping modes that have no
/// eligible data is the product compiler's job, not the clock's.
#[must_use]
pub fn feature_mode(design: &Design, block_index: u64) -> FeatureMode {
    let rotation = &design.flavor.feature_rotation;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The remainder is smaller than the rotation length, which is a usize"
    )]
    FeatureMode::named(&rotation[(block_index % rotation.len() as u64) as usize])
}

/// Compile the rundown for one block. The design must already be validated.
#[must_use]
pub fn compile_block(design: &Design, block_index: u64) -> Rundown {
    let timebase = Timebase::of(design);
    let fps = u64::from(timebase.fps);
    let samples_per_frame = timebase.samples_per_frame();

    let cues = design
        .flavor
        .slots
        .iter()
        .enumerate()
        .map(|(slot_index, slot)| {
            let start_frame = u64::from(slot.start_second) * fps;
            let end_frame = start_frame + u64::from(slot.duration_seconds) * fps;
            let product = design
                .product(&slot.product_id)
                .expect("validated design: every slot names a catalog product");
            Cue {
                slot_index,
                product_id: slot.product_id.clone(),
                template: product.template.clone(),
                feature_mode: (slot.product_id == "feature")
                    .then(|| feature_mode(design, block_index)),
                fallback: slot.fallback,
                start_frame,
                end_frame,
                start_sample: start_frame * samples_per_frame,
                end_sample: end_frame * samples_per_frame,
            }
        })
        .collect();

    let frames = u64::from(design.flavor.block_seconds) * fps;
    Rundown {
        block_index,
        block_start_unix: block_index * u64::from(design.flavor.block_seconds),
        timebase,
        frames,
        samples: frames * samples_per_frame,
        cues,
    }
}

/// Locate the block, slot and frame for a wall-clock instant. Used at start-up
/// and after a crash to resume at the current phase of the clock.
#[must_use]
pub fn locate(design: &Design, unix_seconds: u64, subsec_nanos: u32) -> Position {
    let block_seconds = u64::from(design.flavor.block_seconds);
    let fps = u64::from(design.flavor.fps);
    let second_in_block = unix_seconds % block_seconds;
    let frame_in_block = second_in_block * fps + u64::from(subsec_nanos) * fps / NANOS_PER_SECOND;
    let slot_index = design
        .flavor
        .slots
        .iter()
        .rposition(|slot| u64::from(slot.start_second) <= second_in_block)
        .expect("validated design: the first slot starts at zero");
    Position {
        block_index: unix_seconds / block_seconds,
        slot_index,
        frame_in_block,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn design() -> Design {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let design = Design::load(&root).expect("contracts load");
        design.validate().expect("contracts are consistent");
        design
    }

    #[test]
    fn block_fills_exactly_with_no_gap_or_overlap() {
        let design = design();
        let rundown = compile_block(&design, 0);
        assert_eq!(rundown.frames, 18_000);
        assert_eq!(rundown.samples, 28_800_000);
        assert_eq!(rundown.cues.len(), 11);
        let mut cursor = 0;
        for cue in &rundown.cues {
            assert_eq!(cue.start_frame, cursor, "{}", cue.product_id);
            assert_eq!(
                cue.end_sample - cue.start_sample,
                (cue.end_frame - cue.start_frame) * 1600
            );
            cursor = cue.end_frame;
        }
        assert_eq!(cursor, rundown.frames);
    }

    #[test]
    fn briefing_starts_on_the_eights() {
        let design = design();
        let rundown = compile_block(&design, 7);
        let briefing = rundown
            .cues
            .iter()
            .find(|c| c.product_id == "briefing")
            .unwrap();
        assert_eq!(briefing.start_frame, 14_400);
        // Block 7 starts at 01:10:00 UTC; the briefing is at 01:18:00.
        assert_eq!(rundown.block_start_unix, 4_200);
        let at_briefing = locate(&design, 4_200 + 480, 0);
        assert_eq!(rundown.cues[at_briefing.slot_index].product_id, "briefing");
        assert_eq!(at_briefing.frame_in_block, 14_400);
    }

    #[test]
    fn compilation_is_deterministic() {
        let design = design();
        assert_eq!(
            compile_block(&design, 123_456),
            compile_block(&design, 123_456)
        );
    }

    #[test]
    fn every_feature_mode_airs_once_an_hour_at_the_same_minute() {
        // Six modes for the six blocks of an hour (docs/08 "History
        // feature"); block 0 starts on the hour.
        let design = design();
        let hour: Vec<_> = (0..6).map(|b| feature_mode(&design, b)).collect();
        assert_eq!(
            hour,
            [
                FeatureMode::Product("media".into()),
                FeatureMode::Product("trends".into()),
                FeatureMode::History,
                FeatureMode::Product("regional".into()),
                FeatureMode::Product("education".into()),
                FeatureMode::Strategic,
            ]
        );
        // An hour later, at :20, the history turn again.
        let block = block_index_at(&design, 3600 * 1000 + 20 * 60);
        assert_eq!(feature_mode(&design, block), FeatureMode::History);
    }

    #[test]
    fn locate_resumes_mid_slot_and_at_boundaries() {
        let design = design();
        // 59.5 s into a block is still current conditions, frame 1785.
        let position = locate(&design, 600 * 10 + 59, 500_000_000);
        assert_eq!(position.block_index, 10);
        assert_eq!(position.slot_index, 1);
        assert_eq!(position.frame_in_block, 1785);
        // The last frame of a block belongs to the final slot.
        let last = locate(&design, 600 * 11 - 1, 999_999_999);
        assert_eq!(last.slot_index, 10);
        assert_eq!(last.frame_in_block, 17_999);
        // The next instant is frame zero of the next block.
        let next = locate(&design, 600 * 11, 0);
        assert_eq!(
            (next.block_index, next.slot_index, next.frame_in_block),
            (11, 0, 0)
        );
    }

    #[test]
    fn timestamps_do_not_drift() {
        let timebase = Timebase {
            fps: 30,
            sample_rate: 48_000,
        };
        assert_eq!(timebase.frame_pts_ns(1), 33_333_333);
        assert_eq!(timebase.frame_pts_ns(30), 1_000_000_000);
        // 72 hours of frames and samples land on the same instant.
        let frames = 72 * 3600 * 30;
        assert_eq!(timebase.frame_pts_ns(frames), 72 * 3600 * 1_000_000_000);
        assert_eq!(
            timebase.sample_pts_ns(frames * 1600),
            timebase.frame_pts_ns(frames)
        );
    }

    #[test]
    fn validation_reports_a_broken_clock() {
        let mut design = design();
        design.flavor.slots[3].duration_seconds += 1;
        let problems = design.validate().unwrap_err();
        assert!(
            problems.iter().any(|p| p.contains("starts at")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("catalog says")),
            "{problems:?}"
        );
    }
}
