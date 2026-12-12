//! The music bed's level against the speech (docs/08 "Music level"): with
//! nothing said it sits at the policy's `bed_lufs`, under the -18 LUFS
//! speech target, and the programme trim does not raise it; a gap between
//! sentences shorter than `duck_hold_samples` stays ducked, and a longer
//! one releases.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use station_audio::director::PlayHistory;
use station_audio::library::{Library, LibraryLimits, MusicPolicy, sha256_hex};
use station_audio::mixer::{BedConfig, MixConfig, Mixer, MusicBed, SpeechClip};
use station_audio::{loudness, pcm};
use station_contracts::media::AudioSource;

const SECOND: u64 = 48_000;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("station-bed-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn policy() -> MusicPolicy {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    MusicPolicy::load(&root.join("production/music/policy.json")).unwrap()
}

/// A bed of one loud 60 s sine track.
fn bed(dir: &Path, p: &MusicPolicy) -> MusicBed {
    let frames = usize::try_from(60 * SECOND).unwrap();
    let mut samples = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "The fixture sine is computed in f64 and written as f32 PCM"
        )]
        let v = (0.5 * (2.0 * std::f64::consts::PI * 997.0 * i as f64 / 48_000.0).sin()) as f32;
        samples.extend([v, v]);
    }
    let bytes = pcm::wav16_bytes(48_000, 2, &samples);
    std::fs::write(dir.join("t.wav"), &bytes).unwrap();
    let catalog = serde_json::json!({"version": 1, "tracks": [
        {"id": "t", "title": "T", "artist": "a", "declared_license": "CC0-1.0", "source_url": null,
         "sha256": sha256_hex(&bytes), "local_path": "t.wav", "status": "approved"}]});
    let cat = dir.join("catalog.json");
    std::fs::write(&cat, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let lib = Library::load_with(&cat, p, LibraryLimits::for_policy(p)).unwrap();
    let mut bed = MusicBed::new(
        lib,
        BedConfig::from_policy(p),
        PlayHistory::default(),
        0,
        false,
    );
    bed.prepare_blocking(0, 40 * SECOND);
    bed
}

fn render(m: &mut Mixer, frames: u64) -> Vec<f32> {
    let mut out = vec![0.0f32; usize::try_from(frames * 2).unwrap()];
    for (n, chunk) in out.chunks_mut(4_800 * 2).enumerate() {
        m.fill(n as u64 * 4_800, chunk);
    }
    out
}

fn lufs(out: &[f32], from: u64, to: u64) -> f64 {
    let at = |s: u64| usize::try_from(s * 2).unwrap();
    loudness::integrated_lufs(&out[at(from)..at(to)])
}

fn silent_clip(start: u64, seconds: u64) -> SpeechClip {
    SpeechClip {
        start,
        samples: Arc::from(vec![0.0f32; usize::try_from(seconds * SECOND).unwrap()]),
    }
}

#[test]
fn music_with_nothing_said_sits_at_the_bed_level_and_the_trim_holds() {
    let dir = TempDir::new("level");
    let p = policy();
    assert!(
        p.bed_lufs < p.stream_lufs,
        "{} {}",
        p.bed_lufs,
        p.stream_lufs
    );
    let mut m =
        Mixer::new(bed(&dir.0, &p), MixConfig::from_policy(&p)).with_programme_level(p.stream_lufs);
    let out = render(&mut m, 30 * SECOND);
    // Thirty seconds of music alone: ten trim updates would have raised
    // it to the speech target.
    let l = lufs(&out, 27 * SECOND, 30 * SECOND);
    assert!((l - p.bed_lufs).abs() < 0.3, "{l} LUFS");
    assert!(m.programme_trim_db().abs() < f64::EPSILON);
}

#[test]
fn a_short_gap_between_sentences_stays_ducked_and_a_long_one_releases() {
    let dir = TempDir::new("hold");
    let p = policy();
    let cfg = MixConfig::from_policy(&p);
    let mut m = Mixer::new(bed(&dir.0, &p), cfg);
    // Sentences at 2-4 s and 5.5-7.5 s (a 1.5 s gap), then 11-13 s (3.5 s).
    m.set_speech(vec![
        silent_clip(2 * SECOND, 2),
        silent_clip(11 * SECOND / 2, 2),
        silent_clip(11 * SECOND, 2),
    ]);
    let full = 10f32.powf(-10.0 / 20.0);
    for at in (4 * SECOND..11 * SECOND / 2).step_by(4_800) {
        assert!((m.duck_gain_at(at) - full).abs() < 1e-4, "{at}");
    }
    // After the second sentence the bed comes back within the release.
    let back = 15 * SECOND / 2 + cfg.duck_release;
    assert!((m.duck_gain_at(back) - 1.0).abs() < 1e-4);
    let out = render(&mut m, 14 * SECOND);
    let ducked = lufs(&out, 4 * SECOND + 2_400, 11 * SECOND / 2 - 2_400);
    assert!(
        (ducked - (p.bed_lufs + p.duck_db)).abs() < 0.3,
        "{ducked} LUFS"
    );
    let open = lufs(&out, back + 2_400, 11 * SECOND - cfg.duck_attack - 2_400);
    assert!((open - p.bed_lufs).abs() < 0.3, "{open} LUFS");
}
