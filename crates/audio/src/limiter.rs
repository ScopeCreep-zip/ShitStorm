//! The programme limiter, on true peaks.
//!
//! Peaks are detected on an 8x oversampled reconstruction: seven
//! interpolated points between every pair of samples, from a 32-tap
//! Lanczos-windowed sinc per phase. That is finer and longer than the
//! BS.1770 Annex 2 meter (4x, 12 taps, kept for `ProgrammeMeter`), because
//! the short filter under-reads inter-sample peaks of material near Nyquist
//! by several dB (alternating runs in noise), and the limiter's output is
//! what the decoded ceiling is measured on. The gain at a sample covers the
//! inter-sample peaks on both sides of it, so the reconstructed waveform
//! stays under the ceiling, not just the samples. That needs 31 samples of
//! the future (`LOOKAHEAD`, 0.65 ms); the mixer renders them ahead of each
//! block.
//!
//! Attack is instant and release linear in amplitude, as before. The state
//! after `PREROLL` samples depends only on those samples, which is what lets
//! the mixer rebuild it after a seek.

/// Samples before and after an interval its reconstruction uses.
const DETECT_HISTORY: usize = 15;
const DETECT_FUTURE: usize = 16;
const DETECT_TAPS: usize = DETECT_HISTORY + 1 + DETECT_FUTURE;
/// Frames of the future the limiter needs to limit a sample.
pub const LOOKAHEAD: usize = DETECT_HISTORY + DETECT_FUTURE;
/// Interpolated points between two samples in the limiter (8x).
const DETECT_POINTS: usize = 7;
/// The BS.1770 Annex 2 true-peak meter's filter: 4x, 12 taps per phase.
pub(crate) const HISTORY: usize = 5;
pub(crate) const TAPS: usize = 12;
pub(crate) const POINTS: usize = 3;
/// Pre-limiter samples are clamped to this magnitude, which bounds how far
/// back the limiter's state can depend on its input.
pub const INPUT_CLAMP: f32 = 4.0;
pub const RELEASE: u32 = 9_600;
/// Bound on the detector's gain (the largest sum of absolute taps of a
/// phase is 2.6), so a peak estimate never exceeds `INPUT_CLAMP` times it.
/// The estimate is not clamped further: capping it would let the largest
/// inter-sample peaks through.
const DETECT_GAIN_BOUND: f32 = 3.0;
/// Samples of history that fully determine the limiter state.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The input clamp times the detector gain bound is the exact positive integer 12"
)]
pub const PREROLL: u64 =
    ((INPUT_CLAMP * DETECT_GAIN_BOUND) as u64) * (RELEASE as u64) + 16 + DETECT_TAPS as u64;

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Filter taps are small integers and fractions evaluated in f64 and stored at sample precision"
)]
/// Per phase, `T` taps of a Lanczos-windowed sinc interpolating `P` points
/// between sample `history` and the next.
pub(crate) fn coefficients<const T: usize, const P: usize>(history: usize) -> [[f32; T]; P] {
    let sinc = |x: f64| {
        if x.abs() < 1e-12 {
            1.0
        } else {
            let px = std::f64::consts::PI * x;
            px.sin() / px
        }
    };
    let window = (T / 2) as f64;
    let mut table = [[0.0f32; T]; P];
    for (p, row) in table.iter_mut().enumerate() {
        let fraction = (p + 1) as f64 / (P + 1) as f64;
        let mut taps = [0.0f64; T];
        for (k, tap) in taps.iter_mut().enumerate() {
            let t = fraction - (k as f64 - history as f64);
            *tap = if t.abs() < window {
                sinc(t) * sinc(t / window)
            } else {
                0.0
            };
        }
        let sum: f64 = taps.iter().sum();
        for (out, tap) in row.iter_mut().zip(taps) {
            *out = (tap / sum) as f32;
        }
    }
    table
}

fn clean(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-INPUT_CLAMP, INPUT_CLAMP)
    } else {
        0.0
    }
}

pub struct TruePeakLimiter {
    ceiling: f32,
    delta: f32,
    env: f32,
    /// Peak estimates of the `DETECT_TAPS` intervals whose reconstruction
    /// involves the sample being limited (ring, next slot at `slot`).
    peaks: [f32; DETECT_TAPS],
    slot: usize,
    taps: [[f32; DETECT_TAPS]; DETECT_POINTS],
    work: Vec<[f32; 2]>,
}

impl TruePeakLimiter {
    #[must_use]
    pub fn new(ceiling: f32, release: u32) -> Self {
        #[expect(
            clippy::cast_precision_loss,
            reason = "The limiter release is converted to the f32 amplitude step applied to each sample"
        )]
        let delta = 1.0 / release.max(1) as f32;
        Self {
            ceiling,
            delta,
            env: 0.0,
            peaks: [0.0; DETECT_TAPS],
            slot: 0,
            taps: coefficients(DETECT_HISTORY),
            work: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
        self.peaks = [0.0; DETECT_TAPS];
        self.slot = 0;
    }

    /// Limit interleaved stereo `buf` in place (or, without `write`, only
    /// advance the state). `ahead` holds the `LOOKAHEAD` frames that follow.
    ///
    /// The reconstruction between samples `j` and `j + 1` uses samples
    /// `j - DETECT_HISTORY ..= j + DETECT_FUTURE`, so a sample's gain must
    /// already cover every interval up to `DETECT_HISTORY` ahead of it: the
    /// envelope holds the largest of those peaks, and only then releases.
    pub fn process(&mut self, buf: &mut [f32], ahead: &[f32; LOOKAHEAD * 2], write: bool) {
        let frames = buf.len() / 2;
        self.work.clear();
        self.work.extend(
            buf.as_chunks::<2>()
                .0
                .iter()
                .map(|f| [clean(f[0]), clean(f[1])]),
        );
        self.work.extend(
            ahead
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| [clean(f[0]), clean(f[1])]),
        );
        for i in 0..frames {
            // The interval DETECT_HISTORY samples ahead of sample i.
            let window = &self.work[i..=i + LOOKAHEAD];
            let [l, r] = window[DETECT_HISTORY];
            let mut peak = l.abs().max(r.abs());
            for row in &self.taps {
                for ch in 0..2 {
                    let y: f32 = window.iter().zip(row).map(|(x, c)| x[ch] * c).sum();
                    peak = peak.max(y.abs());
                }
            }
            self.peaks[self.slot] = peak;
            self.slot = (self.slot + 1) % DETECT_TAPS;
            let held = self.peaks.iter().copied().fold(0.0, f32::max);
            self.env = held.max(self.env - self.delta);
            if write {
                let g = if self.env > self.ceiling {
                    self.ceiling / self.env
                } else {
                    1.0
                };
                let [l, r] = self.work[i];
                buf[2 * i] = (l * g).clamp(-self.ceiling, self.ceiling);
                buf[2 * i + 1] = (r * g).clamp(-self.ceiling, self.ceiling);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_detector_gain_stays_within_the_bound_preroll_assumes() {
        let taps: [[f32; DETECT_TAPS]; DETECT_POINTS] = coefficients(DETECT_HISTORY);
        let worst = taps
            .iter()
            .map(|row| row.iter().map(|c| c.abs()).sum::<f32>())
            .fold(0.0, f32::max);
        assert!(worst <= DETECT_GAIN_BOUND, "{worst}");
    }
}
