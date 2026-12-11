//! The programme mixer.
//!
//! `Mixer` sums the music bed and sample-placed speech clips, ducks the bed
//! under speech, trims the programme level, limits the result and meters
//! it. For a given timeline every output sample is a function of its
//! absolute index only, so `fill` gives the same samples whatever block
//! sizes it is called with, and after a seek (with the programme-level
//! control off; with it on, the trim follows the meter).

use std::sync::Arc;

use station_contracts::media::AudioSource;
use station_contracts::scene::SpeechCue;

pub use crate::bed::{BLOCK_SAMPLES, BedConfig, MusicBed};
use crate::library::{MusicPolicy, Track};
use crate::limiter::{
    LOOKAHEAD, PREROLL as LIMITER_PREROLL, RELEASE as LIMITER_RELEASE, TruePeakLimiter,
};
use crate::meter::{LEVEL_UPDATE_HOPS, Loudness, ProgrammeLevel, ProgrammeMeter};
use crate::pcm::SAMPLE_RATE;

/// Fade applied to speech that is withdrawn while it is sounding (05
/// "Runtime integration", step 7): 50 ms, short enough to be prompt, long
/// enough not to click.
pub const SPEECH_WITHDRAW_FADE: u64 = 2_400;
/// The short-term loudness window (3 s).
const SHORT_TERM_SAMPLES: u64 = 3 * SAMPLE_RATE as u64;
/// Time constant of the programme trim's gain smoothing (500 ms).
const TRIM_SMOOTHING: f32 = 24_000.0;

/// A mono speech clip placed on the absolute sample timeline.
#[derive(Debug, Clone)]
pub struct SpeechClip {
    pub start: u64,
    /// Mono samples at 48 kHz.
    pub samples: Arc<[f32]>,
}

impl SpeechClip {
    /// Place validated speech audio at its cue. Returns `None` when the audio
    /// is empty or longer than the cue's sample range (it is never cut).
    #[must_use]
    pub fn from_cue(block_start_sample: u64, cue: &SpeechCue, samples: Arc<[f32]>) -> Option<Self> {
        let room = cue.end_sample.checked_sub(cue.start_sample)?;
        if samples.is_empty() || samples.len() as u64 > room {
            return None;
        }
        Some(SpeechClip {
            start: block_start_sample + cue.start_sample,
            samples,
        })
    }

    fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }
}

/// Margin the limiter leaves under the policy's true-peak ceiling. The
/// ceiling is for the decoded output (04 "Audio"); the limiter's 12-tap
/// reconstruction under-reads inter-sample peaks of wideband material and
/// AAC-LC adds overshoot, both measured (docs/08 "Playout notes").
pub const DECODED_HEADROOM_DB: f64 = 1.5;

#[derive(Debug, Clone, Copy)]
pub struct MixConfig {
    /// Gain applied to the bed while speech plays (policy: -10 dB).
    pub duck_db: f32,
    pub duck_attack: u64,
    pub duck_release: u64,
    /// A gap between sentences shorter than this stays ducked (policy:
    /// 96,000, 2 s).
    pub duck_hold: u64,
    /// Limiter ceiling as a linear amplitude: the policy's true-peak
    /// ceiling (-2 dBTP) less `DECODED_HEADROOM_DB`.
    pub ceiling: f32,
    /// Fixed gain on the speech bus, on top of `Mixer::set_speech_gain`.
    pub speech_gain: f32,
    /// Samples for the limiter to release one unit of amplitude (200 ms).
    pub limiter_release: u32,
}

impl MixConfig {
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Mixer policy gain and ceiling are stored at f32 sample precision"
    )]
    pub fn from_policy(policy: &MusicPolicy) -> Self {
        MixConfig {
            duck_db: policy.duck_db as f32,
            duck_attack: policy.duck_attack_samples,
            duck_release: policy.duck_release_samples,
            duck_hold: policy.duck_hold_samples,
            ceiling: 10f64.powf((policy.true_peak_dbtp - DECODED_HEADROOM_DB) / 20.0) as f32,
            speech_gain: 1.0,
            limiter_release: LIMITER_RELEASE,
        }
    }
}

impl Default for MixConfig {
    fn default() -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The default -2 dBFS ceiling uses the same f32 precision as the limiter samples"
        )]
        let ceiling = 10f64.powf(-2.0 / 20.0) as f32;
        MixConfig {
            duck_db: -10.0,
            duck_attack: 4_800,
            duck_release: 24_000,
            duck_hold: 96_000,
            ceiling,
            speech_gain: 1.0,
            limiter_release: LIMITER_RELEASE,
        }
    }
}

const MAX_CLIPS: usize = 512;
const MAX_CLIP_SAMPLES: usize = 30 * SAMPLE_RATE as usize;

/// The programme mixer. Implements the playout audio seam.
pub struct Mixer {
    bed: MusicBed,
    cfg: MixConfig,
    clips: Vec<SpeechClip>,
    /// The speech bus gain measured by playout (see `SpeechBus`).
    speech_bus: f32,
    /// Speech fades out to end at this sample and is silent after it.
    speech_fade_end: Option<u64>,
    lim_next: Option<u64>,
    limiter: TruePeakLimiter,
    scratch: Vec<f32>,
    meter: ProgrammeMeter,
    level: Option<ProgrammeLevel>,
    /// Applied trim (linear), smoothed toward `level`'s gain.
    trim: f32,
    next_level_hop: u64,
}

impl Mixer {
    #[must_use]
    pub fn new(bed: MusicBed, cfg: MixConfig) -> Self {
        Mixer {
            bed,
            cfg,
            clips: Vec::new(),
            speech_bus: 1.0,
            speech_fade_end: None,
            lim_next: None,
            limiter: TruePeakLimiter::new(cfg.ceiling, cfg.limiter_release),
            scratch: Vec::new(),
            meter: ProgrammeMeter::new(),
            level: None,
            trim: 1.0,
            next_level_hop: LEVEL_UPDATE_HOPS,
        }
    }

    /// Turn on the programme-level control toward `target_lufs`.
    #[must_use]
    pub fn with_programme_level(mut self, target_lufs: f64) -> Self {
        self.level = Some(ProgrammeLevel::new(target_lufs));
        self
    }

    /// The programme meter's reading of everything output so far.
    #[must_use]
    pub fn loudness(&self) -> Loudness {
        self.meter.reading()
    }

    /// The programme-level trim in dB (0 with the control off).
    #[must_use]
    pub fn programme_trim_db(&self) -> f64 {
        self.level.map_or(0.0, |l| l.gain_db())
    }

    /// Set the speech-bus gain (linear).
    pub fn set_speech_gain(&mut self, gain: f32) {
        if gain.is_finite() && gain > 0.0 {
            self.speech_bus = gain;
        }
    }

    /// Withdraw the placed speech from sample `at`: a clip sounding there
    /// fades out over `SPEECH_WITHDRAW_FADE` samples, later clips never
    /// start. `set_speech` brings speech back.
    pub fn withdraw_speech(&mut self, at: u64) {
        let end = at + SPEECH_WITHDRAW_FADE;
        if self.speech_fade_end.is_none_or(|e| e > end) {
            self.speech_fade_end = Some(end);
            self.lim_next = None;
        }
    }

    /// A mixer with no music: silence unless speech is placed.
    #[must_use]
    pub fn silent() -> Self {
        Self::new(MusicBed::silent(), MixConfig::default())
    }

    #[must_use]
    pub fn bed(&self) -> &MusicBed {
        &self.bed
    }

    pub fn bed_mut(&mut self) -> &mut MusicBed {
        &mut self.bed
    }

    /// Replace the placed speech. Clips with non-finite samples, clips over
    /// 30 seconds and clips beyond the count bound are refused.
    pub fn set_speech(&mut self, clips: Vec<SpeechClip>) {
        self.clips = clips
            .into_iter()
            .filter(|c| {
                !c.samples.is_empty()
                    && c.samples.len() <= MAX_CLIP_SAMPLES
                    && c.samples.iter().all(|s| s.is_finite())
            })
            .take(MAX_CLIPS)
            .collect();
        self.clips.sort_by_key(|c| c.start);
        self.speech_fade_end = None;
        // The limiter state depended on the old clips.
        self.lim_next = None;
    }

    #[must_use]
    pub fn speech(&self) -> &[SpeechClip] {
        &self.clips
    }

    #[must_use]
    pub fn underrun_frames(&self) -> u64 {
        self.bed.underrun_frames()
    }

    /// On-air music credit lines for tracks that played.
    #[must_use]
    pub fn music_credits(&self) -> &[String] {
        self.bed.played_credits()
    }

    /// The start sample and track sounding at `sample` (the newer one
    /// during a crossfade). Allocation-free.
    #[must_use]
    pub fn music_at(&self, sample: u64) -> Option<(u64, &Track)> {
        self.bed.track_at(sample)
    }

    /// How far the bed is ducked at `sample`: 0.0 (not at all) to 1.0 (fully).
    #[must_use]
    pub fn duck_depth_at(&self, sample: u64) -> f32 {
        let cut = self.speech_fade_end.unwrap_or(u64::MAX);
        let clips: Vec<&SpeechClip> = self.clips.iter().collect();
        duck_depth(&clips, &self.cfg, cut, sample)
    }

    /// Linear gain applied to the bed at `sample`.
    #[must_use]
    pub fn duck_gain_at(&self, sample: u64) -> f32 {
        depth_to_gain(self.cfg.duck_db, self.duck_depth_at(sample))
    }

    /// The mix before limiting.
    fn raw(&mut self, first: u64, out: &mut [f32], dry: bool) {
        out.fill(0.0);
        let frames = (out.len() / 2) as u64;
        let end = first + frames;
        self.bed.render(first, out, dry);
        let cut = self.speech_fade_end.unwrap_or(u64::MAX);
        let near: Vec<&SpeechClip> = self
            .clips
            .iter()
            .filter(|c| c.start < cut.saturating_sub(SPEECH_WITHDRAW_FADE))
            .filter(|c| {
                c.start
                    .saturating_sub(self.cfg.duck_attack.max(self.cfg.duck_hold))
                    < end
                    && c.end() + self.cfg.duck_release.max(self.cfg.duck_hold) > first
            })
            .collect();
        if near.is_empty() {
            return;
        }
        if !self.bed.library().tracks.is_empty() {
            for (i, stereo) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let depth = duck_depth(&near, &self.cfg, cut, first + i as u64);
                if depth > 0.0 {
                    let g = depth_to_gain(self.cfg.duck_db, depth);
                    stereo[0] *= g;
                    stereo[1] *= g;
                }
            }
        }
        let gain = self.cfg.speech_gain * self.speech_bus;
        let fade_end = self.speech_fade_end.unwrap_or(u64::MAX);
        let fade_start = fade_end.saturating_sub(SPEECH_WITHDRAW_FADE);
        for c in near {
            let lo = first.max(c.start);
            let hi = end.min(c.end()).min(fade_end);
            for abs in lo..hi {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "The fade position is below SPEECH_WITHDRAW_FADE (2,400)"
                )]
                let fade = if abs >= fade_start {
                    (fade_end - abs) as f32 / SPEECH_WITHDRAW_FADE as f32
                } else {
                    1.0
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The clipped speech position is strictly below the original usize slice length"
                )]
                let v = c.samples[(abs - c.start) as usize] * gain * fade;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The stereo offset is within the output buffer because abs is below its end frame"
                )]
                let o = ((abs - first) * 2) as usize;
                out[o] += v;
                out[o + 1] += v;
            }
        }
    }
}

fn depth_to_gain(duck_db: f32, depth: f32) -> f32 {
    10f32.powf(duck_db * depth / 20.0)
}

/// Ducking contribution of one clip: ramps up (linearly in dB) over the
/// attack so the bed is fully ducked when speech starts, holds, then ramps
/// back over the release after the clip ends.
#[expect(
    clippy::cast_precision_loss,
    reason = "Attack and release ratios are evaluated at the precision of the f32 ducking envelope"
)]
fn clip_depth(c: &SpeechClip, cfg: &MixConfig, cut: u64, s: u64) -> f32 {
    let (start, end) = (c.start, c.end().min(cut));
    if s >= end {
        let after = s - end;
        if after >= cfg.duck_release {
            0.0
        } else {
            1.0 - after as f32 / cfg.duck_release as f32
        }
    } else if s >= start {
        1.0
    } else {
        let before = start - s;
        if before >= cfg.duck_attack {
            0.0
        } else {
            1.0 - before as f32 / cfg.duck_attack as f32
        }
    }
}

/// How far the bed is ducked at `s` under `clips` (in start order): the
/// deepest clip envelope, and fully across a gap between two sentences
/// shorter than the hold, so the bed does not swell and fall between them;
/// after the last sentence it releases as usual.
fn duck_depth(clips: &[&SpeechClip], cfg: &MixConfig, cut: u64, s: u64) -> f32 {
    let live: Vec<&SpeechClip> = clips
        .iter()
        .copied()
        .filter(|c| c.start < cut.saturating_sub(SPEECH_WITHDRAW_FADE))
        .collect();
    let bridged = live.windows(2).any(|pair| {
        let (gap_start, gap_end) = (pair[0].end().min(cut), pair[1].start);
        gap_start <= s && s < gap_end && gap_end - gap_start < cfg.duck_hold
    });
    if bridged {
        return 1.0;
    }
    live.iter()
        .map(|c| clip_depth(c, cfg, cut, s))
        .fold(0.0, f32::max)
}

impl AudioSource for Mixer {
    fn fill(&mut self, first_sample: u64, out: &mut [f32]) {
        let even = out.len() - out.len() % 2;
        let (out, tail) = out.split_at_mut(even);
        tail.fill(0.0);
        let mut ahead = [0.0f32; LOOKAHEAD * 2];
        if self.lim_next != Some(first_sample) {
            // Seek or first call: rebuild the limiter state from the history
            // that determines it.
            self.limiter.reset();
            let mut scratch = std::mem::take(&mut self.scratch);
            scratch.resize(8192, 0.0);
            let mut pos = first_sample.saturating_sub(LIMITER_PREROLL);
            while pos < first_sample {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The difference is bounded by the limiter preroll of under 40,000 frames"
                )]
                let n = ((first_sample - pos) as usize).min(scratch.len() / 2);
                self.raw(pos, &mut scratch[..n * 2], true);
                self.raw(pos + n as u64, &mut ahead, true);
                self.limiter.process(&mut scratch[..n * 2], &ahead, false);
                pos += n as u64;
            }
            self.scratch = scratch;
        }
        self.raw(first_sample, out, false);
        self.raw(first_sample + (out.len() / 2) as u64, &mut ahead, true);
        self.apply_trim(out, &mut ahead);
        self.limiter.process(out, &ahead, true);
        self.lim_next = Some(first_sample + (out.len() / 2) as u64);
        self.meter.push(out);
        let now = first_sample + (out.len() / 2) as u64;
        let cut = self.speech_fade_end.unwrap_or(u64::MAX);
        // Speech is the anchor of the programme's loudness (ATSC A/85): the
        // trim follows the short-term reading only while a sentence sounded
        // in its 3 s window, so the bed, deliberately under the target
        // (`MusicPolicy::bed_lufs`), is not raised to it.
        let spoken = self
            .clips
            .iter()
            .any(|c| c.start < now.min(cut) && c.end() + SHORT_TERM_SAMPLES > now);
        if let Some(level) = &mut self.level
            && self.meter.hops() >= self.next_level_hop
        {
            self.next_level_hop = self.meter.hops() + LEVEL_UPDATE_HOPS;
            if spoken {
                level.update(self.meter.reading().short_term_lufs);
            }
        }
    }
}

impl Mixer {
    /// The programme-level trim, smoothed so a new setting never steps.
    fn apply_trim(&mut self, out: &mut [f32], ahead: &mut [f32]) {
        let Some(level) = &self.level else { return };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The trim is within +/-6 dB and applied at f32 sample precision"
        )]
        let target = 10f64.powf(level.gain_db() / 20.0) as f32;
        for frame in out.as_chunks_mut::<2>().0 {
            self.trim += (target - self.trim) / TRIM_SMOOTHING;
            frame[0] *= self.trim;
            frame[1] *= self.trim;
        }
        for x in ahead {
            *x *= self.trim;
        }
    }
}
