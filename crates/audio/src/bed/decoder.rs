//! The bed's background decoder: decodes wanted tracks and writes the play
//! history off the audio path.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use crate::director::PlayHistory;
use crate::library::Library;
use crate::loudness;

/// A decoded track and the static gain that aligns it to the target level.
pub(super) struct Decoded {
    pub(super) pcm: Vec<f32>,
    pub(super) gain: f32,
}

#[derive(Default)]
pub(super) struct Inner {
    pub(super) decoded: HashMap<usize, Arc<Decoded>>,
    pub(super) failed: HashSet<usize>,
    /// Track indices the bed needs, most urgent first.
    pub(super) wanted: Vec<usize>,
    pub(super) history_out: Option<PlayHistory>,
    pub(super) stop: bool,
}

pub(super) struct Shared {
    pub(super) inner: Mutex<Inner>,
    pub(super) cv: Condvar,
    pub(super) library: Library,
    pub(super) target_lufs: f64,
    pub(super) max_decoded_bytes: usize,
    pub(super) history_path: Option<PathBuf>,
}

impl Shared {
    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// One unit of background work: persist history, or decode one wanted
    /// track. The lock is never held across file I/O or decoding.
    pub(super) fn pump(&self) -> bool {
        let (job, history) = {
            let mut g = self.lock();
            let wanted = g.wanted.clone();
            g.decoded.retain(|k, _| wanted.contains(k));
            let mut job = wanted
                .iter()
                .copied()
                .find(|t| !g.decoded.contains_key(t) && !g.failed.contains(t));
            if let Some(t) = job {
                let used: usize = g.decoded.values().map(|d| d.pcm.len() * 4).sum();
                let need = usize::try_from(self.library.tracks[t].frames)
                    .unwrap_or(usize::MAX)
                    .saturating_mul(8);
                if need > self.max_decoded_bytes.saturating_sub(used) {
                    if g.decoded.is_empty() {
                        g.failed.insert(t);
                    }
                    job = None;
                }
            }
            (job, g.history_out.take())
        };
        if let (Some(h), Some(path)) = (&history, &self.history_path) {
            let _ = h.save(path);
        }
        if let Some(t) = job {
            let result = self.library.decode(&self.library.tracks[t]).map(|pcm| {
                let measured = loudness::integrated_lufs(&pcm);
                // Silence (nothing above the gate) is left alone: never gain up noise.
                let gain_db = if measured.is_finite() {
                    (self.target_lufs - measured).clamp(-40.0, 12.0)
                } else {
                    0.0
                };
                #[expect(clippy::cast_possible_truncation, reason = "The loudness gain is calculated in f64 and stored at the mixer sample precision")]
                let gain = 10f64.powf(gain_db / 20.0) as f32;
                Arc::new(Decoded { pcm, gain })
            });
            let mut g = self.lock();
            match result {
                Ok(d) => {
                    g.decoded.insert(t, d);
                }
                Err(_) => {
                    g.failed.insert(t);
                }
            }
        }
        job.is_some() || history.is_some()
    }
}
