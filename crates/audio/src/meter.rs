//! The live programme meter on the mixer output (ITU-R BS.1770, read as
//! EBU Tech 3341 describes): momentary (400 ms) and short-term (3 s)
//! loudness, gated integrated loudness since start, and true peak on a 4x
//! oversampled reconstruction. Memory is fixed when the meter is built and
//! `push` never allocates, so it runs on the audio path.
//!
//! Also here: the programme-level control, a slow bounded trim that moves
//! the programme toward the streaming target from the short-term reading.

use crate::limiter::{HISTORY, POINTS, TAPS, coefficients};
use crate::loudness::{
    ABSOLUTE_GATE_LKFS, Biquad, HOP, HPF_A, HPF_B, RELATIVE_GATE_LU, SHELF_A, SHELF_B, lkfs,
};

const MOMENTARY_HOPS: usize = 4;
const SHORT_TERM_HOPS: usize = 30;
/// Integrated loudness is kept as a histogram of 400 ms block loudness:
/// 0.01 LU bins from the absolute gate (-70 LUFS) up to +10 LUFS, each with
/// its block count and summed mean square. The gates are applied to it.
const BIN_LU: f64 = 0.01;
const BINS: usize = 8_000;

/// One reading of the meter. Loudness in LUFS, peak in dBTP; negative
/// infinity until enough signal has been measured (or for silence).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    pub momentary_lufs: f64,
    pub short_term_lufs: f64,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
}

pub struct ProgrammeMeter {
    filters: [[Biquad; 2]; 2],
    acc: f64,
    acc_frames: u32,
    /// Mean square of the most recent 100 ms hops (ring).
    hops: [f64; SHORT_TERM_HOPS],
    hop_count: u64,
    bin_blocks: Box<[u64]>,
    bin_energy: Box<[f64]>,
    taps: [[f32; TAPS]; POINTS],
    /// The last `TAPS` frames, oldest first, for the interpolated points.
    window: [[f32; 2]; TAPS],
    seen: usize,
    peak: f32,
}

impl Default for ProgrammeMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgrammeMeter {
    #[must_use]
    pub fn new() -> Self {
        Self {
            filters: [[Biquad::default(); 2]; 2],
            acc: 0.0,
            acc_frames: 0,
            hops: [0.0; SHORT_TERM_HOPS],
            hop_count: 0,
            bin_blocks: vec![0; BINS].into_boxed_slice(),
            bin_energy: vec![0.0; BINS].into_boxed_slice(),
            taps: coefficients(HISTORY),
            window: [[0.0; 2]; TAPS],
            seen: 0,
            peak: 0.0,
        }
    }

    /// Completed 100 ms hops since the meter started.
    #[must_use]
    pub fn hops(&self) -> u64 {
        self.hop_count
    }

    /// Feed interleaved stereo 48 kHz samples. A trailing odd sample is
    /// ignored.
    pub fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.as_chunks::<2>().0 {
            self.true_peak(frame[0], frame[1]);
            for (ch, x) in frame.iter().enumerate() {
                let f = &mut self.filters[ch];
                let y = f[0].run(&SHELF_B, &SHELF_A, f64::from(*x));
                let y = f[1].run(&HPF_B, &HPF_A, y);
                self.acc += y * y;
            }
            self.acc_frames += 1;
            if self.acc_frames == HOP {
                self.end_hop();
            }
        }
    }

    fn true_peak(&mut self, l: f32, r: f32) {
        let value = if l.is_finite() && r.is_finite() {
            [l, r]
        } else {
            [0.0, 0.0]
        };
        self.peak = self.peak.max(value[0].abs()).max(value[1].abs());
        self.window.copy_within(1.., 0);
        self.window[TAPS - 1] = value;
        self.seen = (self.seen + 1).min(TAPS);
        if self.seen < TAPS {
            return;
        }
        // The three interpolated points between the centre frame and the next.
        for row in &self.taps {
            for ch in 0..2 {
                let y: f32 = self.window.iter().zip(row).map(|(x, c)| x[ch] * c).sum();
                self.peak = self.peak.max(y.abs());
            }
        }
    }

    fn end_hop(&mut self) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The ring index is below SHORT_TERM_HOPS (30)"
        )]
        let slot = (self.hop_count % SHORT_TERM_HOPS as u64) as usize;
        self.hops[slot] = self.acc / f64::from(HOP);
        self.hop_count += 1;
        self.acc = 0.0;
        self.acc_frames = 0;
        let block = self.mean_square(MOMENTARY_HOPS);
        if let Some(z) = block.filter(|z| *z > 0.0) {
            let loudness = lkfs(z);
            if loudness > ABSOLUTE_GATE_LKFS {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "The loudness is above the absolute gate, so the bin is non-negative; it is capped at BINS - 1"
                )]
                let bin = (((loudness - ABSOLUTE_GATE_LKFS) / BIN_LU) as usize).min(BINS - 1);
                self.bin_blocks[bin] += 1;
                self.bin_energy[bin] += z;
            }
        }
    }

    /// Mean square of the newest `hops` hops, once that many exist.
    fn mean_square(&self, hops: usize) -> Option<f64> {
        if self.hop_count < hops as u64 {
            return None;
        }
        let ring = SHORT_TERM_HOPS as u64;
        let sum: f64 = (1..=hops as u64)
            .map(|back| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "The ring index is below SHORT_TERM_HOPS (30)"
                )]
                let slot = ((self.hop_count - back) % ring) as usize;
                self.hops[slot]
            })
            .sum();
        #[expect(clippy::cast_precision_loss, reason = "At most 30 hops are averaged")]
        let mean = sum / hops as f64;
        Some(mean)
    }

    fn loudness_of(&self, hops: usize) -> f64 {
        self.mean_square(hops)
            .filter(|z| *z > 0.0)
            .map_or(f64::NEG_INFINITY, lkfs)
    }

    /// Gated integrated loudness of everything pushed so far.
    #[must_use]
    pub fn integrated(&self) -> f64 {
        let sums = |from: usize| {
            self.bin_blocks[from..]
                .iter()
                .zip(&self.bin_energy[from..])
                .fold((0u64, 0.0f64), |(n, e), (bn, be)| (n + bn, e + be))
        };
        let (blocks, energy) = sums(0);
        if blocks == 0 {
            return f64::NEG_INFINITY;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "The block count is the denominator of a floating-point mean"
        )]
        let threshold = lkfs(energy / blocks as f64) + RELATIVE_GATE_LU;
        // Blocks in a bin are counted when the bin's centre is above the
        // relative gate.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "The bin index is clamped to 0..BINS (8,000) before conversion"
        )]
        let first = ((threshold - ABSOLUTE_GATE_LKFS) / BIN_LU - 0.5)
            .ceil()
            .clamp(0.0, BINS as f64) as usize;
        let (blocks, energy) = sums(first.min(BINS));
        if blocks == 0 {
            return f64::NEG_INFINITY;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "The block count is the denominator of a floating-point mean"
        )]
        let mean = energy / blocks as f64;
        lkfs(mean)
    }

    #[must_use]
    pub fn reading(&self) -> Loudness {
        Loudness {
            momentary_lufs: self.loudness_of(MOMENTARY_HOPS),
            short_term_lufs: self.loudness_of(SHORT_TERM_HOPS),
            integrated_lufs: self.integrated(),
            true_peak_dbtp: 20.0 * f64::from(self.peak).log10(),
        }
    }
}

/// How often, in meter hops, the programme level is reconsidered (3 s,
/// one short-term window).
pub const LEVEL_UPDATE_HOPS: u64 = 30;
/// Largest change per update, total range, and the tolerance inside which
/// the trim holds.
const LEVEL_STEP_DB: f64 = 0.5;
const LEVEL_RANGE_DB: f64 = 6.0;
const LEVEL_DEADBAND_LU: f64 = 0.5;
/// A short-term reading this far under the target is a pause or silence:
/// the trim holds rather than raise it (04: do not normalise silence).
const LEVEL_GATE_LU: f64 = 15.0;

/// Programme-level control: a trim before the limiter that follows the
/// short-term loudness toward the target by at most 0.5 dB every 3 s,
/// within +/-6 dB.
#[derive(Debug, Clone, Copy)]
pub struct ProgrammeLevel {
    pub target_lufs: f64,
    gain_db: f64,
}

impl ProgrammeLevel {
    #[must_use]
    pub fn new(target_lufs: f64) -> Self {
        Self {
            target_lufs,
            gain_db: 0.0,
        }
    }

    #[must_use]
    pub fn gain_db(&self) -> f64 {
        self.gain_db
    }

    /// Consider one short-term reading of the trimmed programme; returns
    /// the new trim in dB.
    pub fn update(&mut self, short_term_lufs: f64) -> f64 {
        let error = self.target_lufs - short_term_lufs;
        if short_term_lufs.is_finite() && error < LEVEL_GATE_LU && error.abs() > LEVEL_DEADBAND_LU {
            self.gain_db = (self.gain_db + error.clamp(-LEVEL_STEP_DB, LEVEL_STEP_DB))
                .clamp(-LEVEL_RANGE_DB, LEVEL_RANGE_DB);
        }
        self.gain_db
    }
}

#[cfg(test)]
#[path = "meter/tests.rs"]
mod tests;
