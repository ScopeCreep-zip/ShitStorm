//! The limiter holds reconstructed (true) peaks under the ceiling, and
//! speech clips share one measured speech-bus gain.

use std::sync::Arc;

use station_audio::loudness::{SpeechBus, mono_integrated_lufs};
use station_audio::{MixConfig, Mixer, SpeechClip};
use station_contracts::media::AudioSource;

/// A sine at a quarter of the sample rate, sampled 45 degrees off its
/// crests: every sample is at 0.707 of the waveform's true peak.
fn quarter_rate_sine(amplitude: f32, frames: usize) -> Vec<f32> {
    [0u8, 1, 2, 3]
        .iter()
        .map(|q| {
            amplitude
                * (std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_2 * f32::from(*q)).sin()
        })
        .cycle()
        .take(frames)
        .collect()
}

/// Peak of the band-limited reconstruction, by 16x windowed-sinc
/// interpolation over 64 neighbours: an independent measurement.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "Sample indices in these fixtures are below 2^20 and the measured peak is reported at sample precision"
)]
fn reconstructed_peak(signal: &[f32]) -> f32 {
    let sinc = |x: f64| {
        if x.abs() < 1e-9 {
            1.0
        } else {
            (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
        }
    };
    let mut peak = 0.0f64;
    for i in 64..signal.len() - 64 {
        for step in 0..16 {
            let t = i as f64 + f64::from(step) / 16.0;
            let mut y = 0.0;
            for (k, x) in signal.iter().enumerate().take(i + 64).skip(i - 63) {
                let d = t - k as f64;
                y += f64::from(*x) * sinc(d) * sinc(d / 64.0);
            }
            peak = peak.max(y.abs());
        }
    }
    peak as f32
}

#[test]
fn inter_sample_peaks_are_limited_to_the_ceiling() {
    let ceiling = MixConfig::default().ceiling;
    let speech = quarter_rate_sine(0.95, 48_000);
    let sample_peak = speech.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(sample_peak < ceiling, "every sample is under the ceiling");
    assert!(reconstructed_peak(&speech) > 0.9, "the waveform is not");

    let mut mixer = Mixer::silent();
    mixer.set_speech(vec![SpeechClip {
        start: 0,
        samples: Arc::from(speech),
    }]);
    let mut out = vec![0.0f32; 2 * 24_000];
    for (block, chunk) in out.chunks_mut(2 * 1_600).enumerate() {
        mixer.fill(block as u64 * 1_600, chunk);
    }
    let left: Vec<f32> = out.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
    let peak = reconstructed_peak(&left[1_000..]);
    assert!(
        peak <= ceiling * 1.012,
        "true peak {peak} over ceiling {ceiling} (+0.1 dB)"
    );
}

#[test]
fn limiting_is_independent_of_block_size_and_seeks() {
    let speech = quarter_rate_sine(1.5, 30_000);
    let render = |sizes: &[usize]| {
        let mut mixer = Mixer::silent();
        mixer.set_speech(vec![SpeechClip {
            start: 100,
            samples: Arc::from(speech.clone()),
        }]);
        let mut out = Vec::new();
        let mut at = 5_000u64;
        for size in sizes.iter().cycle().take(40) {
            let mut buf = vec![0.0f32; size * 2];
            mixer.fill(at, &mut buf);
            out.extend(buf);
            at += *size as u64;
        }
        out
    };
    let a = render(&[480]);
    let b = render(&[7, 1_600, 333]);
    let n = a.len().min(b.len());
    assert!(
        a[..n]
            .iter()
            .zip(&b[..n])
            .all(|(x, y)| x.to_bits() == y.to_bits())
    );
}

fn tone(amplitude: f64, frames: u32) -> Vec<f32> {
    (0..frames)
        .map(|n| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "A test tone computed in f64 and stored at sample precision"
            )]
            let x = (amplitude
                * (f64::from(n) * 2.0 * std::f64::consts::PI * 997.0 / 48_000.0).sin())
                as f32;
            x
        })
        .collect()
}

#[test]
fn sentences_share_one_speech_bus_gain_instead_of_each_being_normalised() {
    // Two sentences 6 dB apart, as a voice delivers them.
    let soft = tone(0.02, 96_000);
    let firm = tone(0.04, 96_000);
    let mut bus = SpeechBus::new(-18.0);
    assert_eq!(
        bus.gain().to_bits(),
        1.0f32.to_bits(),
        "nothing measured yet"
    );
    let soft_lufs = bus.measure(&soft);
    let firm_lufs = bus.measure(&firm);
    assert!((firm_lufs - soft_lufs - 6.02).abs() < 0.05);
    let gain = bus.gain();
    let level = |clip: &[f32]| {
        let scaled: Vec<f32> = clip.iter().map(|x| x * gain).collect();
        mono_integrated_lufs(&scaled)
    };
    let (soft_after, firm_after) = (level(&soft), level(&firm));
    assert!(
        (firm_after - soft_after - 6.02).abs() < 0.05,
        "the voice keeps its sentence-to-sentence level: {soft_after} {firm_after}"
    );
    // The pool (equal durations: the power mean) sits on the bus target.
    let pooled =
        10.0 * f64::midpoint(10f64.powf(soft_after / 10.0), 10f64.powf(firm_after / 10.0)).log10();
    assert!((pooled + 18.0).abs() < 0.1, "{pooled}");
    // Silence is measured but never moves the bus.
    assert!(bus.measure(&vec![0.0; 96_000]).is_infinite());
    assert_eq!(bus.gain().to_bits(), gain.to_bits());
}
