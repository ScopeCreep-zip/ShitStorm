//! The continuity state machine (04 §8): LIVE -> DEGRADED -> RECOVERY ->
//! LIVE, or STOPPED. Evaluated once a second by housekeeping from the
//! counters.
//!
//! DEGRADED while a fault is present: the slate or repeated frames on air,
//! the renderer thread dead, the encoder down, or the transmitter socket
//! down when one is expected. RECOVERY once the faults clear, and while the
//! encoder restarts or the timeline or programme clock resynchronises.
//! LIVE again after `CLEAN_SECONDS` consecutive seconds with neither.

use crate::selftest::Phase;
use crate::stats::Stats;

/// Fault-free seconds in RECOVERY before the station is LIVE again.
pub const CLEAN_SECONDS: u64 = 10;

/// One second's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    pub phase: Phase,
    /// What is wrong or resynchronising this second.
    pub reasons: Vec<&'static str>,
    pub clean_seconds: u64,
}

#[derive(Debug, Default)]
pub struct Continuity {
    previous: Option<Stats>,
    clean: u64,
}

impl Continuity {
    /// Judge `stats` against the previous second. Before LIVE has first
    /// been reached the start-up phase is returned unchanged.
    pub fn observe(
        &mut self,
        stats: &Stats,
        expects_transmitter: bool,
        stopped: bool,
    ) -> Assessment {
        let before = self
            .previous
            .replace(stats.clone())
            .unwrap_or_else(|| stats.clone());
        let rose = |now: u64, then: u64| now > then;
        let mut faults = Vec::new();
        if stats.on_slate == 1 || rose(stats.slate_frames, before.slate_frames) {
            faults.push("slate");
        }
        if rose(stats.frames_repeated, before.frames_repeated) {
            faults.push("frames_repeated");
        }
        if stats.source_failed == 1 {
            faults.push("renderer_failed");
        }
        if rose(
            stats.frames_discarded_encoder_down,
            before.frames_discarded_encoder_down,
        ) {
            faults.push("encoder_down");
        }
        if expects_transmitter && stats.sink_connected == 0 {
            faults.push("transmitter_down");
        }
        let mut resync = Vec::new();
        if rose(stats.encoder_restarts, before.encoder_restarts) {
            resync.push("encoder_restart");
        }
        if rose(stats.timeline_epochs, before.timeline_epochs) {
            resync.push("timeline_epoch");
        }
        if rose(stats.clock_resyncs, before.clock_resyncs) {
            resync.push("clock_resync");
        }
        let current = Phase::from_counter(stats.lifecycle);
        let phase = if stopped {
            Phase::Stopped
        } else if current < Phase::Live || current == Phase::Stopped {
            current
        } else if !faults.is_empty() {
            Phase::Degraded
        } else if !resync.is_empty() || current == Phase::Degraded {
            self.clean = 0;
            Phase::Recovery
        } else if current == Phase::Recovery {
            self.clean += 1;
            if self.clean >= CLEAN_SECONDS {
                Phase::Live
            } else {
                Phase::Recovery
            }
        } else {
            Phase::Live
        };
        if phase != Phase::Recovery {
            self.clean = 0;
        }
        faults.extend(resync);
        Assessment {
            phase,
            reasons: faults,
            clean_seconds: self.clean,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live() -> Stats {
        Stats {
            lifecycle: Phase::Live as u64,
            sink_connected: 1,
            ..Stats::default()
        }
    }

    /// Feed one second and carry the phase into the next snapshot, as
    /// housekeeping does through the `lifecycle` counter.
    fn step(c: &mut Continuity, stats: &mut Stats) -> Assessment {
        let verdict = c.observe(stats, true, false);
        stats.lifecycle = verdict.phase as u64;
        verdict
    }

    #[test]
    fn a_fault_degrades_then_recovery_needs_clean_seconds_before_live() {
        let mut c = Continuity::default();
        let mut s = live();
        assert_eq!(step(&mut c, &mut s).phase, Phase::Live);
        s.on_slate = 1;
        let v = step(&mut c, &mut s);
        assert_eq!(
            (v.phase, v.reasons.clone()),
            (Phase::Degraded, vec!["slate"])
        );
        s.on_slate = 0;
        s.encoder_restarts += 1;
        assert_eq!(step(&mut c, &mut s).phase, Phase::Recovery);
        for n in 1..CLEAN_SECONDS {
            let v = step(&mut c, &mut s);
            assert_eq!((v.phase, v.clean_seconds), (Phase::Recovery, n));
        }
        assert_eq!(step(&mut c, &mut s).phase, Phase::Live);
    }

    #[test]
    fn a_fault_during_recovery_returns_to_degraded_and_restarts_the_count() {
        let mut c = Continuity::default();
        let mut s = live();
        step(&mut c, &mut s);
        s.frames_repeated = 5;
        assert_eq!(step(&mut c, &mut s).phase, Phase::Degraded);
        assert_eq!(step(&mut c, &mut s).phase, Phase::Recovery);
        step(&mut c, &mut s);
        s.sink_connected = 0;
        let v = step(&mut c, &mut s);
        assert_eq!(
            (v.phase, v.reasons),
            (Phase::Degraded, vec!["transmitter_down"])
        );
        s.sink_connected = 1;
        assert_eq!(step(&mut c, &mut s).clean_seconds, 0);
    }

    #[test]
    fn a_resync_while_live_passes_through_recovery_and_start_up_is_untouched() {
        let mut c = Continuity::default();
        let mut s = live();
        step(&mut c, &mut s);
        s.clock_resyncs = 1;
        let v = step(&mut c, &mut s);
        assert_eq!(
            (v.phase, v.reasons),
            (Phase::Recovery, vec!["clock_resync"])
        );
        let mut boot = Stats {
            lifecycle: Phase::SelfTest as u64,
            on_slate: 1,
            ..Stats::default()
        };
        assert_eq!(
            step(&mut Continuity::default(), &mut boot).phase,
            Phase::SelfTest
        );
        assert_eq!(
            Continuity::default().observe(&live(), true, true).phase,
            Phase::Stopped
        );
    }
}
