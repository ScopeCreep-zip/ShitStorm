//! Programme-level behaviour of the mixer: the live meter on its output,
//! the programme-level trim, speech withdrawal, and the music director's
//! signature cues and time-of-day roles.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use station_audio::director::PlayHistory;
use station_audio::library::{Library, MusicPolicy, sha256_hex};
use station_audio::mixer::{
    BedConfig, MixConfig, Mixer, MusicBed, SPEECH_WITHDRAW_FADE, SpeechClip,
};
use station_audio::{MusicProfile, pcm};
use station_contracts::media::AudioSource;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Test tones are computed in f64 and stored as f32 PCM"
)]
fn mono_sine(dbfs: f64, frames: usize) -> Vec<f32> {
    let amp = 10f64.powf(dbfs / 20.0);
    (0..frames)
        .map(|i| (amp * (2.0 * PI * 1_000.0 * i as f64 / 48_000.0).sin()) as f32)
        .collect()
}

fn clip(start: u64, samples: Vec<f32>) -> SpeechClip {
    SpeechClip {
        start,
        samples: Arc::from(samples),
    }
}

fn run(mixer: &mut Mixer, first: u64, frames: u64) -> Vec<f32> {
    let mut all = Vec::new();
    let mut block = vec![0.0f32; 4_800 * 2];
    let mut at = first;
    while at < first + frames {
        mixer.fill(at, &mut block);
        all.extend_from_slice(&block);
        at += 4_800;
    }
    all
}

#[test]
fn the_meter_reads_the_mixer_output_against_a_reference_level() {
    let mut mixer = Mixer::silent();
    // Centred mono speech is the same signal in both channels: a
    // -23 dBFS 1 kHz sine reads -23.0 LUFS (EBU Tech 3341 case 1).
    mixer.set_speech(vec![clip(0, mono_sine(-23.0, 20 * 48_000))]);
    run(&mut mixer, 0, 20 * 48_000);
    let reading = mixer.loudness();
    assert!((reading.integrated_lufs + 23.0).abs() <= 0.1, "{reading:?}");
    assert!((reading.short_term_lufs + 23.0).abs() <= 0.1);
    assert!((reading.true_peak_dbtp + 23.0).abs() <= 0.2);
}

#[test]
fn the_programme_level_brings_a_quiet_programme_toward_the_target() {
    let mut mixer = Mixer::silent().with_programme_level(-18.0);
    let clips = (0..2)
        .map(|n| clip(n * 30 * 48_000, mono_sine(-24.0, 30 * 48_000)))
        .collect();
    mixer.set_speech(clips);
    run(&mut mixer, 0, 60 * 48_000);
    let short_term = mixer.loudness().short_term_lufs;
    assert!((short_term + 18.0).abs() <= 1.0, "{short_term}");
    let trim = mixer.programme_trim_db();
    assert!(trim > 4.0 && trim <= 6.0, "{trim}");
}

#[test]
fn withdrawn_speech_fades_promptly_and_later_sentences_never_start() {
    let mut mixer = Mixer::silent();
    mixer.set_speech(vec![
        clip(0, vec![0.5; 96_000]),
        clip(120_000, vec![0.5; 48_000]),
    ]);
    let mut out = vec![0.0f32; 48_000 * 2];
    mixer.fill(0, &mut out);
    assert!((out[2 * 47_999] - 0.5).abs() < 1e-6, "speaking before");
    mixer.withdraw_speech(48_000);
    let mut out = vec![0.0f32; 120_000 * 2];
    mixer.fill(48_000, &mut out);
    let at = |offset: u64| out[usize::try_from(2 * offset).unwrap()];
    assert!(at(0) > 0.49, "the fade starts at the withdrawal");
    let half = SPEECH_WITHDRAW_FADE / 2;
    assert!((at(half) - 0.25).abs() < 0.01, "linear fade: {}", at(half));
    assert!(
        at(SPEECH_WITHDRAW_FADE).abs() < 1e-6,
        "silent after the fade"
    );
    assert!(
        out.iter().skip(2 * 72_000).all(|x| x.abs() < 1e-6),
        "the next sentence is withdrawn too"
    );
    mixer.set_speech(vec![clip(200_000, vec![0.5; 4_800])]);
    let mut out = vec![0.0f32; 4_800 * 2];
    mixer.fill(200_000, &mut out);
    assert!((out[0] - 0.5).abs() < 1e-6, "new speech plays again");
}

#[test]
fn speech_bus_gain_scales_every_clip_alike() {
    let mut mixer = Mixer::new(MusicBed::silent(), MixConfig::default());
    mixer.set_speech(vec![clip(0, vec![0.1; 4_800])]);
    mixer.set_speech_gain(2.0);
    let mut out = vec![0.0f32; 4_800 * 2];
    mixer.fill(0, &mut out);
    assert!((out[100] - 0.2).abs() < 1e-6);
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> TempDir {
    let dir = std::env::temp_dir().join(format!("station-programme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    TempDir(dir)
}

fn policy() -> MusicPolicy {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut p = MusicPolicy::load(&root.join("production/music/policy.json")).unwrap();
    p.crossfade_samples = 4_800;
    p
}

/// Tracks `(id, roles)` of 120,000 frames each, all approved.
fn library(dir: &Path, specs: &[(&str, &[&str])]) -> Library {
    let mut tracks = Vec::new();
    for (n, (id, roles)) in specs.iter().enumerate() {
        let tone = mono_sine(-20.0 - f64::from(u8::try_from(n).unwrap()), 120_000);
        let stereo: Vec<f32> = tone.iter().flat_map(|x| [*x, *x]).collect();
        let bytes = pcm::wav16_bytes(48_000, 2, &stereo);
        std::fs::write(dir.join(format!("{id}.wav")), &bytes).unwrap();
        tracks.push(serde_json::json!({
            "id": id, "title": id, "artist": format!("artist-{id}"), "source_url": null,
            "declared_license": "CC0-1.0", "sha256": sha256_hex(&bytes),
            "local_path": format!("{id}.wav"), "status": "approved", "roles": roles,
        }));
    }
    let path = dir.join("catalog.json");
    std::fs::write(&path, serde_json::json!({ "tracks": tracks }).to_string()).unwrap();
    let library = Library::load(&path, &policy()).unwrap();
    assert_eq!(library.tracks.len(), specs.len(), "{:?}", library.rejected);
    library
}

#[test]
fn signature_tracks_start_exactly_at_the_forecast_cues() {
    let dir = temp("signature");
    let lib = library(
        &dir.0,
        &[
            ("theme", &["signature"]),
            ("a", &["daytime"]),
            ("b", &["daytime"]),
            ("c", &["daytime"]),
        ],
    );
    let mut cfg = BedConfig::from_policy(&policy());
    cfg.lookahead = 48_000;
    cfg.profile = MusicProfile {
        periods: Vec::new(),
    };
    let mut bed = MusicBed::new(lib, cfg, PlayHistory::default(), 0, false);
    // Blocks of different lengths, each marking its station identification.
    let cues = [50_000u64, 350_000, 590_000];
    for (index, cue) in (7u64..).zip(cues) {
        bed.mark_block(index, cue - 50_000, Some(cue));
    }
    bed.prepare_blocking(0, 900_000);
    let timeline = bed.timeline();
    for cue in cues {
        let at = timeline
            .iter()
            .position(|(_, start, _)| *start == cue)
            .unwrap_or_else(|| panic!("nothing starts at {cue}: {timeline:?}"));
        assert_eq!(timeline[at].0, "theme");
        let (_, start, frames) = &timeline[at - 1];
        assert_eq!(
            start + frames,
            cue + 4_800,
            "the previous track crossfades out"
        );
    }
}

#[test]
fn outside_the_cues_the_time_of_day_role_chooses_the_tracks() {
    let dir = temp("daypart");
    let lib = library(
        &dir.0,
        &[
            ("night-1", &["overnight"]),
            ("night-2", &["overnight"]),
            ("day-1", &["daytime"]),
            ("day-2", &["daytime"]),
        ],
    );
    let mut cfg = BedConfig::from_policy(&policy());
    cfg.profile = MusicProfile {
        periods: vec![(6, "daytime".into()), (20, "overnight".into())],
    };
    let mut bed = MusicBed::new(lib, cfg, PlayHistory::default(), 0, false);
    // Sample 0 is midnight UTC: the overnight role.
    bed.prepare_blocking(0, 1_000_000);
    assert!(
        bed.timeline()
            .iter()
            .all(|(id, ..)| id.starts_with("night")),
        "{:?}",
        bed.timeline()
    );
}
