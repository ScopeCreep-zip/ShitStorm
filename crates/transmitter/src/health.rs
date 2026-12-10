//! `state/run/transmitter-health.json`: what the transmitter is doing, for the
//! operator and for `stationctl`. Never contains the key.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Health {
    pub service: &'static str,
    pub pid: u32,
    pub updated_unix: u64,
    /// `live` or `dry-run`.
    pub mode: &'static str,
    /// `idle` (no stream from playout), `connecting`, `waiting_keyframe`,
    /// `live`, `dry-run` or `stopped`.
    pub state: &'static str,
    pub ingest_id: Option<String>,
    pub ingest_host: Option<String>,
    pub tls: bool,
    /// First eight hex digits of the key's SHA-256.
    pub key_fingerprint: Option<String>,
    /// An RTMP publish session is established.
    pub connected: bool,
    pub playout_connected: bool,
    pub bytes_sent: u64,
    pub tags_sent: u64,
    /// Tags dropped while there was no session or no keyframe yet.
    pub tags_discarded: u64,
    pub bytes_received: u64,
    pub tags_received: u64,
    pub video_frames: u64,
    pub keyframes: u64,
    pub audio_frames: u64,
    pub streams_accepted: u64,
    pub streams_rejected: u64,
    pub connect_attempts: u64,
    /// Publish sessions established with the ingest.
    pub sessions: u64,
    /// Sessions lost unexpectedly, each followed by a reconnect.
    pub reconnect_count: u64,
    pub planned_rotations: u64,
    pub last_error_class: Option<String>,
    pub last_error_unix: Option<u64>,
    pub session_started_unix: Option<u64>,
}

#[must_use]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct HealthHandle(Arc<Mutex<Health>>);

impl HealthHandle {
    #[must_use]
    pub fn new(mode: &'static str) -> Self {
        Self(Arc::new(Mutex::new(Health {
            service: "station-transmitter",
            pid: std::process::id(),
            mode,
            state: "idle",
            ..Health::default()
        })))
    }

    pub fn update(&self, change: impl FnOnce(&mut Health)) {
        change(&mut self.0.lock().unwrap());
    }

    pub fn error(&self, class: &str) {
        self.update(|h| {
            h.last_error_class = Some(class.to_string());
            h.last_error_unix = Some(unix_now());
        });
    }

    #[must_use]
    pub fn snapshot(&self) -> Health {
        let mut health = self.0.lock().unwrap().clone();
        health.updated_unix = unix_now();
        health
    }

    /// Write atomically: readers see the old file or the new one.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.snapshot()).map_err(std::io::Error::other)?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".transmitter-health.{}.tmp", std::process::id()));
        let result = (|| {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&bytes)?;
            file.flush()?;
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }
}
