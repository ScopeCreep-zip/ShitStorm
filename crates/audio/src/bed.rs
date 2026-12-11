//! The music bed.
//!
//! `MusicBed` lays approved tracks end to end on the absolute sample
//! timeline with equal-power crossfades. Decoding happens off the audio path
//! (a helper thread, or `pump_blocking` in tests); when PCM is not ready the
//! bed contributes silence and counts the underrun. For a given timeline
//! every output sample is a function of its absolute index only.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

mod decoder;
use decoder::{Decoded, Inner, Shared};

use crate::director::{
    MusicProfile, Play, PlayHistory, RotationPolicy, SIGNATURE_ROLE, SelectionSeed, TrackKey,
    select_track,
};
use crate::library::{Library, MusicPolicy, Track};
use crate::limiter::PREROLL as LIMITER_PREROLL;
use crate::pcm::SAMPLE_RATE;

/// A jump of the play position this far past the plan (a restart, a long
/// gap in the programme timeline) starts a new timeline instead of
/// planning through the gap.
const RESTART_GAP: u64 = 600 * SAMPLE_RATE as u64;
/// Programme blocks remembered for signature cues and selection seeds.
const KEPT_BLOCKS: usize = 8;

#[derive(Debug, Clone)]
pub struct BedConfig {
    /// Crossfade length in samples (policy: 96,000).
    pub crossfade: u64,
    pub rotation: RotationPolicy,
    /// Level each track is aligned to, from its measured integrated loudness.
    pub target_lufs: f64,
    /// How far ahead of the play position tracks are requested for decoding.
    pub lookahead: u64,
    /// Hard cap on decoded PCM held by the decoder cache.
    pub max_decoded_bytes: usize,
    /// Where the play history is written (after a track actually plays).
    pub history_path: Option<PathBuf>,
    /// Signature cues and the time-of-day roles.
    pub profile: MusicProfile,
}

impl BedConfig {
    #[must_use]
    pub fn from_policy(policy: &MusicPolicy) -> Self {
        BedConfig {
            crossfade: policy.crossfade_samples,
            rotation: RotationPolicy {
                repeat_window_tracks: policy.repeat_window_tracks,
                artist_repeat_window_tracks: policy.artist_repeat_window_tracks,
            },
            target_lufs: policy.bed_lufs,
            lookahead: 30 * u64::from(SAMPLE_RATE),
            max_decoded_bytes: 512 * 1024 * 1024,
            history_path: None,
            profile: MusicProfile {
                periods: policy
                    .time_of_day
                    .iter()
                    .map(|p| (p.from_hour_utc, p.role.clone()))
                    .collect(),
            },
        }
    }
}

struct Segment {
    track: usize,
    start: u64,
    frames: u64,
    pcm: Option<Arc<Decoded>>,
    failed: bool,
    played: bool,
    /// Set when part of the segment was output as silence (underrun).
    missed: bool,
    /// Where audio resumed after an underrun; a short ramp starts here.
    join_at: Option<u64>,
}

impl Segment {
    fn end(&self) -> u64 {
        self.start + self.frames
    }
}

/// Ramp applied when a track joins late after an underrun (100 ms).
const JOIN_RAMP: u64 = 4_800;
/// Past segments kept so short backward seeks stay consistent.
const RETAINED_SEGMENTS: usize = 32;

/// The continuous music bed.
pub struct MusicBed {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    cfg: BedConfig,
    segments: VecDeque<Segment>,
    /// Persisted plays followed by everything planned since, oldest first.
    recent: Vec<(String, String)>,
    history: PlayHistory,
    played_credits: Vec<String>,
    underrun_frames: u64,
    anchor: u64,
    /// Programme blocks by index: first sample and where a signature
    /// track starts (the station identification), as the owner marks them.
    blocks: BTreeMap<u64, (u64, Option<u64>)>,
    seed_block: u64,
    seed_ordinal: u64,
    wanted: Vec<usize>,
    /// Whether any track carries the signature role.
    has_signature: bool,
}

impl MusicBed {
    /// A bed with no tracks: always silent, no thread.
    #[must_use]
    pub fn silent() -> Self {
        let policy = RotationPolicy {
            repeat_window_tracks: 12,
            artist_repeat_window_tracks: 2,
        };
        let cfg = BedConfig {
            crossfade: 96_000,
            rotation: policy,
            target_lufs: -18.0,
            lookahead: 0,
            max_decoded_bytes: 0,
            history_path: None,
            profile: MusicProfile::default(),
        };
        Self::new(Library::empty(), cfg, PlayHistory::default(), 0, false)
    }

    /// `anchor` is the absolute sample at which the first track starts.
    /// With `threaded` a helper thread decodes ahead and persists history;
    /// without it the owner calls `pump_blocking` from a non-realtime context.
    #[must_use]
    pub fn new(
        library: Library,
        cfg: BedConfig,
        history: PlayHistory,
        anchor: u64,
        threaded: bool,
    ) -> Self {
        let recent = history
            .plays
            .iter()
            .map(|p| (p.track_id.clone(), p.artist.clone()))
            .collect();
        // Fades must never overlap inside a track, whatever limits the
        // library was loaded with.
        let mut cfg = cfg;
        if let Some(shortest) = library.tracks.iter().map(|t| t.frames).min() {
            cfg.crossfade = cfg.crossfade.min(shortest.saturating_sub(1) / 2);
        }
        let has_signature = library
            .tracks
            .iter()
            .any(|t| t.roles.iter().any(|r| r == SIGNATURE_ROLE));
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner::default()),
            cv: Condvar::new(),
            library,
            target_lufs: cfg.target_lufs,
            max_decoded_bytes: cfg.max_decoded_bytes,
            history_path: cfg.history_path.clone(),
        });
        let worker = (threaded && !shared.library.tracks.is_empty()).then(|| {
            let s = Arc::clone(&shared);
            std::thread::spawn(move || {
                loop {
                    while s.pump() {}
                    let g = s.lock();
                    if g.stop {
                        break;
                    }
                    let (g, _) =
                        s.cv.wait_timeout(g, Duration::from_millis(200))
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if g.stop {
                        break;
                    }
                }
            })
        });
        MusicBed {
            shared,
            worker,
            cfg,
            segments: VecDeque::new(),
            recent,
            history,
            played_credits: Vec::new(),
            underrun_frames: 0,
            anchor,
            blocks: BTreeMap::new(),
            seed_block: u64::MAX,
            seed_ordinal: 0,
            wanted: Vec::new(),
            has_signature,
        }
    }

    #[must_use]
    pub fn library(&self) -> &Library {
        &self.shared.library
    }

    /// Frames of music that were due but not decoded in time.
    #[must_use]
    pub fn underrun_frames(&self) -> u64 {
        self.underrun_frames
    }

    /// Tracks that actually played (including history loaded at start).
    #[must_use]
    pub fn history(&self) -> &PlayHistory {
        &self.history
    }

    /// On-air credit lines for tracks that played in this process, in order
    /// of first play.
    #[must_use]
    pub fn played_credits(&self) -> &[String] {
        &self.played_credits
    }

    /// The planned timeline as `(track id, start sample, frames)`.
    #[must_use]
    pub fn timeline(&self) -> Vec<(String, u64, u64)> {
        self.segments
            .iter()
            .map(|s| {
                (
                    self.shared.library.tracks[s.track].id.clone(),
                    s.start,
                    s.frames,
                )
            })
            .collect()
    }

    /// The start sample and track sounding at `sample` (the newer one during
    /// a crossfade). Allocation-free.
    #[must_use]
    pub fn track_at(&self, sample: u64) -> Option<(u64, &Track)> {
        self.segments
            .iter()
            .rfind(|s| s.start <= sample && sample < s.end() && !s.failed)
            .map(|s| (s.start, &self.shared.library.tracks[s.track]))
    }

    /// Do all pending decode and history work on the calling thread.
    /// Never call this from the audio path.
    pub fn pump_blocking(&self) {
        while self.shared.pump() {}
    }

    /// Plan and decode everything needed to play `[first, first + frames)`.
    /// Blocking; for start-up and tests.
    pub fn prepare_blocking(&mut self, first: u64, frames: u64) {
        self.plan(first, first + frames);
        self.pump_blocking();
    }

    /// Start a track at `start`: a signature track, or one suited to the
    /// hour.
    fn push_segment(&mut self, start: u64, signature: bool) -> bool {
        let tracks = &self.shared.library.tracks;
        let role = if signature {
            Some(SIGNATURE_ROLE)
        } else {
            self.cfg.profile.role_at(start)
        };
        let eligible = role_pool(tracks, role);
        let pool: Vec<TrackKey<'_>> = eligible
            .iter()
            .map(|&i| TrackKey {
                id: &tracks[i].id,
                artist: &tracks[i].artist,
            })
            .collect();
        let recent: Vec<TrackKey<'_>> = self
            .recent
            .iter()
            .map(|(id, artist)| TrackKey { id, artist })
            .collect();
        let block_index = self.block_at(start);
        if block_index != self.seed_block {
            self.seed_block = block_index;
            self.seed_ordinal = 0;
        }
        let seed = SelectionSeed {
            block_index,
            ordinal: self.seed_ordinal,
        };
        let Some(k) = select_track(&pool, &recent, self.cfg.rotation, seed).map(|j| eligible[j])
        else {
            return false;
        };
        self.seed_ordinal += 1;
        let entry = (tracks[k].id.clone(), tracks[k].artist.clone());
        let frames = tracks[k].frames;
        self.recent.push(entry);
        if self.recent.len() > PlayHistory::MAX_PLAYS {
            self.recent.remove(0);
        }
        self.segments.push_back(Segment {
            track: k,
            start,
            frames,
            pcm: None,
            failed: false,
            played: false,
            missed: false,
            join_at: None,
        });
        true
    }

    /// Mark programme block `index`: its first absolute sample, and the
    /// sample where a signature track starts in it. Blocks last what their
    /// content needs, so the owner marks each as it is prepared; marking
    /// an index again moves it.
    pub fn mark_block(&mut self, index: u64, start: u64, signature: Option<u64>) {
        self.blocks.insert(index, (start, signature));
        while self.blocks.len() > KEPT_BLOCKS {
            self.blocks.pop_first();
        }
    }

    /// The index of the marked block holding `sample`, for selection
    /// seeds; 0 before any block is marked.
    fn block_at(&self, sample: u64) -> u64 {
        self.blocks
            .iter()
            .filter(|(_, (start, _))| *start <= sample)
            .max_by_key(|(_, (start, _))| *start)
            .map_or(0, |(index, _)| *index)
    }

    /// The first signature cue at which `last` should give way: not yet
    /// rendered (at or after `first`), inside the planning horizon, and late
    /// enough in `last` that its fade-in and the new fade-out do not meet.
    fn cue_inside(&self, last: &Segment, first: u64, horizon: u64) -> Option<u64> {
        if !self.has_signature {
            return None;
        }
        let xf = self.cfg.crossfade;
        let earliest = first.max(last.start + xf + 1);
        let latest = horizon.min(last.end().saturating_sub(xf));
        self.blocks
            .values()
            .filter_map(|(_, cue)| *cue)
            .filter(|c| (earliest..latest).contains(c))
            .min()
    }

    fn plan(&mut self, first: u64, end: u64) {
        if self.shared.library.tracks.is_empty() {
            return;
        }
        let xf = self.cfg.crossfade;
        // A jump far past the plan starts a new timeline instead of planning
        // through the gap.
        if let Some(last) = self.segments.back()
            && first > last.end() + RESTART_GAP
        {
            self.segments.clear();
            self.anchor = first;
        } else if self.segments.is_empty() && first > self.anchor + RESTART_GAP {
            self.anchor = first;
        }
        let horizon = end + self.cfg.lookahead;
        if self.segments.is_empty()
            && (horizon <= self.anchor || !self.push_segment(self.anchor, false))
        {
            return;
        }
        for _ in 0..100_000 {
            let last = self.segments.back().expect("non-empty");
            if let Some(cue) = self.cue_inside(last, first, horizon) {
                // The track playing at a forecast cue is cut short so that
                // its fade-out is the crossfade into the signature track.
                if let Some(last) = self.segments.back_mut() {
                    last.frames = cue + xf - last.start;
                }
                if !self.push_segment(cue, true) && !self.push_segment(cue, false) {
                    break;
                }
                continue;
            }
            let next = last.end() - xf;
            if next >= horizon || !self.push_segment(next, false) {
                break;
            }
        }
        // Forget segments only once more than `RETAINED_SEGMENTS` lie wholly
        // behind the limiter's history window.
        let keep_after = first.saturating_sub(LIMITER_PREROLL + xf);
        while self
            .segments
            .get(RETAINED_SEGMENTS)
            .is_some_and(|s| s.end() < keep_after)
        {
            self.segments.pop_front();
        }
        // Tell the decoder what is needed now and next.
        let mut wanted: Vec<usize> = Vec::new();
        for s in &mut self.segments {
            if s.end() <= keep_after {
                s.pcm = None;
            } else if s.start < horizon && !wanted.contains(&s.track) {
                wanted.push(s.track);
            }
        }
        if wanted != self.wanted {
            self.wanted.clone_from(&wanted);
            let mut g = self.shared.lock();
            g.wanted = wanted;
            self.shared.cv.notify_all();
        }
    }

    /// Add the bed into `out` (interleaved stereo) for frames starting at
    /// `first`. With `dry` nothing is recorded as played or underrun.
    pub(crate) fn render(&mut self, first: u64, out: &mut [f32], dry: bool) {
        let frames = (out.len() / 2) as u64;
        if frames == 0 || self.shared.library.tracks.is_empty() {
            return;
        }
        let end = first + frames;
        self.plan(first, end);
        let xf = self.cfg.crossfade;
        let mut newly_played: Vec<Play> = Vec::new();
        for seg in &mut self.segments {
            if seg.end() <= first || seg.start >= end {
                continue;
            }
            let lo = first.max(seg.start);
            let hi = end.min(seg.end());
            if seg.pcm.is_none() && !seg.failed {
                let g = self.shared.lock();
                if let Some(d) = g.decoded.get(&seg.track) {
                    if d.pcm.len() as u64 >= seg.frames * 2 {
                        seg.pcm = Some(Arc::clone(d));
                    } else {
                        seg.failed = true;
                    }
                } else if g.failed.contains(&seg.track) {
                    seg.failed = true;
                }
            }
            let Some(d) = &seg.pcm else {
                if !dry {
                    self.underrun_frames += hi - lo;
                    seg.missed = true;
                }
                continue;
            };
            if seg.missed && seg.join_at.is_none() {
                seg.join_at = Some(lo);
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "Crossfade length is converted to radians per frame for the equal-power envelope"
            )]
            let quarter = std::f64::consts::FRAC_PI_2 / xf.max(1) as f64;
            for abs in lo..hi {
                let pos = abs - seg.start;
                let mut g = d.gain;
                if pos < xf {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_precision_loss,
                        reason = "The sine fade-in is computed in f64 and applied to f32 mixer samples"
                    )]
                    let gain = (pos as f64 * quarter).sin() as f32;
                    g *= gain;
                } else if pos >= seg.frames - xf {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_precision_loss,
                        reason = "The cosine fade-out is computed in f64 and applied to f32 mixer samples"
                    )]
                    let gain = ((pos - (seg.frames - xf)) as f64 * quarter).cos() as f32;
                    g *= gain;
                }
                if let Some(j) = seg.join_at
                    && abs < j + JOIN_RAMP
                {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "The join ramp is bounded by 4800 frames, exactly representable in f32"
                    )]
                    let gain = abs.saturating_sub(j) as f32 / JOIN_RAMP as f32;
                    g *= gain;
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The stereo offset is within the output buffer because abs is below its end frame"
                )]
                let o = ((abs - first) * 2) as usize;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The segment position is bounded by the already validated stereo PCM length"
                )]
                let p = (pos * 2) as usize;
                out[o] += d.pcm[p] * g;
                out[o + 1] += d.pcm[p + 1] * g;
            }
            if !dry && !seg.played {
                seg.played = true;
                let t = &self.shared.library.tracks[seg.track];
                newly_played.push(Play {
                    track_id: t.id.clone(),
                    artist: t.artist.clone(),
                    started_sample: seg.start,
                });
                if !self.played_credits.contains(&t.credit) {
                    self.played_credits.push(t.credit.clone());
                }
            }
        }
        if !newly_played.is_empty() {
            for p in newly_played {
                self.history.push(p);
            }
            let mut g = self.shared.lock();
            g.history_out = Some(self.history.clone());
            self.shared.cv.notify_all();
        }
    }
}

impl Drop for MusicBed {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.cv.notify_all();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// Tracks that carry `role`, or every track when none does (a role is a
/// preference; rights and integrity were already checked by the library).
fn role_pool(tracks: &[Track], role: Option<&str>) -> Vec<usize> {
    let with: Vec<usize> = role.map_or_else(Vec::new, |role| {
        (0..tracks.len())
            .filter(|&i| tracks[i].roles.iter().any(|r| r == role))
            .collect()
    });
    if with.is_empty() {
        (0..tracks.len()).collect()
    } else {
        with
    }
}
