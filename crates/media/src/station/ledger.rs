//! The programme ledger (`playout/programme.json`): the block on air, the
//! programme frame and Unix second it started at, and its scenes' frames.
//! Blocks last what their content needs (docs/08 "Content sets the pace"),
//! so a restarted station finds its place here, not by dividing the clock.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub(super) const LEDGER_PATH: &str = "playout/programme.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Ledger {
    pub block_index: u64,
    /// Programme frame of the block's first frame.
    pub start_frame: u64,
    /// Unix second of the block's first frame.
    pub start_unix: u64,
    /// Each scene's half-open frame range from the block's start, in air
    /// order, as the plan on air has them.
    pub scenes: Vec<(u64, u64)>,
}

impl Ledger {
    pub fn frames(&self) -> u64 {
        self.scenes.last().map_or(0, |s| s.1)
    }

    /// The ledger in `state`. `None` when there is none (the station's
    /// first start) or it cannot be read, which is logged with its cause.
    pub fn read(state: &Path) -> Option<Self> {
        let path = state.join(LEDGER_PATH);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
            Err(err) => {
                eprintln!(
                    "station: programme ledger {} unreadable ({err}); starting a new block",
                    path.display()
                );
                return None;
            }
        };
        serde_json::from_slice(&bytes)
            .inspect_err(|err| {
                eprintln!(
                    "station: programme ledger {} is not a ledger ({err}); starting a new block",
                    path.display()
                );
            })
            .ok()
    }

    /// Write the ledger to a temporary name and rename it into place.
    pub fn write(&self, state: &Path) -> std::io::Result<()> {
        let path = state.join(LEDGER_PATH);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec(self).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(&tmp, &path)
    }
}

/// Where a run that starts at `now_unix` begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Opening {
    pub block_index: u64,
    /// Programme frame and Unix second of the block's first frame.
    pub start_frame: u64,
    pub start_unix: u64,
    /// Scenes already on air when the run resumes inside a block: they
    /// keep their frames, so the scene on air resumes where it was.
    pub held: Vec<(u64, u64)>,
    /// Programme frame of the run's first tick.
    pub first_frame: u64,
}

/// The run's start at programme frame `now_frame` (Unix time times `fps`):
/// inside the ledger's block when that time falls in it, resuming the
/// scene on air at the frame the clock has reached, with every scene up to
/// it held; otherwise the next block (block 0 without a ledger) starting
/// now, labelled with the second it starts in. A clock that went back
/// before the ledger's block starts the next block too, so block indices
/// only grow.
pub(super) fn start(ledger: Option<&Ledger>, now_frame: u64, fps: u64) -> Opening {
    let fresh = |block_index| Opening {
        block_index,
        start_frame: now_frame,
        start_unix: now_frame / fps.max(1),
        held: Vec::new(),
        first_frame: now_frame,
    };
    let Some(ledger) = ledger else {
        return fresh(0);
    };
    let Some(offset) = now_frame
        .checked_sub(ledger.start_unix * fps)
        .filter(|f| *f < ledger.frames())
    else {
        return fresh(ledger.block_index + 1);
    };
    let held = ledger
        .scenes
        .iter()
        .copied()
        .take_while(|(start, _)| *start <= offset)
        .collect();
    Opening {
        block_index: ledger.block_index,
        start_frame: ledger.start_frame,
        start_unix: ledger.start_unix,
        held,
        first_frame: ledger.start_frame + offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ledger() -> Ledger {
        Ledger {
            block_index: 41,
            start_frame: 9_000_000,
            start_unix: 300_000,
            scenes: vec![(0, 240), (240, 1_800), (1_800, 3_600), (3_600, 21_000)],
        }
    }

    #[test]
    fn a_restart_inside_the_block_resumes_the_scene_on_air_where_it_was() {
        // 100 s into the block: frame 3,000, inside the third scene.
        let start = start(Some(&ledger()), 300_100 * 30, 30);
        assert_eq!(start.block_index, 41);
        assert_eq!((start.start_frame, start.start_unix), (9_000_000, 300_000));
        assert_eq!(start.held, [(0, 240), (240, 1_800), (1_800, 3_600)]);
        assert_eq!(start.first_frame, 9_003_000);
    }

    #[test]
    fn a_restart_after_the_block_or_before_it_starts_the_next_block_now() {
        // The block is 700 s long; 700 s in, it has ended.
        let after = start(Some(&ledger()), 300_700 * 30, 30);
        assert_eq!(after.block_index, 42);
        assert_eq!(
            (after.start_unix, after.start_frame),
            (300_700, 300_700 * 30)
        );
        assert_eq!(after.held, []);
        assert_eq!(after.first_frame, after.start_frame);
        // A clock stepped back before the block: the next block, not an
        // earlier index.
        assert_eq!(start(Some(&ledger()), 299_000 * 30, 30).block_index, 42);
        // The first start of all.
        let first = start(None, 300_000 * 30 + 7, 30);
        // Started mid-second: the block starts on that frame, labelled with
        // the second it is in.
        assert_eq!((first.block_index, first.first_frame), (0, 9_000_007));
        assert_eq!((first.start_frame, first.start_unix), (9_000_007, 300_000));
    }

    #[test]
    fn the_ledger_round_trips_through_its_file() {
        let state = std::env::temp_dir().join(format!("ledger-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        assert_eq!(Ledger::read(&state), None);
        ledger().write(&state).unwrap();
        assert_eq!(Ledger::read(&state), Some(ledger()));
        std::fs::write(state.join(LEDGER_PATH), b"{").unwrap();
        assert_eq!(
            Ledger::read(&state),
            None,
            "unreadable: logged, a new block"
        );
        let _ = std::fs::remove_dir_all(&state);
    }
}
