//! The speech cache: playout's read access, the pins that keep clips of the
//! active rundown, and the worker's size-bounded eviction.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use station_audio::pcm;
use station_contracts::scene::SpeechCue;

use super::{CACHE_DIR, EngineConfig, KeyParams, Pcm, SPEECH_RATE, cache_key, list, write_atomic};

/// Keys of the clips the blocks on air and next need (written by playout,
/// read by the worker): eviction never removes them (05 "Cache, resource
/// and deployment policy").
pub const PINS_PATH: &str = "playout/speech-pins.json";
/// A pin file larger than this is ignored and logged.
const MAX_PINS_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pins {
    version: u32,
    keys: BTreeSet<String>,
}

/// Replace the pin file (playout side).
pub fn write_pins(state_dir: &Path, keys: &BTreeSet<String>) -> std::io::Result<()> {
    let path = state_dir.join(PINS_PATH);
    let dir = path.parent().unwrap_or(state_dir);
    let pins = Pins {
        version: 1,
        keys: keys.clone(),
    };
    let bytes = serde_json::to_vec(&pins).map_err(std::io::Error::other)?;
    write_atomic(dir, "speech-pins.json", &bytes)
}

/// The pinned keys. A missing file pins nothing; an unreadable one is
/// reported and pins nothing, so the cache bound still holds.
fn read_pins(state_dir: &Path) -> HashSet<String> {
    let path = state_dir.join(PINS_PATH);
    let read = || -> Result<HashSet<String>, String> {
        let bytes = pcm::read_bounded(&path, MAX_PINS_BYTES).map_err(|e| e.to_string())?;
        let pins: Pins = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        Ok(pins.keys.into_iter().collect())
    };
    if !path.exists() {
        return HashSet::new();
    }
    read().unwrap_or_else(|err| {
        eprintln!(
            "station-tts: ignoring pins in {}: {err}; eviction is by age alone",
            path.display()
        );
        HashSet::new()
    })
}

/// Keep the cache within `max_bytes`, removing least recently used clips
/// first, never the ones just served (`keep`) nor pinned ones.
pub(super) fn evict(state_dir: &Path, max_bytes: u64, keep: &[&str]) {
    let pinned = read_pins(state_dir);
    let dir = state_dir.join(CACHE_DIR);
    let mut files: Vec<(SystemTime, u64, PathBuf)> = list(&dir, "wav")
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            Some((m.modified().ok()?, m.len(), p))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if total <= max_bytes {
            break;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if keep.contains(&stem) || pinned.contains(stem) {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

/// Read access to synthesized sentences for the playout side.
#[derive(Debug, Clone)]
pub struct SpeechCache {
    pub dir: PathBuf,
    pub params: KeyParams,
    pub max_clip_seconds: u64,
    /// Sentences are queued this far ahead of air.
    pub lookahead_seconds: u64,
    /// Requests waiting at once.
    pub max_queue: usize,
}

impl SpeechCache {
    /// A cache with the 05 initial bounds (30 s clips, 60 s lookahead, 16
    /// queued requests).
    #[must_use]
    pub fn new(state_dir: &Path, params: KeyParams) -> Self {
        SpeechCache {
            dir: state_dir.join(CACHE_DIR),
            params,
            max_clip_seconds: 30,
            lookahead_seconds: 60,
            max_queue: 16,
        }
    }

    /// The cache as `tts-engine.json` under `config_dir` configures it.
    pub fn load(config_dir: &Path, state_dir: &Path) -> Result<Self, String> {
        let engine = EngineConfig::load(&config_dir.join(crate::ENGINE_CONFIG_PATH))?;
        Ok(SpeechCache {
            max_clip_seconds: engine.max_clip_seconds,
            lookahead_seconds: engine.lookahead_seconds,
            max_queue: engine.max_queue,
            ..Self::new(state_dir, KeyParams::load(config_dir)?)
        })
    }

    #[must_use]
    pub fn key_for(&self, cue: &SpeechCue) -> String {
        cache_key(&cue.spoken, &self.params)
    }

    /// The audio for `cue`, only if a cached clip exists for exactly this
    /// spoken text and configuration, it is valid 48 kHz PCM with finite
    /// samples, and its measured length fits the cue's sample range. In every
    /// other case `None`: the cue airs as a caption over silence.
    #[must_use]
    pub fn speech_audio_for(&self, cue: &SpeechCue) -> Option<Pcm> {
        let room = cue.end_sample.checked_sub(cue.start_sample)?;
        let path = self.dir.join(format!("{}.wav", self.key_for(cue)));
        let max_frames = self.max_clip_seconds * u64::from(SPEECH_RATE);
        let bytes = pcm::read_bounded(&path, max_frames * 8 + 4_096).ok()?;
        let raw = pcm::decode_bytes(&bytes, max_frames).ok()?;
        if raw.sample_rate != SPEECH_RATE {
            return None;
        }
        let samples = pcm::to_mono(&raw);
        if samples.is_empty()
            || samples.len() as u64 > room
            || samples.iter().any(|s| !s.is_finite() || s.abs() > 1.0)
        {
            return None;
        }
        // Mark the clip as recently used for the worker's eviction order.
        // The cache may be read-only to this process; that is fine.
        if let Ok(f) = std::fs::File::options().append(true).open(&path) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(Pcm {
            sample_rate: SPEECH_RATE,
            samples,
        })
    }
}
