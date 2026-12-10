//! Master clock arithmetic. Every instant is computed from an integer frame
//! index; nothing is accumulated, so nothing drifts.

use std::time::Duration;

use station_playout::Timebase;

/// A frame's place in the programming clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub block_index: u64,
    pub frame_in_block: u64,
}

/// Maps the engine's tick counter (frames since this process started) to
/// block positions, absolute sample indices and monotonic deadlines.
#[derive(Debug, Clone)]
pub struct MasterClock {
    timebase: Timebase,
    frames_per_block: u64,
    /// Absolute frame number (since the Unix epoch) of `anchor_tick`.
    anchor_frame: u64,
    anchor_tick: u64,
}

impl MasterClock {
    pub fn new(timebase: Timebase, frames_per_block: u64, start: Position) -> Self {
        assert!(
            timebase.fps > 0 && frames_per_block > 0,
            "clock needs a positive rate and block length"
        );
        assert!(
            start.frame_in_block < frames_per_block,
            "start frame is outside the block"
        );
        Self {
            timebase,
            frames_per_block,
            anchor_frame: start.block_index * frames_per_block + start.frame_in_block,
            anchor_tick: 0,
        }
    }

    pub fn timebase(&self) -> Timebase {
        self.timebase
    }

    pub fn frames_per_block(&self) -> u64 {
        self.frames_per_block
    }

    /// Frames since the Unix epoch at `tick`.
    pub fn absolute_frame(&self, tick: u64) -> u64 {
        self.anchor_frame + (tick - self.anchor_tick)
    }

    pub fn position(&self, tick: u64) -> Position {
        let frame = self.absolute_frame(tick);
        Position {
            block_index: frame / self.frames_per_block,
            frame_in_block: frame % self.frames_per_block,
        }
    }

    /// Absolute index of the first audio sample that accompanies `tick`.
    pub fn first_sample(&self, tick: u64) -> u64 {
        self.absolute_frame(tick) * self.timebase.samples_per_frame()
    }

    /// Offset of the tick's deadline from the start of the run, on the
    /// monotonic clock: floor(tick * 1e9 / fps) ns.
    pub fn deadline(&self, tick: u64) -> Duration {
        Duration::from_nanos(self.timebase.frame_pts_ns(tick))
    }

    /// Re-anchor the programme position from `tick` onwards without touching
    /// the media timeline (deadlines keep counting from the same start).
    pub fn reanchor(&mut self, tick: u64, position: Position) {
        self.anchor_tick = tick;
        self.anchor_frame = position.block_index * self.frames_per_block + position.frame_in_block;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TB: Timebase = Timebase {
        fps: 30,
        sample_rate: 48_000,
    };

    #[test]
    fn deadlines_do_not_drift_over_72_hours() {
        let clock = MasterClock::new(
            TB,
            18_000,
            Position {
                block_index: 0,
                frame_in_block: 0,
            },
        );
        let frames_72h = 72 * 3600 * 30u64;
        // Whole seconds land exactly, at every second for 72 hours.
        for second in (0..=72 * 3600u64).step_by(1) {
            assert_eq!(clock.deadline(second * 30), Duration::from_secs(second));
        }
        assert_eq!(clock.deadline(frames_72h), Duration::from_secs(72 * 3600));
        // Every deadline is within 1 ns of the exact rational value and the
        // spacing never deviates from 33 333 333 or 33 333 334 ns.
        let mut previous = clock.deadline(frames_72h - 100_000);
        for tick in frames_72h - 99_999..=frames_72h {
            let deadline = clock.deadline(tick);
            let step = deadline.checked_sub(previous).unwrap().as_nanos();
            assert!(
                step == 33_333_333 || step == 33_333_334,
                "step {step} at {tick}"
            );
            let exact_num = u128::from(tick) * 1_000_000_000;
            assert_eq!(deadline.as_nanos(), exact_num / 30);
            previous = deadline;
        }
        // Summing rounded periods instead would be 8.6 ms short by now; the
        // indexed form is not.
        let accumulated = u128::from(frames_72h) * 33_333_333;
        assert!(clock.deadline(frames_72h).as_nanos() - accumulated > 2_000_000);
    }

    #[test]
    fn audio_and_video_meet_at_every_frame() {
        let clock = MasterClock::new(
            TB,
            18_000,
            Position {
                block_index: 2_972_000,
                frame_in_block: 17_990,
            },
        );
        for tick in [0u64, 1, 9, 10, 11, 7_776_000] {
            let sample = clock.first_sample(tick);
            assert_eq!(sample, clock.absolute_frame(tick) * 1600);
            assert_eq!(
                TB.sample_pts_ns(sample),
                TB.frame_pts_ns(clock.absolute_frame(tick))
            );
        }
        // Consecutive frames are exactly 1600 samples apart, across a rollover.
        for tick in 0..30 {
            assert_eq!(
                clock.first_sample(tick + 1) - clock.first_sample(tick),
                1600
            );
        }
    }

    #[test]
    fn block_rolls_over_at_the_boundary() {
        let clock = MasterClock::new(
            TB,
            18_000,
            Position {
                block_index: 41,
                frame_in_block: 17_998,
            },
        );
        assert_eq!(
            clock.position(0),
            Position {
                block_index: 41,
                frame_in_block: 17_998
            }
        );
        assert_eq!(
            clock.position(1),
            Position {
                block_index: 41,
                frame_in_block: 17_999
            }
        );
        assert_eq!(
            clock.position(2),
            Position {
                block_index: 42,
                frame_in_block: 0
            }
        );
        assert_eq!(
            clock.position(2 + 18_000),
            Position {
                block_index: 43,
                frame_in_block: 0
            }
        );
        assert_eq!(
            clock.position(2 + 18_000 * 432 - 1),
            Position {
                block_index: 473,
                frame_in_block: 17_999
            }
        );
    }

    #[test]
    fn reanchor_moves_the_programme_but_not_the_media_timeline() {
        let mut clock = MasterClock::new(
            TB,
            18_000,
            Position {
                block_index: 5,
                frame_in_block: 17_999,
            },
        );
        let deadline_before = clock.deadline(100);
        clock.reanchor(
            1,
            Position {
                block_index: 6,
                frame_in_block: 90,
            },
        );
        assert_eq!(
            clock.position(1),
            Position {
                block_index: 6,
                frame_in_block: 90
            }
        );
        assert_eq!(
            clock.position(2),
            Position {
                block_index: 6,
                frame_in_block: 91
            }
        );
        assert_eq!(clock.deadline(100), deadline_before);
    }
}
