//! End-to-end tests of the library gate, music bed and mixer using small
//! synthetic libraries written to a temporary directory.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use station_audio::director::PlayHistory;
use station_audio::library::{Library, LibraryLimits, MusicPolicy, Rejection, sha256_hex};
use station_audio::mixer::{BedConfig, MixConfig, Mixer, MusicBed, SpeechClip};
use station_audio::{loudness, pcm};
use station_contracts::media::AudioSource;
use station_contracts::scene::SpeechCue;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let p =
            std::env::temp_dir().join(format!("station-audio-{}-{tag}-{n}", std::process::id()));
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

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn policy() -> MusicPolicy {
    MusicPolicy::load(&repo_root().join("production/music/policy.json")).unwrap()
}

/// The production policy with a short crossfade so tests can use short tracks.
fn short_policy(crossfade: u64) -> MusicPolicy {
    let mut p = policy();
    p.crossfade_samples = crossfade;
    p
}

fn sine_stereo(hz: f64, amp: f64, frames: usize) -> Vec<f32> {
    let mut v = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            reason = "The fixture sine is computed in f64 and written as f32 PCM"
        )]
        let s = (amp * (2.0 * PI * hz * i as f64 / 48_000.0).sin()) as f32;
        v.push(s);
        v.push(s);
    }
    v
}

struct Spec<'a> {
    id: &'a str,
    artist: &'a str,
    hz: f64,
    frames: usize,
}

/// Write sine WAVs and an all-approved catalog; returns the catalog path.
fn write_library(dir: &Path, specs: &[Spec<'_>]) -> PathBuf {
    let mut tracks = Vec::new();
    for s in specs {
        let bytes = pcm::wav16_bytes(48_000, 2, &sine_stereo(s.hz, 0.25, s.frames));
        std::fs::write(dir.join(format!("{}.wav", s.id)), &bytes).unwrap();
        tracks.push(serde_json::json!({
            "id": s.id, "title": format!("Title {}", s.id), "artist": s.artist,
            "source_url": null, "declared_license": "CC0-1.0",
            "sha256": sha256_hex(&bytes), "local_path": format!("{}.wav", s.id),
            "status": "approved", "credit_text": format!("\"Title {}\" by {} (CC0)", s.id, s.artist),
        }));
    }
    let path = dir.join("catalog.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"version": 1, "tracks": tracks})).unwrap(),
    )
    .unwrap();
    path
}

fn three_track_bed(dir: &Path, crossfade: u64, anchor: u64) -> MusicBed {
    let p = short_policy(crossfade);
    let cat = write_library(
        dir,
        &[
            Spec {
                id: "a",
                artist: "x",
                hz: 220.0,
                frames: 30_000,
            },
            Spec {
                id: "b",
                artist: "y",
                hz: 330.0,
                frames: 36_000,
            },
            Spec {
                id: "c",
                artist: "z",
                hz: 440.0,
                frames: 33_000,
            },
        ],
    );
    let lib = Library::load(&cat, &p).unwrap();
    assert_eq!(lib.tracks.len(), 3, "{:?}", lib.rejected);
    MusicBed::new(
        lib,
        BedConfig::from_policy(&p),
        PlayHistory::default(),
        anchor,
        false,
    )
}

fn fill_in_blocks(m: &mut Mixer, first: u64, frames: usize, block: usize) -> Vec<f32> {
    let mut out = vec![9.0f32; frames * 2];
    let mut done = 0;
    while done < frames {
        let n = block.min(frames - done);
        m.fill(first + done as u64, &mut out[done * 2..(done + n) * 2]);
        done += n;
    }
    out
}

#[test]
fn production_library_loads_every_fetched_track_and_plays_music() {
    let p = policy();
    let catalog = repo_root().join("production/music/catalog.json");
    let lib = Library::load(&catalog, &p).unwrap();
    if !repo_root().join("production/music/tracks").is_dir() {
        // Fresh checkout before tools/fetch-music.py: nothing plays.
        assert_eq!(lib.tracks, []);
        return;
    }
    assert_eq!(lib.rejected, Vec::new(), "tracks not playable");
    assert!(lib.tracks.len() >= 60, "library target is 60-100 tracks");
    let bed = MusicBed::new(
        lib,
        BedConfig::from_policy(&p),
        PlayHistory::default(),
        0,
        false,
    );
    let mut m = Mixer::new(bed, MixConfig::from_policy(&p));
    // Ten seconds in, the bed is playing a real track under the limiter.
    m.bed_mut().prepare_blocking(480_000, 48_000);
    let mut out = vec![0.0f32; 96_000];
    m.fill(480_000, &mut out);
    let peak = out.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(peak > 0.01, "music bed is silent (peak {peak})");
    assert!(
        peak <= 10f32.powf(-2.0 / 20.0) + 1e-4,
        "limiter ceiling exceeded: {peak}"
    );
    assert_eq!(m.music_credits().len(), 1, "the playing track is credited");
}

#[test]
fn silent_mixer_outputs_exact_silence() {
    let mut m = Mixer::silent();
    let mut odd = [7.0f32; 9];
    m.fill(5, &mut odd);
    assert!(odd.iter().all(|s| *s == 0.0));
}

#[test]
fn production_catalog_carries_the_reviewed_corrections() {
    let v: serde_json::Value = serde_json::from_slice(
        &std::fs::read(repo_root().join("production/music/catalog.json")).unwrap(),
    )
    .unwrap();
    let tracks = v["tracks"].as_array().unwrap();
    assert!(tracks.len() > 14, "the design's 14 plus station additions");
    let get = |id: &str| tracks.iter().find(|t| t["id"] == id).unwrap();
    for t in tracks {
        assert!(
            t["credit_text"]
                .as_str()
                .is_some_and(|c| c.contains(t["title"].as_str().unwrap()))
        );
        assert!(
            t["licence_url"]
                .as_str()
                .is_some_and(|u| u.starts_with("https://creativecommons.org/"))
        );
        assert!(
            !t["title"].as_str().unwrap().contains('\u{2013}'),
            "en dash in title"
        );
    }
    for id in ["smooth-jazz-night", "smooth-sailing", "thorns-of-omar-v2"] {
        assert_eq!(
            get(id)["source_url"],
            "https://audionautix.com/free-music/jazz-funk"
        );
    }
    assert_eq!(
        get("local-forecast-slower")["title"],
        "Local Forecast - Slower"
    );
    assert_eq!(get("airport-lounge")["reported_duration_seconds"], 308);
    assert_eq!(get("george-street-shuffle")["reported_bpm"], 153);
    assert_eq!(
        get("elevator-music")["artist"],
        "Alex McCulloch (Pro Sensory)"
    );
    assert_eq!(get("bossa-nova")["style_mismatch"], "chiptune");
    assert_eq!(get("smooth-sailing")["source_file"], "SmoothSailing.mp3");
}

#[test]
fn integrity_failures_exclude_tracks() {
    let dir = TempDir::new("gate");
    let p = short_policy(2_400);
    let good = pcm::wav16_bytes(48_000, 2, &sine_stereo(440.0, 0.25, 12_000));
    let short = pcm::wav16_bytes(48_000, 2, &sine_stereo(440.0, 0.25, 4_000));
    let mp3 = b"ID3\x04\x00\x00\x00\x00\x00\x00not really audio".to_vec();
    for (name, bytes) in [
        ("good.wav", &good),
        ("short.wav", &short),
        ("fake.wav", &mp3),
        ("mono.wav", &good),
    ] {
        std::fs::write(dir.0.join(name), bytes).unwrap();
    }
    std::fs::write(dir.0.join("../station-audio-outside.wav"), &good).unwrap();
    let rec = |id: &str, status: &str, lic: &str, path: Option<&str>, sha: Option<String>| {
        serde_json::json!({"id": id, "title": id, "artist": "a", "source_url": null,
            "declared_license": lic, "sha256": sha, "local_path": path, "status": status})
    };
    let h = |b: &[u8]| Some(sha256_hex(b));
    let catalog = serde_json::json!({"version": 1, "tracks": [
        rec("ok", "approved", "CC0-1.0", Some("good.wav"), h(&good)),
        rec("ok", "approved", "CC0-1.0", Some("good.wav"), h(&good)),
        // Status and licence fields do not gate playback.
        rec("candidate", "candidate_not_acquired", "CC0-1.0", Some("good.wav"), h(&good)),
        rec("nofile", "approved", "CC0-1.0", None, h(&good)),
        rec("missing", "approved", "CC0-1.0", Some("absent.wav"), h(&good)),
        rec("nohash", "approved", "CC0-1.0", Some("good.wav"), None),
        rec("badhash", "approved", "CC-BY-4.0", Some("good.wav"), Some("0".repeat(64))),
        rec("escape", "approved", "CC0-1.0", Some("../station-audio-outside.wav"), h(&good)),
        rec("absolute", "approved", "CC0-1.0", Some("/etc/hosts"), h(&good)),
        rec("mp3", "approved", "CC0-1.0", Some("fake.wav"), h(&mp3)),
        rec("short", "approved", "CC0-1.0", Some("short.wav"), h(&short)),
    ]});
    let cat = dir.0.join("catalog.json");
    std::fs::write(&cat, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let lib = Library::load(&cat, &p).unwrap();
    let _ = std::fs::remove_file(dir.0.join("../station-audio-outside.wav"));
    assert_eq!(
        lib.tracks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["candidate", "ok"]
    );
    let why = |id: &str| {
        lib.rejected
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, r)| r.clone())
            .unwrap()
    };
    assert_eq!(why("ok"), Rejection::DuplicateId);
    assert_eq!(why("nofile"), Rejection::NoLocalFile);
    assert_eq!(why("missing"), Rejection::MissingFile);
    assert_eq!(why("nohash"), Rejection::NoHash);
    assert_eq!(why("badhash"), Rejection::HashMismatch);
    assert_eq!(why("escape"), Rejection::UnsafePath);
    assert_eq!(why("absolute"), Rejection::UnsafePath);
    assert!(matches!(why("mp3"), Rejection::Undecodable(_)));
    assert_eq!(why("short"), Rejection::TooShort);

    // A file altered after load is refused at decode time and plays as silence.
    let track = lib.tracks[0].clone();
    assert!(lib.decode(&track).is_ok());
    std::fs::write(
        dir.0.join("good.wav"),
        pcm::wav16_bytes(48_000, 2, &sine_stereo(441.0, 0.25, 12_000)),
    )
    .unwrap();
    assert_eq!(lib.decode(&track), Err(Rejection::HashMismatch));
    let mut bed = MusicBed::new(
        lib,
        BedConfig::from_policy(&p),
        PlayHistory::default(),
        0,
        false,
    );
    bed.prepare_blocking(0, 4_800);
    let mut m = Mixer::new(bed, MixConfig::from_policy(&p));
    let out = fill_in_blocks(&mut m, 0, 4_800, 480);
    assert!(out.iter().all(|s| *s == 0.0));
    assert_eq!(m.music_credits(), Vec::<String>::new());
}

/// Minimal FLAC writer (16-bit, verbatim subframes) so the FLAC path is
/// exercised without shipping a binary fixture.
fn flac16(sample_rate: u32, channels: u16, interleaved: &[i16]) -> Vec<u8> {
    fn crc8(data: &[u8]) -> u8 {
        let mut c = 0u8;
        for b in data {
            c ^= b;
            for _ in 0..8 {
                c = if c & 0x80 != 0 {
                    (c << 1) ^ 0x07
                } else {
                    c << 1
                };
            }
        }
        c
    }
    fn crc16(data: &[u8]) -> u16 {
        let mut c = 0u16;
        for b in data {
            c ^= u16::from(*b) << 8;
            for _ in 0..8 {
                c = if c & 0x8000 != 0 {
                    (c << 1) ^ 0x8005
                } else {
                    c << 1
                };
            }
        }
        c
    }
    const BLOCK: usize = 4096;
    let frames = interleaved.len() / channels as usize;
    let mut out = b"fLaC".to_vec();
    out.extend([0x80, 0, 0, 34]);
    out.extend((u16::try_from(BLOCK).unwrap()).to_be_bytes());
    out.extend((u16::try_from(BLOCK).unwrap()).to_be_bytes());
    out.extend([0u8; 6]);
    let packed: u64 = (u64::from(sample_rate) << 44)
        | ((u64::from(channels) - 1) << 41)
        | (15u64 << 36)
        | frames as u64;
    out.extend(packed.to_be_bytes());
    out.extend([0u8; 16]);
    for (n, block) in interleaved.chunks(BLOCK * channels as usize).enumerate() {
        assert!(n < 128);
        let bs = block.len() / channels as usize;
        let mut f = vec![
            0xFF,
            0xF8,
            0x70,
            ((u8::try_from(channels).unwrap() - 1) << 4) | 0x08,
            u8::try_from(n).unwrap(),
        ];
        f.extend((u16::try_from(bs).unwrap() - 1).to_be_bytes());
        f.push(crc8(&f));
        for ch in 0..channels as usize {
            f.push(0x02);
            for fr in 0..bs {
                f.extend(block[fr * channels as usize + ch].to_be_bytes());
            }
        }
        f.extend(crc16(&f).to_be_bytes());
        out.extend(f);
    }
    out
}

#[test]
fn flac_and_resampled_wav_tracks_decode_to_48k_stereo() {
    let dir = TempDir::new("flac");
    let p = short_policy(2_400);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The fixture quantizes a quarter-scale sine to signed 16-bit FLAC samples"
    )]
    let pcm16: Vec<i16> = sine_stereo(500.0, 0.25, 20_000)
        .iter()
        .map(|s| (s * 32767.0).round() as i16)
        .collect();
    let flac = flac16(48_000, 2, &pcm16);
    std::fs::write(dir.0.join("f.flac"), &flac).unwrap();
    // A mono 24 kHz WAV: must come out as 48 kHz stereo of twice the frames.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The fixture computes the sine in f64 and writes f32 input for WAV encoding"
    )]
    let mono: Vec<f32> = (0..12_000)
        .map(|i| (0.25 * (2.0 * PI * 500.0 * f64::from(i) / 24_000.0).sin()) as f32)
        .collect();
    let wav = pcm::wav16_bytes(24_000, 1, &mono);
    std::fs::write(dir.0.join("w.wav"), &wav).unwrap();
    let catalog = serde_json::json!({"version": 1, "tracks": [
        {"id": "f", "title": "F", "artist": "a", "declared_license": "CC0-1.0", "source_url": null,
         "sha256": sha256_hex(&flac), "local_path": "f.flac", "status": "approved"},
        {"id": "w", "title": "W", "artist": "b", "declared_license": "CC-BY-4.0", "source_url": null,
         "sha256": sha256_hex(&wav), "local_path": "w.wav", "status": "approved"},
    ]});
    let cat = dir.0.join("catalog.json");
    std::fs::write(&cat, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let lib = Library::load(&cat, &p).unwrap();
    assert_eq!(lib.tracks.len(), 2, "{:?}", lib.rejected);
    let f = lib.decode(&lib.tracks[0]).unwrap();
    assert_eq!(f.len(), 40_000);
    let want = sine_stereo(500.0, 0.25, 20_000);
    assert!(f.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-4));
    let w = lib.decode(&lib.tracks[1]).unwrap();
    assert_eq!(lib.tracks[1].frames, 24_000);
    assert_eq!(w.len(), 48_000);
    let want = sine_stereo(500.0, 0.25, 24_000);
    assert!(
        w[2_000..46_000]
            .iter()
            .zip(&want[2_000..46_000])
            .all(|(a, b)| (a - b).abs() < 2e-3)
    );
    // Fallback credit line when the catalog has no credit_text.
    assert_eq!(
        lib.credits_for(["w", "f", "w"]),
        ["\"W\" by b (CC-BY-4.0)", "\"F\" by a (CC0-1.0)"]
    );
}

#[test]
fn rotation_is_deterministic_and_never_repeats_back_to_back() {
    let dir = TempDir::new("rot");
    let run = |anchor: u64| {
        let mut bed = three_track_bed(&dir.0, 2_400, anchor);
        bed.prepare_blocking(anchor, 600_000);
        let mut m = Mixer::new(bed, MixConfig::default());
        let out = fill_in_blocks(&mut m, anchor, 600_000, 4_800);
        (m.bed().timeline(), out, m.bed().history().clone())
    };
    let (t1, o1, h1) = run(1_000);
    let (t2, o2, h2) = run(1_000);
    assert_eq!(t1, t2);
    assert_eq!(h1, h2);
    assert!(o1 == o2, "replay differs");
    assert!(t1.len() > 15);
    for w in t1.windows(3) {
        assert_ne!(w[0].0, w[1].0);
        // Three tracks: the repeat window relaxes to a strict cycle.
        assert_ne!(w[0].0, w[2].0);
        // Each track starts one crossfade before the previous one ends.
        assert_eq!(w[1].1, w[0].1 + w[0].2 - 2_400);
    }
    // The position is continuous: no gap between tracks.
    let rms = |s: &[f32]| {
        (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>()
            / f64::from(u32::try_from(s.len()).unwrap()))
        .sqrt()
    };
    for chunk in o1[9_600..].chunks(4_800) {
        assert!(rms(chunk) > 0.02, "gap in the bed");
    }
    // A different block index gives a different (but still valid) order.
    let (t3, _, _) = run(1_000 + 28_800_000 * 5);
    let ids = |t: &[(String, u64, u64)]| t.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&t3).len(), ids(&t1).len());
}

#[test]
fn history_steers_selection_and_persists_only_after_playback() {
    let dir = TempDir::new("hist");
    let state = TempDir::new("hist-state");
    let hist_path = state.0.join(PlayHistory::FILE);
    let p = short_policy(2_400);
    let cat = write_library(
        &dir.0,
        &[
            Spec {
                id: "a",
                artist: "x",
                hz: 220.0,
                frames: 30_000,
            },
            Spec {
                id: "b",
                artist: "y",
                hz: 330.0,
                frames: 30_000,
            },
        ],
    );
    let make = |history: PlayHistory| {
        let lib = Library::load(&cat, &p).unwrap();
        let mut cfg = BedConfig::from_policy(&p);
        cfg.history_path = Some(hist_path.clone());
        cfg.lookahead = 0;
        MusicBed::new(lib, cfg, history, 0, false)
    };
    // Scheduling and decoding alone write nothing.
    let mut bed = make(PlayHistory::load(&hist_path).unwrap());
    bed.prepare_blocking(0, 4_800);
    assert!(!hist_path.exists());
    assert_eq!(bed.history().plays, []);
    let first = bed.timeline()[0].0.clone();
    let mut m = Mixer::new(bed, MixConfig::default());
    fill_in_blocks(&mut m, 0, 4_800, 480);
    m.bed().pump_blocking();
    let saved = PlayHistory::load(&hist_path).unwrap();
    assert_eq!(saved.plays.len(), 1);
    assert_eq!(saved.plays[0].track_id, first);
    assert_eq!(saved.plays[0].started_sample, 0);
    assert_eq!(m.music_credits().len(), 1);
    assert!(m.music_credits()[0].contains(&format!("Title {first}")));
    drop(m);
    // After a restart the persisted play keeps that track from opening again.
    let mut bed = make(PlayHistory::load(&hist_path).unwrap());
    bed.prepare_blocking(0, 4_800);
    assert_ne!(bed.timeline()[0].0, first);
}

#[test]
fn underrun_is_counted_silence_then_joins_without_a_click() {
    let dir = TempDir::new("under");
    let bed = three_track_bed(&dir.0, 2_400, 0);
    let mut m = Mixer::new(bed, MixConfig::default());
    // Nothing decoded yet: silence, and the shortfall is counted.
    let out = fill_in_blocks(&mut m, 0, 9_600, 480);
    assert!(out.iter().all(|s| *s == 0.0));
    assert_eq!(m.underrun_frames(), 9_600);
    assert_eq!(m.bed().history().plays, []);
    m.bed().pump_blocking();
    let out = fill_in_blocks(&mut m, 9_600, 9_600, 480);
    assert_eq!(m.underrun_frames(), 9_600);
    assert!(out.iter().any(|s| s.abs() > 0.05));
    assert!(out[0].abs() < 1e-3, "late join must ramp from silence");
    let max_step = out
        .chunks(2)
        .zip(out.chunks(2).skip(1))
        .map(|(a, b)| (b[0] - a[0]).abs())
        .fold(0.0, f32::max);
    assert!(max_step < 0.05, "{max_step}");
}

#[test]
fn helper_thread_decodes_ahead_without_blocking_fill() {
    let dir = TempDir::new("thread");
    let p = short_policy(2_400);
    let cat = write_library(
        &dir.0,
        &[Spec {
            id: "a",
            artist: "x",
            hz: 220.0,
            frames: 48_000,
        }],
    );
    let lib = Library::load(&cat, &p).unwrap();
    let bed = MusicBed::new(
        lib,
        BedConfig::from_policy(&p),
        PlayHistory::default(),
        0,
        true,
    );
    let mut m = Mixer::new(bed, MixConfig::default());
    let mut buf = vec![0.0f32; 960];
    let mut pos = 0u64;
    let mut heard = false;
    for _ in 0..2_000 {
        m.fill(pos, &mut buf);
        pos += 480;
        if buf.iter().any(|s| s.abs() > 0.01) {
            heard = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(heard, "decoder thread never delivered audio");
}

#[test]
fn crossfade_is_equal_power_and_click_free_at_policy_length() {
    let dir = TempDir::new("xf");
    let p = policy();
    assert_eq!(p.crossfade_samples, 96_000);
    let cat = write_library(
        &dir.0,
        &[
            Spec {
                id: "a",
                artist: "x",
                hz: 200.0,
                frames: 240_000,
            },
            Spec {
                id: "b",
                artist: "y",
                hz: 300.0,
                frames: 240_000,
            },
        ],
    );
    let lib = Library::load(&cat, &p).unwrap();
    assert_eq!(lib.tracks.len(), 2, "{:?}", lib.rejected);
    let mut bed = MusicBed::new(
        lib,
        BedConfig::from_policy(&p),
        PlayHistory::default(),
        0,
        false,
    );
    let total = 500_000usize;
    bed.prepare_blocking(0, total as u64);
    let tl = bed.timeline();
    assert_eq!(tl[1].1, 240_000 - 96_000);
    // A generous ceiling so the limiter is out of the picture.
    let cfg = MixConfig {
        ceiling: 3.9,
        ..MixConfig::default()
    };
    let mut m = Mixer::new(bed, cfg);
    let out = fill_in_blocks(&mut m, 0, total, 4_800);
    let left: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
    // Both sines are level-matched to the same loudness; find the steady amplitude.
    let amp = left[100_000..140_000]
        .iter()
        .fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(amp > 0.05);
    // No clicks: a sum of two sines at these frequencies cannot step faster
    // than the sum of their slopes.
    let slope = |hz: f64| f64::from(amp) * 1.3 * 2.0 * PI * hz / 48_000.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The permitted step is rounded to the precision of the measured f32 steps"
    )]
    let bound = (slope(200.0) + slope(300.0)) as f32;
    let max_step = left
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(max_step <= bound, "step {max_step} > {bound}");
    // The opening fades in from digital silence.
    assert_eq!(left[0].abs().to_bits(), 0.0f32.to_bits());
    assert!(left[..480].iter().all(|s| s.abs() < 0.01));
    // Equal power: RMS through the crossfade stays near the steady RMS
    // (uncorrelated tones), with no dip to silence and no doubling.
    let rms = |s: &[f32]| {
        (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>()
            / f64::from(u32::try_from(s.len()).unwrap()))
        .sqrt()
    };
    let steady = rms(&left[100_000..140_000]);
    for start in (144_000..240_000 - 9_600).step_by(9_600) {
        let r = rms(&left[start..start + 9_600]) / steady;
        assert!(
            (0.85..1.15).contains(&r),
            "crossfade rms ratio {r} at {start}"
        );
    }
}

#[test]
fn tracks_are_aligned_to_the_programme_loudness_target() {
    let dir = TempDir::new("lufs");
    let p = short_policy(2_400);
    // One loud and one quiet file; both must land near -18 LUFS.
    let loud = pcm::wav16_bytes(48_000, 2, &sine_stereo(997.0, 0.9, 240_000));
    let quiet = pcm::wav16_bytes(48_000, 2, &sine_stereo(997.0, 0.05, 240_000));
    let silent = pcm::wav16_bytes(48_000, 2, &vec![0.0; 96_000]);
    for (name, bytes, expect_silence) in [
        ("loud", &loud, false),
        ("quiet", &quiet, false),
        ("silent", &silent, true),
    ] {
        let d = TempDir::new(name);
        std::fs::write(d.0.join("t.wav"), bytes).unwrap();
        let catalog = serde_json::json!({"version": 1, "tracks": [
            {"id": "t", "title": "T", "artist": "a", "declared_license": "CC0-1.0", "source_url": null,
             "sha256": sha256_hex(bytes), "local_path": "t.wav", "status": "approved"}]});
        let cat = d.0.join("catalog.json");
        std::fs::write(&cat, serde_json::to_vec(&catalog).unwrap()).unwrap();
        let lib = Library::load_with(&cat, &p, LibraryLimits::for_policy(&p)).unwrap();
        let mut bed = MusicBed::new(
            lib,
            BedConfig::from_policy(&p),
            PlayHistory::default(),
            0,
            false,
        );
        bed.prepare_blocking(0, 48_000);
        let mut m = Mixer::new(bed, MixConfig::from_policy(&p));
        let out = fill_in_blocks(
            &mut m,
            0,
            if expect_silence { 90_000 } else { 230_000 },
            4_800,
        );
        if expect_silence {
            assert!(
                out.iter().all(|s| s.to_bits() == 0.0f32.to_bits()),
                "silence must stay digital silence"
            );
        } else {
            let l = loudness::integrated_lufs(&out[9_600..]);
            assert!((l - -18.0).abs() < 0.3, "{name}: {l} LUFS");
        }
    }
    let _ = dir;
}

fn clip(start: u64, samples: Vec<f32>) -> SpeechClip {
    SpeechClip {
        start,
        samples: Arc::from(samples),
    }
}

#[test]
fn speech_is_placed_sample_accurately_in_the_centre() {
    let mut m = Mixer::silent();
    let pattern: Vec<f32> = (0i16..1_000)
        .map(|i| (f32::from(i % 17) - 8.0) / 40.0)
        .collect();
    let start = 123_457u64;
    m.set_speech(vec![clip(start, pattern.clone())]);
    let base = 120_000u64;
    let out = fill_in_blocks(&mut m, base, 6_000, 333);
    for (i, f) in out.chunks(2).enumerate() {
        let abs = base + i as u64;
        let want = if abs >= start && abs < start + 1_000 {
            pattern[usize::try_from(abs - start).unwrap()]
        } else {
            0.0
        };
        assert_eq!(f[0].to_bits(), want.to_bits(), "left at {abs}");
        assert_eq!(f[1].to_bits(), want.to_bits(), "right at {abs}");
    }
    // Cue placement: block start plus the cue's sample range; never cut.
    let cue = SpeechCue {
        start_sample: 12_000,
        end_sample: 13_000,
        caption: "c".into(),
        spoken: "c".into(),
        ..SpeechCue::default()
    };
    let c = SpeechClip::from_cue(28_800_000, &cue, Arc::from(pattern.clone())).unwrap();
    assert_eq!(c.start, 28_812_000);
    assert!(SpeechClip::from_cue(0, &cue, Arc::from(vec![0.1f32; 1_001])).is_none());
    assert!(SpeechClip::from_cue(0, &cue, Arc::from(Vec::<f32>::new())).is_none());
    // Non-finite speech is refused outright.
    m.set_speech(vec![clip(0, vec![f32::NAN; 10]), clip(50, vec![0.5; 10])]);
    assert_eq!(m.speech().len(), 1);
}

#[test]
fn ducking_envelope_follows_policy_timing() {
    let dir = TempDir::new("duck");
    let p = policy();
    let cfg = MixConfig::from_policy(&p);
    assert_eq!(
        (cfg.duck_attack, cfg.duck_release, cfg.duck_db),
        (4_800, 24_000, -10.0)
    );
    let s_p = short_policy(2_400);
    let cat = write_library(
        &dir.0,
        &[Spec {
            id: "a",
            artist: "x",
            hz: 1_000.0,
            frames: 480_000,
        }],
    );
    let lib = Library::load(&cat, &s_p).unwrap();
    let mut bed = MusicBed::new(
        lib,
        BedConfig::from_policy(&s_p),
        PlayHistory::default(),
        0,
        false,
    );
    bed.prepare_blocking(0, 300_000);
    let mut m = Mixer::new(bed, cfg);
    // A silent clip isolates the envelope: speech occupies [100000, 148000).
    let (start, end) = (100_000u64, 148_000u64);
    m.set_speech(vec![clip(start, vec![0.0; 48_000])]);
    let full = 10f32.powf(-10.0 / 20.0);
    let close = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(close(m.duck_gain_at(start - 4_800), 1.0));
    assert!(close(m.duck_gain_at(start - 4_801), 1.0));
    assert!(close(
        m.duck_gain_at(start - 2_400),
        10f32.powf(-5.0 / 20.0)
    ));
    assert!(close(m.duck_gain_at(start), full));
    assert!(close(m.duck_gain_at(end - 1), full));
    assert!(close(m.duck_gain_at(end + 12_000), 10f32.powf(-5.0 / 20.0)));
    assert!(close(m.duck_gain_at(end + 24_000), 1.0));
    // The same envelope is audible on the output.
    let out = fill_in_blocks(&mut m, 0, 200_000, 480);
    let peak = |a: u64, b: u64| {
        out[usize::try_from(a * 2).unwrap()..usize::try_from(b * 2).unwrap()]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()))
    };
    let before = peak(80_000, 90_000);
    let during = peak(start + 100, end - 100);
    let after = peak(end + 24_100, end + 30_000);
    assert!((during / before - full).abs() < 0.01, "{}", during / before);
    assert!((after / before - 1.0).abs() < 0.01);
    let mid_release = peak(end + 11_900, end + 12_100);
    assert!((mid_release / before - 10f32.powf(-5.0 / 20.0)).abs() < 0.02);
    // Two cues close together keep the bed down between them.
    m.set_speech(vec![
        clip(start, vec![0.0; 4_800]),
        clip(start + 9_600, vec![0.0; 4_800]),
    ]);
    assert!(m.duck_depth_at(start + 7_200) > 0.85);
}

#[test]
fn limiter_never_exceeds_the_ceiling_and_is_transparent_below_it() {
    let dir = TempDir::new("lim");
    let mut bed = three_track_bed(&dir.0, 2_400, 0);
    bed.prepare_blocking(0, 200_000);
    let cfg = MixConfig::default();
    let ceiling = 10f32.powf(-2.0 / 20.0);
    assert!((cfg.ceiling - ceiling).abs() < 1e-6);
    let mut m = Mixer::new(bed, cfg);
    // Hot input: a full-scale square, a +9.5 dB overload and isolated spikes.
    let square: Vec<f32> = (0..24_000)
        .map(|i| if (i / 50) % 2 == 0 { 1.0 } else { -1.0 })
        .collect();
    let hot: Vec<f32> = (0i16..24_000)
        .map(|i| 3.0 * (f32::from(i) * 0.05).sin())
        .collect();
    let mut spikes = vec![0.0f32; 24_000];
    for i in (0..24_000).step_by(997) {
        spikes[i] = if i % 2 == 0 { 100.0 } else { -100.0 };
    }
    m.set_speech(vec![
        clip(10_000, square),
        clip(40_000, hot),
        clip(70_000, spikes),
    ]);
    let out = fill_in_blocks(&mut m, 0, 150_000, 480);
    let peak = out.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    assert!(peak <= ceiling, "peak {peak} above ceiling {ceiling}");
    assert!(
        peak > ceiling * 0.99,
        "limiter should hold hot input at the ceiling"
    );
    assert!(out.iter().all(|s| s.is_finite()));

    // Below the ceiling the limiter does nothing at all.
    let mut quiet = Mixer::silent();
    let tone: Vec<f32> = (0i16..9_600)
        .map(|i| 0.7 * (f32::from(i) * 0.1).sin())
        .collect();
    quiet.set_speech(vec![clip(1_000, tone.clone())]);
    let out = fill_in_blocks(&mut quiet, 0, 12_000, 480);
    for (i, t) in tone.iter().enumerate() {
        assert_eq!(out[(1_000 + i) * 2].to_bits(), t.to_bits());
    }
}

#[test]
fn fill_is_a_function_of_the_sample_index() {
    let dir = TempDir::new("pure");
    let build = || {
        let mut bed = three_track_bed(&dir.0, 2_400, 500);
        bed.prepare_blocking(0, 300_000);
        let mut m = Mixer::new(bed, MixConfig::default());
        let hot: Vec<f32> = (0i16..30_000)
            .map(|i| 1.8 * (f32::from(i) * 0.03).sin())
            .collect();
        m.set_speech(vec![clip(40_000, hot), clip(90_000, vec![0.2; 5_000])]);
        m
    };
    let total = 160_000usize;
    let reference = fill_in_blocks(&mut build(), 0, total, total);
    for block in [1usize, 7, 480, 1_024, 1_600, 44_100] {
        let got = fill_in_blocks(&mut build(), 0, total, block);
        assert!(got == reference, "block size {block} changed the output");
    }
    // Seeking: start in the middle of limiting and of a crossfade, jump
    // backwards, and re-read; every sample matches the straight-through run.
    let mut m = build();
    for (first, frames) in [
        (55_000u64, 20_000usize),
        (20_000, 30_000),
        (55_000, 20_000),
        (100_000, 60_000),
    ] {
        let got = fill_in_blocks(&mut m, first, frames, 777);
        let start = usize::try_from(first).unwrap();
        let want = &reference[start * 2..(start + frames) * 2];
        assert!(got == want, "seek to {first} differs");
    }
}
