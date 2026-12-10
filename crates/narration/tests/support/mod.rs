//! The speech worker test rig: a configuration directory with a fake
//! engine (a small shell script) and a state directory.
#![allow(
    dead_code,
    reason = "Each test file uses a different part of the shared rig"
)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use station_audio::pcm;
use station_contracts::scene::SpeechCue;
use station_narration::SpeechCache;
use station_narration::tts::{CACHE_DIR, KeyParams, REQUESTS_DIR, Worker};

pub static COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub struct Rig {
    pub dir: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub struct Setup<'a> {
    pub approved: Option<&'a str>,
    pub voice: Option<&'a str>,
    /// Shell lines run after the engine has logged its arguments and read
    /// standard input; `$OUT` is the output path, `$DIR` the rig directory.
    pub script: &'a str,
    pub max_clip_seconds: u64,
    pub max_queue: usize,
    pub max_cache_bytes: u64,
    pub timeout_seconds: u64,
    pub model_sha256: Option<&'a str>,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Setup {
            approved: Some("test-voice"),
            voice: Some("test-voice"),
            script: "cp \"$DIR/fixture.wav\" \"$OUT\"",
            max_clip_seconds: 30,
            max_queue: 16,
            max_cache_bytes: 1 << 30,
            timeout_seconds: 20,
            model_sha256: None,
        }
    }
}

pub fn tone(rate: u32, seconds: f64, lead_silence: f64) -> Vec<f32> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The fixture duration is converted to a whole nonnegative sample count"
    )]
    let n = (f64::from(rate) * seconds) as usize;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "The fixture lead-in is converted to a whole nonnegative sample count"
    )]
    let lead = (f64::from(rate) * lead_silence) as usize;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "The fixture computes a sine from frame indexes in f64 and emits f32 PCM"
    )]
    let samples = (0..n)
        .map(|i| {
            if i < lead {
                0.0
            } else {
                (0.4 * (i as f64 * 2.0 * std::f64::consts::PI * 300.0 / f64::from(rate)).sin())
                    as f32
            }
        })
        .collect();
    samples
}

impl Rig {
    pub fn new(s: &Setup<'_>) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("station-tts-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let narration = dir.join("config/production/narration");
        std::fs::create_dir_all(&narration).unwrap();
        for f in ["catalog.json", "vocabulary.json", "pronunciation.json"] {
            std::fs::copy(
                repo().join("production/narration").join(f),
                narration.join(f),
            )
            .unwrap();
        }
        std::fs::write(
            narration.join("voice-acceptance-policy.json"),
            serde_json::to_vec(
                &serde_json::json!({"version": 1, "approved_voice": s.approved, "status": "test"}),
            )
            .unwrap(),
        )
        .unwrap();
        let model = dir.join("config/voice.onnx");
        std::fs::write(&model, b"not a real model").unwrap();
        let model_hash = station_audio::library::sha256_hex(b"not a real model");
        // A 22.05 kHz mono clip like Piper's medium voices produce: 0.1 s of
        // silence, then 0.9 s of tone.
        std::fs::write(
            dir.join("fixture.wav"),
            pcm::wav16_bytes(22_050, 1, &tone(22_050, 1.0, 0.1)),
        )
        .unwrap();
        std::fs::write(
            dir.join("silence.wav"),
            pcm::wav16_bytes(22_050, 1, &vec![0.0; 11_025]),
        )
        .unwrap();
        let engine = dir.join("fake-engine.sh");
        let d = dir.display();
        std::fs::write(
            &engine,
            format!("#!/bin/sh\nDIR='{d}'\nOUT=\"$4\"\nprintf '%s\\n' \"$@\" >> \"$DIR/argv.log\"\ncat > \"$DIR/stdin.txt\"\ncat \"$DIR/stdin.txt\" >> \"$DIR/order.log\"\n{}\n", s.script),
        )
        .unwrap();
        std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();
        let config = serde_json::json!({
            "version": 1, "engine_id": "fake", "voice": s.voice, "program": engine,
            "args": ["--model", "{model}", "--output_file", "{output}"],
            "model_path": "voice.onnx", "model_sha256": s.model_sha256.unwrap_or(&model_hash),
            "locale": "en-US", "parameters": {"length_scale": 1.0},
            "env": {"PATH": "/usr/bin:/bin"},
            "timeout_seconds": s.timeout_seconds, "max_text_chars": 500,
            "max_clip_seconds": s.max_clip_seconds, "max_queue": s.max_queue,
            "max_cache_bytes": s.max_cache_bytes,
        });
        std::fs::write(
            narration.join("tts-engine.json"),
            serde_json::to_vec_pretty(&config).unwrap(),
        )
        .unwrap();
        Rig { dir }
    }

    pub fn config(&self) -> PathBuf {
        self.dir.join("config")
    }

    pub fn state(&self) -> PathBuf {
        self.dir.join("state")
    }

    pub fn worker(&self) -> Worker {
        Worker::open(&self.config(), &self.state()).unwrap()
    }

    pub fn cache(&self) -> SpeechCache {
        SpeechCache::new(&self.state(), KeyParams::load(&self.config()).unwrap())
    }

    pub fn cached_files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.state().join(CACHE_DIR))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    pub fn pending(&self) -> usize {
        std::fs::read_dir(self.state().join(REQUESTS_DIR))
            .map(std::iter::Iterator::count)
            .unwrap_or(0)
    }

    pub fn engine_ran(&self) -> bool {
        self.dir.join("argv.log").exists()
    }
}

pub fn cue(spoken: &str, samples: u64) -> SpeechCue {
    SpeechCue {
        start_sample: 48_000,
        end_sample: 48_000 + samples,
        caption: spoken.into(),
        spoken: spoken.into(),
        ..SpeechCue::default()
    }
}
