//! Reference signals from EBU Tech 3341 (loudness) and the true-peak
//! cases of the same document.

use std::f64::consts::PI;

use super::{ProgrammeLevel, ProgrammeMeter};

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "Test tones truncate their duration to whole 48 kHz frames and store f32 PCM"
)]
fn stereo_sine(hz: f64, dbfs: f64, seconds: f64) -> Vec<f32> {
    let amp = 10f64.powf(dbfs / 20.0);
    (0..(seconds * 48_000.0) as usize)
        .flat_map(|i| {
            let s = (amp * (2.0 * PI * hz * i as f64 / 48_000.0).sin()) as f32;
            [s, s]
        })
        .collect()
}

fn metered(signal: &[f32]) -> ProgrammeMeter {
    let mut meter = ProgrammeMeter::new();
    // Odd-sized pushes: the reading must not depend on block size.
    for chunk in signal.chunks(1_922) {
        meter.push(chunk);
    }
    meter
}

#[test]
fn tech_3341_case_1_and_2_stereo_sine_reads_its_level_on_every_scale() {
    for level in [-23.0, -33.0] {
        let reading = metered(&stereo_sine(1_000.0, level, 20.0)).reading();
        for (name, value) in [
            ("momentary", reading.momentary_lufs),
            ("short-term", reading.short_term_lufs),
            ("integrated", reading.integrated_lufs),
        ] {
            assert!((value - level).abs() <= 0.1, "{name} {value} for {level}");
        }
    }
}

#[test]
fn tech_3341_case_3_and_4_the_gates_remove_quiet_and_silent_passages() {
    let mut signal = stereo_sine(1_000.0, -36.0, 10.0);
    signal.extend(stereo_sine(1_000.0, -23.0, 60.0));
    signal.extend(stereo_sine(1_000.0, -36.0, 10.0));
    let integrated = metered(&signal).integrated();
    assert!((integrated + 23.0).abs() <= 0.1, "{integrated}");

    let mut signal = vec![0.0f32; 96_000 * 5];
    signal.extend(stereo_sine(1_000.0, -23.0, 20.0));
    signal.extend(vec![0.0f32; 96_000 * 5]);
    let reading = metered(&signal).reading();
    assert!((reading.integrated_lufs + 23.0).abs() <= 0.1, "{reading:?}");
    assert!(
        reading.momentary_lufs.is_infinite(),
        "momentary reads silence after the tone"
    );
}

#[test]
fn the_meter_agrees_with_the_one_shot_measurement() {
    let mut signal = stereo_sine(500.0, -14.0, 7.0);
    signal.extend(stereo_sine(3_000.0, -30.0, 9.0));
    let live = metered(&signal).integrated();
    let once = crate::loudness::integrated_lufs(&signal);
    assert!((live - once).abs() < 0.02, "{live} vs {once}");
}

#[test]
fn nothing_is_read_before_the_windows_fill_or_for_silence() {
    let meter = metered(&stereo_sine(1_000.0, -23.0, 2.0));
    let reading = meter.reading();
    assert!(reading.momentary_lufs.is_finite());
    assert!(
        reading.short_term_lufs.is_infinite(),
        "short-term needs 3 s"
    );
    let silent = metered(&vec![0.0; 96_000 * 4]).reading();
    assert!(silent.integrated_lufs.is_infinite() && silent.integrated_lufs < 0.0);
    assert!(silent.true_peak_dbtp.is_infinite() && silent.true_peak_dbtp < 0.0);
}

/// A sine at a quarter of the sample rate sampled 45 degrees off its
/// crests: every sample is 3.01 dB below the true peak (Tech 3341 true-peak
/// cases use such inter-sample peaks).
fn quarter_rate_sine(amplitude: f32, frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|n| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "The phase index is reduced modulo 4 before conversion"
            )]
            let phase = (n % 4) as f32;
            let s = amplitude
                * (std::f32::consts::FRAC_PI_4 + std::f32::consts::FRAC_PI_2 * phase).sin();
            [s, s]
        })
        .collect()
}

#[test]
fn true_peak_sees_the_peaks_between_samples() {
    let signal = quarter_rate_sine(0.5, 48_000);
    let sample_peak = signal.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let true_peak = metered(&signal).reading().true_peak_dbtp;
    let sample_db = 20.0 * f64::from(sample_peak).log10();
    assert!((sample_db + 9.03).abs() < 0.05, "samples at {sample_db}");
    // Tech 3341 tolerance for true peak: +0.2 / -0.4 dB of -6.02 dBTP.
    assert!(
        (-6.42..=-5.82).contains(&true_peak),
        "true peak {true_peak} dBTP"
    );
}

#[test]
fn programme_level_moves_slowly_toward_the_target_and_holds_in_silence() {
    let mut level = ProgrammeLevel::new(-18.0);
    assert!((level.update(-21.0) - 0.5).abs() < 1e-9, "one bounded step");
    for _ in 0..20 {
        level.update(-21.0 + level.gain_db());
    }
    assert!((level.gain_db() - 2.5).abs() < 0.51, "{}", level.gain_db());
    let held = level.gain_db();
    assert!(
        (level.update(-18.2) - held).abs() < 1e-9,
        "inside tolerance"
    );
    assert!(
        (level.update(f64::NEG_INFINITY) - held).abs() < 1e-9,
        "silence"
    );
    assert!((level.update(-45.0) - held).abs() < 1e-9, "a pause");
    for _ in 0..100 {
        level.update(-5.0);
    }
    assert!((level.gain_db() + 6.0).abs() < 1e-9, "bounded at -6 dB");
}
