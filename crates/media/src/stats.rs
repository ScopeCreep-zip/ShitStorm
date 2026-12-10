//! Counters shared by every thread, and their serialisable snapshot.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use serde::Serialize;

macro_rules! counters {
    ($( $(#[$doc:meta])* $name:ident ),* $(,)?) => {
        /// Live counters. Updated with relaxed atomics; a snapshot is not a
        /// consistent cut, which is fine for monitoring.
        #[derive(Debug, Default)]
        pub struct Counters {
            $( $(#[$doc])* pub $name: AtomicU64, )*
            /// UTC minus programme position at the last block boundary, ms.
            pub clock_offset_ms: AtomicI64,
            /// The programme meter on the mixer output.
            pub loudness: LoudnessGauges,
        }

        /// A point-in-time copy of [`Counters`].
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
        pub struct Stats {
            $( pub $name: u64, )*
            pub clock_offset_ms: i64,
        }

        impl Counters {
            pub fn snapshot(&self) -> Stats {
                Stats {
                    $( $name: self.$name.load(Ordering::Relaxed), )*
                    clock_offset_ms: self.clock_offset_ms.load(Ordering::Relaxed),
                }
            }
        }
    };
}

counters! {
    /// Clock ticks processed (one per output frame period).
    ticks,
    /// Frames the source finished rendering, on time or not.
    frames_rendered,
    /// Rendered frames that arrived after their deadline.
    frames_late,
    /// Ticks filled by repeating the last good frame.
    frames_repeated,
    /// Ticks filled by the continuity slate.
    slate_frames,
    /// Frames handed to the encoder queue.
    frames_sent,
    /// Frames dropped because the encoder queue was full.
    frames_dropped,
    /// Frames discarded while the encoder was down between restarts.
    frames_discarded_encoder_down,
    /// Ticks skipped because the process itself fell behind the clock.
    ticks_skipped,
    /// Ticks whose audio was not ready and was replaced by silence.
    audio_underruns,
    /// Unplanned encoder restarts.
    encoder_restarts,
    /// Planned session rotations.
    planned_rotations,
    /// Encoder generation; every (re)start is a new media epoch.
    media_epoch,
    /// Ticks the supervisor filled with the last picture and silence.
    frames_filled,
    /// Epochs started because the timeline had a gap too long to fill.
    timeline_epochs,
    /// Programme-clock generation; bumped when the programme position is
    /// re-anchored to UTC (a programme discontinuity).
    programme_epoch,
    /// Life-cycle phase: 0 boot, 1 self-test, 2 offline ready, 3 live,
    /// 4 degraded, 5 recovery, 6 stopped.
    lifecycle,
    /// Consecutive fault-free seconds counted in recovery.
    clean_seconds,
    /// Publication revision drawn on the last frame, and the newest one
    /// compiled into the block on air (it takes over at a later frame);
    /// 0 for none.
    revision_on_air,
    revision_compiled,
    /// Current block and frame.
    block_index,
    frame_in_block,
    /// 1 while the slate is on air.
    on_slate,
    /// 1 once the frame source thread has died.
    source_failed,
    /// Programme position re-anchored to UTC at a block boundary.
    clock_resyncs,
    /// Last and worst render time, microseconds.
    render_us_last,
    render_us_max,
    /// Encoder output, measured from the FLV it produces.
    encoded_video_frames,
    encoded_keyframes,
    encoded_audio_frames,
    encoded_bytes,
    /// Frames between the last two keyframes, and how often it was not the GOP.
    keyframe_interval_frames,
    keyframe_interval_violations,
    /// Total stream bitrate over the last complete GOP, kb/s.
    encoded_kbps_last_gop,
    /// Transmitter socket.
    sink_connected,
    sink_connects,
    sink_overflows,
    sink_dropped_tags,
    sink_bytes,
}

/// The live programme meter's last reading, as `f64` bits (NaN until the
/// station source publishes one).
#[derive(Debug)]
pub struct LoudnessGauges {
    momentary: AtomicU64,
    short_term: AtomicU64,
    integrated: AtomicU64,
    true_peak: AtomicU64,
    trim: AtomicU64,
    target: AtomicU64,
}

impl Default for LoudnessGauges {
    fn default() -> Self {
        let unset = || AtomicU64::new(f64::NAN.to_bits());
        Self {
            momentary: unset(),
            short_term: unset(),
            integrated: unset(),
            true_peak: unset(),
            trim: unset(),
            target: unset(),
        }
    }
}

/// The meter in `health.json`: LUFS and dBTP; `null` before a reading or
/// while the programme is silent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct LoudnessReport {
    pub momentary_lufs: Option<f64>,
    pub short_term_lufs: Option<f64>,
    pub integrated_lufs: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
    pub programme_trim_db: Option<f64>,
    pub target_lufs: Option<f64>,
}

impl LoudnessGauges {
    /// Store a reading (audio thread: atomic stores only).
    pub fn publish(&self, reading: &station_audio::Loudness, trim_db: f64) {
        for (gauge, value) in [
            (&self.momentary, reading.momentary_lufs),
            (&self.short_term, reading.short_term_lufs),
            (&self.integrated, reading.integrated_lufs),
            (&self.true_peak, reading.true_peak_dbtp),
            (&self.trim, trim_db),
        ] {
            gauge.store(value.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn set_target(&self, lufs: f64) {
        self.target.store(lufs.to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn report(&self) -> LoudnessReport {
        let read = |gauge: &AtomicU64| {
            Some(f64::from_bits(gauge.load(Ordering::Relaxed))).filter(|v| v.is_finite())
        };
        LoudnessReport {
            momentary_lufs: read(&self.momentary),
            short_term_lufs: read(&self.short_term),
            integrated_lufs: read(&self.integrated),
            true_peak_dbtp: read(&self.true_peak),
            programme_trim_db: read(&self.trim),
            target_lufs: read(&self.target),
        }
    }
}

pub fn inc(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

pub fn add(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

pub fn set(counter: &AtomicU64, value: u64) {
    counter.store(value, Ordering::Relaxed);
}

pub fn get(counter: &AtomicU64) -> u64 {
    counter.load(Ordering::Relaxed)
}

/// Write a file so that readers see either the old or the new contents.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.flush()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_and_atomic_write() {
        let counters = Counters::default();
        inc(&counters.frames_sent);
        add(&counters.frames_dropped, 3);
        counters.clock_offset_ms.store(-12, Ordering::Relaxed);
        let stats = counters.snapshot();
        assert_eq!(
            (
                stats.frames_sent,
                stats.frames_dropped,
                stats.clock_offset_ms
            ),
            (1, 3, -12)
        );

        let dir = std::env::temp_dir().join(format!("station-stats-{}", std::process::id()));
        let path = dir.join("playout").join("health.json");
        write_atomic(&path, &serde_json::to_vec(&stats).unwrap()).unwrap();
        write_atomic(&path, &serde_json::to_vec(&stats).unwrap()).unwrap();
        let back: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(back["frames_dropped"], 3);
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
