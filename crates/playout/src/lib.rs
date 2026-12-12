//! The running order: turns the flavor contract into the cues of one
//! block, a pass of the rundown in the design's order.
//!
//! A block lasts what its content needs (docs/08 "Content sets the
//! pace"): the product compiler gives each scene its frames, and the next
//! block starts when one ends. The station numbers blocks consecutively
//! and keeps its place in a programme ledger, not by wall-clock
//! arithmetic. Everything here is a pure function of the design, the block
//! index and its start.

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

/// One slot of the order. A cue is paced (its scene lasts what its pages
/// need) unless `held` fixes its frames: the pages of a scene already on
/// air, or the fallback variant that must air on the live variant's frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cue {
    pub slot_index: usize,
    pub product_id: String,
    pub template: String,
    pub feature_mode: Option<FeatureMode>,
    pub fallback: Fallback,
    /// The design's length of the slot (`duration_seconds`) in frames: how
    /// much local guidance the slot carries when it has no data.
    pub nominal_frames: u64,
    /// Half-open frame range, relative to the block start, the scene must
    /// fill exactly; `None` for a paced scene.
    pub held: Option<(u64, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rundown {
    pub block_index: u64,
    /// UTC start of the block, seconds since the Unix epoch.
    pub block_start_unix: u64,
    pub timebase: Timebase,
    pub cues: Vec<Cue>,
}

impl Rundown {
    /// Hold the first `spans.len()` cues to the given frame ranges (each
    /// starting where the one before ends); the rest stay paced.
    #[must_use]
    pub fn hold(mut self, spans: &[(u64, u64)]) -> Self {
        for (cue, span) in self.cues.iter_mut().zip(spans) {
            cue.held = Some(*span);
        }
        self
    }
}

/// The feature shown in a block. Rotation depends only on the block index, so
/// it survives restarts without stored history. Skipping modes that have no
/// eligible data is the product compiler's job, not the order's.
#[must_use]
pub fn feature_mode(design: &Design, block_index: u64) -> FeatureMode {
    let rotation = &design.flavor.feature_rotation;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The remainder is smaller than the rotation length, which is a usize"
    )]
    FeatureMode::named(&rotation[(block_index % rotation.len() as u64) as usize])
}

/// The cues of block `block_index`, starting at `block_start_unix`, every
/// one paced. The design must already be validated.
#[must_use]
pub fn compile_block(design: &Design, block_index: u64, block_start_unix: u64) -> Rundown {
    let timebase = Timebase::of(design);
    let fps = u64::from(timebase.fps);
    let cues = design
        .flavor
        .slots
        .iter()
        .enumerate()
        .map(|(slot_index, slot)| {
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
                nominal_frames: u64::from(slot.duration_seconds) * fps,
                held: None,
            }
        })
        .collect();
    Rundown {
        block_index,
        block_start_unix,
        timebase,
        cues,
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
    fn a_block_is_the_design_order_every_cue_paced() {
        let design = design();
        let rundown = compile_block(&design, 7, 4_200);
        let order: Vec<&str> = rundown.cues.iter().map(|c| c.product_id.as_str()).collect();
        assert_eq!(
            order,
            [
                "station-id",
                "conditions",
                "radar",
                "vulnerabilities",
                "patch",
                "consumer",
                "news",
                "feature",
                "up-next",
                "briefing",
                "continuity"
            ]
        );
        assert!(rundown.cues.iter().all(|c| c.held.is_none()));
        // Security on the 8s keeps its place and its design length as the
        // floor of its parts.
        let briefing = &rundown.cues[9];
        assert_eq!(briefing.nominal_frames, 90 * 30);
        assert_eq!(rundown.block_start_unix, 4_200);
    }

    #[test]
    fn holding_fixes_the_first_cues_and_leaves_the_rest_paced() {
        let design = design();
        let rundown = compile_block(&design, 3, 0).hold(&[(0, 240), (240, 1_800)]);
        assert_eq!(rundown.cues[0].held, Some((0, 240)));
        assert_eq!(rundown.cues[1].held, Some((240, 1_800)));
        assert!(rundown.cues[2..].iter().all(|c| c.held.is_none()));
    }

    #[test]
    fn compilation_is_deterministic() {
        let design = design();
        assert_eq!(
            compile_block(&design, 123_456, 9),
            compile_block(&design, 123_456, 9)
        );
    }

    #[test]
    fn every_feature_mode_airs_once_in_six_blocks() {
        // Six modes for six consecutive blocks (docs/08 "History feature").
        let design = design();
        let six: Vec<_> = (0..6).map(|b| feature_mode(&design, b)).collect();
        assert_eq!(
            six,
            [
                FeatureMode::Product("media".into()),
                FeatureMode::Product("trends".into()),
                FeatureMode::History,
                FeatureMode::Product("regional".into()),
                FeatureMode::Product("education".into()),
                FeatureMode::Strategic,
            ]
        );
        assert_eq!(feature_mode(&design, 6 * 1000 + 2), FeatureMode::History);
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
    fn validation_reports_a_slot_the_catalog_disagrees_with() {
        let mut design = design();
        design.flavor.slots[3].duration_seconds += 1;
        let problems = design.validate().unwrap_err();
        assert!(
            problems.iter().any(|p| p.contains("catalog says")),
            "{problems:?}"
        );
    }
}
