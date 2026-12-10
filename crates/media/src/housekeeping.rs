//! Once-a-second chores that must not run on the clock thread: polling the
//! control flags, writing the health file, logging, and the encoder watchdog.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::continuity::Continuity;
use crate::controls::Controls;
use crate::encoder::SupervisorMonitor;
use crate::selftest::{self, Phase};
use crate::stats::{Counters, LoudnessReport, Stats, write_atomic};

/// What `state/playout/health.json` contains.
#[derive(Debug, Serialize)]
pub struct HealthReport {
    pub service: &'static str,
    pub pid: u32,
    pub updated_unix: u64,
    /// `live`, `degraded` (slate on air, source dead, or transmitter socket
    /// down), or `stopped`.
    pub state: &'static str,
    /// Life-cycle phase: `boot`, `self_test`, `offline_ready`, `live`,
    /// `degraded`, `recovery` or `stopped` (04 §8).
    pub lifecycle: &'static str,
    /// What made the station degraded or is resynchronising, this second.
    pub continuity_reasons: Vec<&'static str>,
    pub encoder: String,
    pub pacing: &'static str,
    pub muted: bool,
    pub force_fallback: bool,
    pub stop_requested: bool,
    /// The live programme meter (station source only).
    pub loudness: LoudnessReport,
    pub stats: Stats,
}

pub struct HousekeepingConfig {
    pub control_dir: PathBuf,
    pub health_path: PathBuf,
    pub encoder: String,
    pub pacing: &'static str,
    /// Whether a transmitter socket is expected to be connected.
    pub expects_transmitter: bool,
    pub poll_interval: Duration,
    pub log_interval: Duration,
}

pub struct Housekeeping {
    done: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub fn report(
    config: &HousekeepingConfig,
    counters: &Counters,
    controls: &Controls,
    stopped: bool,
) -> HealthReport {
    let stats = counters.snapshot();
    let degraded = stats.on_slate == 1
        || stats.source_failed == 1
        || (config.expects_transmitter && stats.sink_connected == 0);
    HealthReport {
        service: "station-playout",
        pid: std::process::id(),
        updated_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        state: if stopped {
            "stopped"
        } else if degraded {
            "degraded"
        } else {
            "live"
        },
        lifecycle: Phase::from_counter(stats.lifecycle).name(),
        continuity_reasons: Vec::new(),
        encoder: config.encoder.clone(),
        pacing: config.pacing,
        muted: controls.mute(),
        force_fallback: controls.force_fallback(),
        stop_requested: controls.stop(),
        loudness: counters.loudness.report(),
        stats,
    }
}

pub fn write_health(config: &HousekeepingConfig, report: &HealthReport) {
    match serde_json::to_vec_pretty(report) {
        Ok(bytes) => {
            if let Err(err) = write_atomic(&config.health_path, &bytes) {
                eprintln!(
                    "station-playout: cannot write {}: {err}",
                    config.health_path.display()
                );
            }
        }
        Err(err) => eprintln!("station-playout: cannot serialise health: {err}"),
    }
}

pub fn spawn(
    config: HousekeepingConfig,
    counters: Arc<Counters>,
    controls: Arc<Controls>,
    monitor: SupervisorMonitor,
) -> Housekeeping {
    let done = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let thread = thread::Builder::new()
        .name("housekeeping".into())
        .spawn(move || {
            let mut last_log = Instant::now();
            let mut continuity = Continuity::default();
            loop {
                controls.poll_dir(&config.control_dir);
                if monitor.check_stall() {
                    eprintln!("station-playout: encoder stopped accepting media; aborted it");
                }
                let finished = stop.load(Ordering::Relaxed);
                let verdict =
                    continuity.observe(&counters.snapshot(), config.expects_transmitter, finished);
                if verdict.phase as u64 != counters.lifecycle.load(Ordering::Relaxed) {
                    selftest::enter(&counters, verdict.phase);
                }
                counters
                    .clean_seconds
                    .store(verdict.clean_seconds, Ordering::Relaxed);
                let mut health = report(&config, &counters, &controls, finished);
                health.continuity_reasons = verdict.reasons;
                write_health(&config, &health);
                if finished || last_log.elapsed() >= config.log_interval {
                    last_log = Instant::now();
                    if let Ok(line) = serde_json::to_string(&health) {
                        eprintln!("{line}");
                    }
                }
                if finished {
                    break;
                }
                // Sleep in short steps so shutdown is prompt.
                let wake = Instant::now() + config.poll_interval;
                while Instant::now() < wake && !stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        })
        .expect("spawn housekeeping thread");
    Housekeeping {
        done,
        thread: Some(thread),
    }
}

impl Housekeeping {
    /// Write a final `stopped` report and end the thread.
    pub fn finish(mut self) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
