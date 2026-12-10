//! 04 "Audio": the -2 dBTP ceiling is for the decoded output. Hot,
//! burst-heavy programme goes through the policy's limiter and the
//! production AAC-LC encode, and the decoded result is measured with
//! FFmpeg's BS.1770 meter, independent of the station's own.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use station_audio::{MixConfig, Mixer, MusicBed, MusicPolicy, SpeechClip};
use station_contracts::media::AudioSource;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ffmpeg() -> PathBuf {
    station_media::ffmpeg::resolve_executable(None, "ffmpeg")
        .unwrap_or_else(|err| panic!("{err}. This test needs FFmpeg installed."))
}

/// Ten seconds of material that makes codecs overshoot: full-scale squares,
/// overloaded high-frequency tones, a noise burst and isolated clicks.
fn bursts() -> Vec<f32> {
    let rate = 48_000.0f32;
    let mut seed = 0x2545_f491_u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        f32::from(u16::try_from(seed >> 16).unwrap()) / 32_768.0 - 1.0
    };
    (0u16..10)
        .flat_map(|second| (0u16..48_000).map(move |i| (second, i)))
        .map(|(second, i)| {
            let t = f32::from(i) / rate;
            match second % 5 {
                0 => {
                    if (i / 40) % 2 == 0 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                1 => 3.0 * (2.0 * std::f32::consts::PI * 9_000.0 * t).sin(),
                2 => 2.0 * (2.0 * std::f32::consts::PI * 15_500.0 * t).sin(),
                3 => 0.0,
                _ => {
                    if i % 4_801 == 0 {
                        50.0
                    } else {
                        0.0
                    }
                }
            }
        })
        .zip(std::iter::repeat_with(&mut noise))
        .enumerate()
        .map(|(n, (s, r))| {
            if (240_000..288_000).contains(&n) {
                4.0 * r
            } else {
                s
            }
        })
        .collect()
}

#[test]
fn decoded_aac_true_peak_stays_under_the_policy_ceiling() {
    let root = repo_root();
    let policy = MusicPolicy::load(&root.join("production/music/policy.json")).unwrap();
    let profile: station_contracts::TransmissionProfile = serde_json::from_str(
        &std::fs::read_to_string(root.join(station_contracts::TRANSMISSION_PATH)).unwrap(),
    )
    .unwrap();
    let mut mixer = Mixer::new(MusicBed::silent(), MixConfig::from_policy(&policy));
    mixer.set_speech(vec![SpeechClip {
        start: 48_000,
        samples: Arc::from(bursts()),
    }]);
    let mut pcm = vec![0.0f32; 12 * 48_000 * 2];
    for (n, chunk) in pcm.chunks_mut(960).enumerate() {
        mixer.fill(u64::try_from(n * 480).unwrap(), chunk);
    }

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("decoded-peak");
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("programme.f32");
    let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
    std::fs::write(&raw, bytes).unwrap();
    let encoded = dir.join("programme.m4a");
    let bitrate = format!("{}", profile.audio_bps);
    let status = Command::new(ffmpeg())
        .args(["-y", "-loglevel", "error", "-f", "f32le", "-ar", "48000"])
        .args(["-ch_layout", "stereo", "-i"])
        .arg(&raw)
        .args(["-c:a", "aac", "-profile:a", "aac_low", "-b:a", &bitrate])
        .args(["-aac_is", "0"])
        .arg(&encoded)
        .status()
        .unwrap();
    assert!(status.success());
    let out = Command::new(ffmpeg())
        .args(["-nostats", "-i"])
        .arg(&encoded)
        .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    let summary = &log[log.rfind("True peak:").expect("ebur128 summary")..];
    let peak: f64 = summary
        .split_whitespace()
        .nth(3)
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no peak in {summary}"));
    assert!(
        peak <= policy.true_peak_dbtp,
        "decoded true peak {peak} dBTP over the {} dBTP ceiling",
        policy.true_peak_dbtp
    );
    let _ = std::fs::remove_dir_all(&dir);
}
