//! Operator control flags. They are plain files in `state/control/`; their
//! presence is the signal. The housekeeping thread polls them once a second
//! and mirrors them into atomics that the clock thread and the sources read.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const STOP_FLAG: &str = "stop";
pub const MUTE_FLAG: &str = "mute";
pub const FORCE_FALLBACK_FLAG: &str = "force-fallback";

/// Shared between the engine, the sources and the housekeeping thread.
#[derive(Debug, Default)]
pub struct Controls {
    stop: AtomicBool,
    mute: AtomicBool,
    force_fallback: AtomicBool,
}

impl Controls {
    pub fn new() -> Self {
        Self::default()
    }

    /// Emergency stop: cease producing media and exit; do not restart.
    pub fn stop(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Programme audio is replaced by silence.
    pub fn mute(&self) -> bool {
        self.mute.load(Ordering::Relaxed)
    }

    /// The frame source should show its fallback programme. The engine only
    /// carries this flag; acting on it is the source's job.
    pub fn force_fallback(&self) -> bool {
        self.force_fallback.load(Ordering::Relaxed)
    }

    pub fn set_stop(&self, value: bool) {
        self.stop.store(value, Ordering::Relaxed);
    }

    pub fn set_mute(&self, value: bool) {
        self.mute.store(value, Ordering::Relaxed);
    }

    pub fn set_force_fallback(&self, value: bool) {
        self.force_fallback.store(value, Ordering::Relaxed);
    }

    /// Refresh from the control directory. `stop` latches: once seen, removing
    /// the file does not resume a process that is already winding down.
    pub fn poll_dir(&self, dir: &Path) {
        if dir.join(STOP_FLAG).exists() {
            self.set_stop(true);
        }
        self.set_mute(dir.join(MUTE_FLAG).exists());
        self.set_force_fallback(dir.join(FORCE_FALLBACK_FLAG).exists());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn flags_follow_files_and_stop_latches() {
        let dir = std::env::temp_dir().join(format!("station-controls-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let controls = Controls::new();

        // A missing directory means no flags.
        controls.poll_dir(&dir);
        assert!(!controls.stop() && !controls.mute() && !controls.force_fallback());

        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(MUTE_FLAG), b"").unwrap();
        fs::write(dir.join(FORCE_FALLBACK_FLAG), b"").unwrap();
        controls.poll_dir(&dir);
        assert!(!controls.stop() && controls.mute() && controls.force_fallback());

        fs::remove_file(dir.join(MUTE_FLAG)).unwrap();
        fs::remove_file(dir.join(FORCE_FALLBACK_FLAG)).unwrap();
        fs::write(dir.join(STOP_FLAG), b"").unwrap();
        controls.poll_dir(&dir);
        assert!(controls.stop() && !controls.mute() && !controls.force_fallback());

        fs::remove_file(dir.join(STOP_FLAG)).unwrap();
        controls.poll_dir(&dir);
        assert!(controls.stop(), "stop stays latched");
        fs::remove_dir_all(&dir).unwrap();
    }
}
