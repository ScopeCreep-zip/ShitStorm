//! Integrated programme loudness per ITU-R BS.1770 (K-weighting, 400 ms
//! blocks with 75 % overlap, absolute gate at -70 LKFS and relative gate
//! 10 LU below the absolute-gated level), for 48 kHz stereo.
//!
//! The filter coefficients are the 48 kHz values printed in the
//! Recommendation; other sample rates are not supported here. This is a
//! sample-domain measurement: it does not estimate true peak.

/// Stage 1 (high-shelf "pre-filter") and stage 2 (RLB high-pass) biquads.
pub(crate) const SHELF_B: [f64; 3] = [
    1.535_124_859_586_97,
    -2.691_696_189_406_38,
    1.198_392_810_852_85,
];
pub(crate) const SHELF_A: [f64; 2] = [-1.690_659_293_182_41, 0.732_480_774_215_85];
pub(crate) const HPF_B: [f64; 3] = [1.0, -2.0, 1.0];
pub(crate) const HPF_A: [f64; 2] = [-1.990_047_454_833_98, 0.990_072_250_366_21];

/// 100 ms at 48 kHz: the gating-block hop.
pub(crate) const HOP: u32 = 4_800;
pub(crate) const ABSOLUTE_GATE_LKFS: f64 = -70.0;
pub(crate) const RELATIVE_GATE_LU: f64 = -10.0;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Biquad {
    z1: f64,
    z2: f64,
}

impl Biquad {
    #[inline]
    pub(crate) fn run(&mut self, b: &[f64; 3], a: &[f64; 2], x: f64) -> f64 {
        // Transposed direct form II.
        let y = b[0] * x + self.z1;
        self.z1 = b[1] * x - a[0] * y + self.z2;
        self.z2 = b[2] * x - a[1] * y;
        y
    }
}

pub(crate) fn lkfs(mean_square_sum: f64) -> f64 {
    -0.691 + 10.0 * mean_square_sum.log10()
}

/// Streaming integrated-loudness meter for interleaved stereo at 48 kHz.
/// Memory grows by one `f64` per 100 ms of audio; call `reset` per programme
/// block when metering continuously.
#[derive(Debug, Clone, Default)]
pub struct Meter {
    filters: [[Biquad; 2]; 2],
    /// Sum over both channels of K-weighted squared samples in the current hop.
    acc: f64,
    acc_frames: u32,
    /// Per-hop mean square (channels summed, L and R weights are 1.0).
    hops: Vec<f64>,
}

impl Meter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Feed interleaved stereo samples. A trailing odd sample is ignored.
    pub fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.as_chunks::<2>().0 {
            for (ch, x) in frame.iter().enumerate() {
                let f = &mut self.filters[ch];
                let y = f[0].run(&SHELF_B, &SHELF_A, f64::from(*x));
                let y = f[1].run(&HPF_B, &HPF_A, y);
                self.acc += y * y;
            }
            self.acc_frames += 1;
            if self.acc_frames == HOP {
                self.hops.push(self.acc / f64::from(HOP));
                self.acc = 0.0;
                self.acc_frames = 0;
            }
        }
    }

    /// Gated integrated loudness in LUFS, or negative infinity when no block
    /// passes the gates (silence, or less than 400 ms of audio).
    #[must_use]
    pub fn integrated(&self) -> f64 {
        // A 400 ms block is four consecutive hops.
        let blocks: Vec<f64> = self
            .hops
            .windows(4)
            .map(|w| (w[0] + w[1] + w[2] + w[3]) / 4.0)
            .collect();
        let above_abs: Vec<f64> = blocks
            .into_iter()
            .filter(|z| *z > 0.0 && lkfs(*z) > ABSOLUTE_GATE_LKFS)
            .collect();
        if above_abs.is_empty() {
            return f64::NEG_INFINITY;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "The gating window count is used as the denominator of a floating-point mean"
        )]
        let mean_abs = above_abs.iter().sum::<f64>() / above_abs.len() as f64;
        let threshold = lkfs(mean_abs) + RELATIVE_GATE_LU;
        let gated: Vec<f64> = above_abs
            .into_iter()
            .filter(|z| lkfs(*z) > threshold)
            .collect();
        if gated.is_empty() {
            return f64::NEG_INFINITY;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "The gating window count is used as the denominator of a floating-point mean"
        )]
        let mean = gated.iter().sum::<f64>() / gated.len() as f64;
        lkfs(mean)
    }
}

/// Integrated loudness of a whole interleaved-stereo 48 kHz buffer.
#[must_use]
pub fn integrated_lufs(interleaved: &[f32]) -> f64 {
    let mut m = Meter::new();
    m.push(interleaved);
    m.integrated()
}

/// Integrated loudness of mono 48 kHz speech as the mixer places it: the
/// same signal on both channels.
#[must_use]
pub fn mono_integrated_lufs(mono: &[f32]) -> f64 {
    let mut m = Meter::new();
    let mut stereo = [0.0f32; 1024];
    for chunk in mono.chunks(stereo.len() / 2) {
        for (pair, x) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(chunk) {
            pair[0] = *x;
            pair[1] = *x;
        }
        m.push(&stereo[..chunk.len() * 2]);
    }
    m.integrated()
}

/// Measured speech after which the speech-bus gain holds.
const BUS_SETTLE_SECONDS: f64 = 60.0;
const BUS_RANGE_DB: f64 = 20.0;

/// The speech bus (05 "Runtime integration", step 6): one gain for every
/// sentence of the voice, from the pooled loudness of the clips measured so
/// far. Sentences are not each normalised to programme loudness, so the
/// voice keeps its own sentence-to-sentence level. The gain settles after a
/// minute of measured speech and then holds, so it does not ride the
/// programme. Clips with nothing above the gates (silence, or under
/// 400 ms) are measured but never pooled: noise is not raised.
#[derive(Debug, Clone)]
pub struct SpeechBus {
    target_lufs: f64,
    /// Seconds-weighted mean square of the pooled clips, and their seconds.
    energy: f64,
    seconds: f64,
    gain: f32,
}

impl SpeechBus {
    #[must_use]
    pub fn new(target_lufs: f64) -> Self {
        Self {
            target_lufs,
            energy: 0.0,
            seconds: 0.0,
            gain: 1.0,
        }
    }

    /// Measure a mono 48 kHz clip and pool it. Returns its integrated
    /// loudness.
    pub fn measure(&mut self, mono: &[f32]) -> f64 {
        let measured = mono_integrated_lufs(mono);
        if measured.is_finite() && self.seconds < BUS_SETTLE_SECONDS {
            #[expect(
                clippy::cast_precision_loss,
                reason = "A clip is at most 30 s, 1.44 million samples, exact in f64"
            )]
            let seconds = mono.len() as f64 / f64::from(crate::pcm::SAMPLE_RATE);
            self.energy += seconds * 10f64.powf((measured + 0.691) / 10.0);
            self.seconds += seconds;
            let pooled = lkfs(self.energy / self.seconds);
            let gain_db = (self.target_lufs - pooled).clamp(-BUS_RANGE_DB, BUS_RANGE_DB);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "The gain is computed in f64 and applied at f32 sample precision"
            )]
            let gain = 10f64.powf(gain_db / 20.0) as f32;
            self.gain = gain;
        }
        measured
    }

    /// The linear gain the mixer applies to every speech clip.
    #[must_use]
    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "The test tone truncates duration to complete 48 kHz frames and stores f32 PCM"
    )]
    fn stereo_sine(hz: f64, dbfs_l: Option<f64>, dbfs_r: Option<f64>, seconds: f64) -> Vec<f32> {
        let n = (seconds * 48_000.0) as usize;
        let amp = |d: Option<f64>| d.map_or(0.0, |d| 10f64.powf(d / 20.0));
        let (al, ar) = (amp(dbfs_l), amp(dbfs_r));
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let s = (2.0 * PI * hz * i as f64 / 48_000.0).sin();
            v.push((al * s) as f32);
            v.push((ar * s) as f32);
        }
        v
    }

    // BS.1770 defines the scale so that a 0 dBFS 997 Hz sine in one front
    // channel reads -3.01 LKFS; the same sine in both channels therefore reads
    // its peak level in dBFS (EBU Tech 3341 case 1: stereo 1 kHz sine at
    // -23.0 dBFS reads -23.0 LUFS).
    #[test]
    fn full_scale_sine_in_one_channel_reads_minus_3_01() {
        let l = integrated_lufs(&stereo_sine(997.0, Some(0.0), None, 5.0));
        assert!((l - -3.01).abs() < 0.05, "{l}");
    }

    #[test]
    fn stereo_sine_reads_its_peak_level() {
        let l = integrated_lufs(&stereo_sine(997.0, Some(-18.0), Some(-18.0), 10.0));
        assert!((l - -18.0).abs() < 0.1, "{l}");
        let l = integrated_lufs(&stereo_sine(1000.0, Some(-23.0), Some(-23.0), 20.0));
        assert!((l - -23.0).abs() < 0.1, "{l}");
        let l = integrated_lufs(&stereo_sine(997.0, Some(-18.0), None, 10.0));
        assert!((l - -21.01).abs() < 0.1, "{l}");
    }

    #[test]
    fn k_weighting_shape() {
        // The shelf rises to about +4 dB at high frequencies and is already
        // +0.69 dB at 997 Hz (the reason for the -0.691 constant), so 10 kHz
        // reads about 3.3 dB above 997 Hz. The high-pass attenuates low bass.
        let mid = integrated_lufs(&stereo_sine(997.0, Some(-20.0), Some(-20.0), 5.0));
        let high = integrated_lufs(&stereo_sine(10_000.0, Some(-20.0), Some(-20.0), 5.0));
        let low = integrated_lufs(&stereo_sine(40.0, Some(-20.0), Some(-20.0), 5.0));
        assert!((high - mid - 3.3).abs() < 0.3, "high shelf {}", high - mid);
        assert!(low - mid < -5.0, "low cut {}", low - mid);
    }

    #[test]
    fn silence_and_gating() {
        assert_eq!(
            integrated_lufs(&vec![0.0; 96_000 * 3]).to_bits(),
            f64::NEG_INFINITY.to_bits()
        );
        assert_eq!(
            integrated_lufs(&[0.1; 100]).to_bits(),
            f64::NEG_INFINITY.to_bits()
        );
        // EBU Tech 3341 case 2 style: silence around a tone must not lower
        // the reading (absolute gate), and a much quieter passage is removed
        // by the relative gate.
        let mut v = vec![0.0f32; 96_000 * 5];
        v.extend(stereo_sine(1000.0, Some(-23.0), Some(-23.0), 20.0));
        v.extend(vec![0.0f32; 96_000 * 5]);
        let l = integrated_lufs(&v);
        assert!((l - -23.0).abs() < 0.1, "{l}");
        let mut v = stereo_sine(1000.0, Some(-36.0), Some(-36.0), 10.0);
        v.extend(stereo_sine(1000.0, Some(-23.0), Some(-23.0), 60.0));
        v.extend(stereo_sine(1000.0, Some(-36.0), Some(-36.0), 10.0));
        let l = integrated_lufs(&v);
        assert!((l - -23.0).abs() < 0.1, "{l}");
    }

    #[test]
    fn streaming_matches_one_shot() {
        let v = stereo_sine(500.0, Some(-12.0), Some(-30.0), 3.0);
        let mut m = Meter::new();
        for c in v.chunks(962) {
            m.push(c);
        }
        assert_eq!(m.integrated().to_bits(), integrated_lufs(&v).to_bits());
    }
}
