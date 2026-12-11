//! Master clock arithmetic. Every instant is computed from an integer frame
//! index; nothing is accumulated, so nothing drifts.
//!
//! The clock counts programme frames from where the run starts. It knows
//! nothing of programme blocks: they last what their content needs, and
//! the station maps frames to blocks (docs/08 "Content sets the pace").

use std::time::Duration;

use station_playout::Timebase;

/// Maps the engine's tick counter (frames since this process started) to
/// programme frames, absolute sample indices and monotonic deadlines.
#[derive(Debug, Clone)]
pub struct MasterClock {
    timebase: Timebase,
    /// Programme frame of tick 0.
    start_frame: u64,
}

impl MasterClock {
    pub fn new(timebase: Timebase, start_frame: u64) -> Self {
        assert!(timebase.fps > 0, "clock needs a positive rate");
        Self {
            timebase,
            start_frame,
        }
    }

    pub fn timebase(&self) -> Timebase {
        self.timebase
    }

    /// Programme frame at `tick`.
    pub fn absolute_frame(&self, tick: u64) -> u64 {
        self.start_frame + tick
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
        let clock = MasterClock::new(TB, 0);
        let frames_72h = 72 * 3600 * 30u64;
        // Whole seconds land exactly, at every second for 72 hours.
        for second in (0..=72 * 3600u64).step_by(1) {
            assert_eq!(clock.deadline(second * 30), Duration::from_secs(second));
        }
        assert_eq!(clock.deadline(frames_72h), Duration::from_hours(72));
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
        let clock = MasterClock::new(TB, 2_972_000 * 18_000 + 17_990);
        for tick in [0u64, 1, 9, 10, 11, 7_776_000] {
            let sample = clock.first_sample(tick);
            assert_eq!(sample, clock.absolute_frame(tick) * 1600);
            assert_eq!(
                TB.sample_pts_ns(sample),
                TB.frame_pts_ns(clock.absolute_frame(tick))
            );
        }
        // Consecutive frames are exactly 1600 samples apart.
        for tick in 0..30 {
            assert_eq!(
                clock.first_sample(tick + 1) - clock.first_sample(tick),
                1600
            );
        }
    }

    #[test]
    fn programme_frames_count_on_from_the_start() {
        let clock = MasterClock::new(TB, 41 * 18_000 + 17_998);
        assert_eq!(clock.absolute_frame(0), 41 * 18_000 + 17_998);
        assert_eq!(clock.absolute_frame(2 + 18_000), 43 * 18_000);
    }
}
