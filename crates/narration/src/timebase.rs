//! The station identity narration reads and the block timeline it schedules
//! on.

use std::path::Path;

use serde::Deserialize;

/// Scheduling estimate: slow enough that a synthesized clip fits the slot
/// sized for it (the mixer drops a clip longer than its slot). The voice's
/// overall rate is 135-155 words a minute (05 "Voice audition"), but every
/// clip carries some fixed lead-in and run-out and short phrases run slower
/// per word, so the estimate is a fixed allowance plus a word rate, or a
/// character rate, whichever is longer. Piper en_US-norman-medium at length
/// scale 0.95 measured 142.8 words a minute overall on the demo script, and
/// every clip fit this bound with a 3% margin.
pub const WORDS_PER_MINUTE: u64 = 120;
/// Fixed allowance per clip added to the word-rate estimate.
pub const CLIP_ALLOWANCE_MS: u64 = 700;
/// Characters of spoken text per second for the same bound. Long words make
/// word counts underestimate; the larger estimate wins.
pub const CHARS_PER_SECOND: u64 = 14;

/// `config/station.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Station {
    pub name: String,
    pub tagline: String,
    #[serde(default)]
    pub timezone: String,
}

impl Station {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }
}

/// Frame and sample rates of the block timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Timebase {
    pub sample_rate: u32,
    pub fps_num: u32,
    pub fps_den: u32,
}

impl Timebase {
    /// 48 kHz, 30 fps: 1,600 samples per frame.
    pub const STATION: Timebase = Timebase {
        sample_rate: 48_000,
        fps_num: 30,
        fps_den: 1,
    };

    /// Read the rates from `production/transmission-profile.json`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let t: Timebase = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if t.sample_rate == 0 || t.fps_num == 0 || t.fps_den == 0 {
            return Err("timebase rates must be non-zero".into());
        }
        Ok(t)
    }

    /// First sample of `frame`, computed from the integer index.
    #[must_use]
    pub fn frame_to_sample(&self, frame: u64) -> u64 {
        let samples = u128::from(frame) * u128::from(self.sample_rate) * u128::from(self.fps_den)
            / u128::from(self.fps_num.max(1));
        u64::try_from(samples % (u128::from(u64::MAX) + 1))
            .expect("reduced to a 64-bit sample index")
    }

    #[must_use]
    pub fn ms_to_samples(&self, ms: u64) -> u64 {
        ms * u64::from(self.sample_rate) / 1000
    }

    /// Estimated duration of spoken text at the scheduling rate.
    #[must_use]
    pub fn estimate_samples(&self, spoken: &str) -> u64 {
        let words = spoken.split_whitespace().count() as u64;
        let by_words = (words * 60 * u64::from(self.sample_rate)).div_ceil(WORDS_PER_MINUTE)
            + self.ms_to_samples(CLIP_ALLOWANCE_MS);
        let chars = spoken.chars().count() as u64;
        let by_chars = (chars * u64::from(self.sample_rate)).div_ceil(CHARS_PER_SECOND);
        by_words.max(by_chars)
    }
}
