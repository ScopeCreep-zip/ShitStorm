//! The speech cache and the offline synthesis worker.
//!
//! Playout writes one small JSON request per sentence into
//! `state/speech/requests/`; the `station-tts` worker turns each into
//! `state/speech/cache/<key>.wav` (48 kHz mono 16-bit PCM) by running the
//! configured engine as a separate process, with the text on its standard
//! input. The engine program, model and arguments come only from
//! `production/narration/tts-engine.json`; nothing in a request can choose a
//! program, a path or an argument.
//!
//! Synthesis happens only when a voice is approved in
//! `voice-acceptance-policy.json`, the engine configuration names that same
//! voice, and the model file matches its recorded hash. Otherwise the worker
//! produces nothing and the station stays silent with captions.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use station_audio::pcm::{self, DecodeError};

use crate::catalog::Catalog;
use crate::format;
use crate::lexicon::Lexicon;

pub const SPEECH_RATE: u32 = 48_000;
pub const REQUESTS_DIR: &str = "speech/requests";
pub const CACHE_DIR: &str = "speech/cache";
const WORK_DIR: &str = "speech/work";
/// Version of the post-processing chain (downmix, resample, trim, 16-bit).
pub const PROCESSING_VERSION: &str = "mono48k-trim-v1";
const MAX_REQUEST_BYTES: u64 = 8 * 1024;
/// Leading/trailing silence that may be trimmed from a clip, per side.
const MAX_TRIM_SAMPLES: usize = SPEECH_RATE as usize / 2;
const TRIM_THRESHOLD: f32 = 1.0e-4;

/// Mono speech audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

mod cache;
mod queue;
pub use cache::{PINS_PATH, SpeechCache, write_pins};
use queue::routine;
pub use queue::{PRIORITY_ROUTINE, PRIORITY_URGENT, SpeechPlan, enqueue, withdraw};

/// `production/narration/tts-engine.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineConfig {
    pub version: u32,
    pub engine_id: String,
    /// Must equal the approved voice for synthesis to run.
    pub voice: Option<String>,
    /// Engine executable. Use an absolute path in production.
    pub program: Option<String>,
    /// Arguments; `{model}` and `{output}` are replaced by the worker.
    pub args: Vec<String>,
    pub model_path: Option<String>,
    pub model_sha256: Option<String>,
    pub locale: String,
    /// Synthesis parameters, recorded in the cache key.
    #[serde(default)]
    pub parameters: BTreeMap<String, serde_json::Value>,
    /// Environment given to the engine (nothing else is inherited).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub timeout_seconds: u64,
    pub max_text_chars: usize,
    pub max_clip_seconds: u64,
    pub max_queue: usize,
    pub max_cache_bytes: u64,
    /// How far ahead of air playout queues sentences (05 "Runtime
    /// integration", step 3: initially 60 s).
    #[serde(default = "initial_lookahead")]
    pub lookahead_seconds: u64,
    #[serde(default)]
    pub note: Option<String>,
}

fn initial_lookahead() -> u64 {
    60
}

impl EngineConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c: EngineConfig = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if c.max_text_chars == 0 || c.max_text_chars > 2_000 {
            return Err("max_text_chars out of range".into());
        }
        if c.max_clip_seconds == 0 || c.max_clip_seconds > 120 {
            return Err("max_clip_seconds out of range".into());
        }
        if c.max_queue == 0 || c.max_queue > 1_024 {
            return Err("max_queue out of range".into());
        }
        if c.timeout_seconds == 0 || c.timeout_seconds > 600 {
            return Err("timeout_seconds out of range".into());
        }
        if c.lookahead_seconds == 0 || c.lookahead_seconds > 600 {
            return Err("lookahead_seconds out of range".into());
        }
        if c.args.iter().filter(|a| a.contains("{output}")).count() != 1 {
            return Err("args must contain {output} exactly once".into());
        }
        Ok(c)
    }
}

/// Everything besides the text that determines the audio of a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyParams {
    pub locale: String,
    pub engine_id: String,
    pub voice: String,
    pub model_sha256: String,
    /// Canonical rendering of engine arguments and parameters.
    pub parameters: String,
    pub lexicon_version: String,
    pub template_version: String,
    pub processing_version: String,
}

impl KeyParams {
    /// Derive the key parameters from the engine configuration and the
    /// narration inputs. This does not require an approved voice: keys are
    /// stable so that requests and cache lookups agree once one is approved.
    #[must_use]
    pub fn new(engine: &EngineConfig, catalog: &Catalog, lexicon: &Lexicon) -> Self {
        let parameters =
            serde_json::json!({ "args": engine.args, "parameters": engine.parameters });
        KeyParams {
            locale: engine.locale.clone(),
            engine_id: engine.engine_id.clone(),
            voice: engine.voice.clone().unwrap_or_default(),
            model_sha256: engine
                .model_sha256
                .clone()
                .unwrap_or_default()
                .to_ascii_lowercase(),
            // BTreeMap and serde_json's map keep keys sorted: canonical.
            parameters: parameters.to_string(),
            lexicon_version: format!("{}:{}", lexicon.version, lexicon.digest),
            template_version: catalog.digest.clone(),
            processing_version: PROCESSING_VERSION.to_string(),
        }
    }

    /// Load the configuration files under `config_dir` and derive the key.
    pub fn load(config_dir: &Path) -> Result<Self, String> {
        let engine = EngineConfig::load(&config_dir.join(crate::ENGINE_CONFIG_PATH))?;
        let catalog =
            Catalog::load(&config_dir.join(crate::CATALOG_PATH)).map_err(|e| e.join("; "))?;
        let lexicon = Lexicon::load(&config_dir.join(crate::LEXICON_PATH))?;
        Ok(Self::new(&engine, &catalog, &lexicon))
    }
}

/// SHA-256 over the spoken text and every key parameter, each field
/// length-prefixed so no two inputs can collide by concatenation.
#[must_use]
pub fn cache_key(spoken: &str, p: &KeyParams) -> String {
    let mut h = Sha256::new();
    h.update(b"station-speech-key-v1");
    for field in [
        spoken,
        &p.locale,
        &p.engine_id,
        &p.voice,
        &p.model_sha256,
        &p.parameters,
        &p.lexicon_version,
        &p.template_version,
        &p.processing_version,
    ] {
        h.update((field.len() as u64).to_be_bytes());
        h.update(field.as_bytes());
    }
    station_contracts::observation::lower_hex(&h.finalize())
}

fn is_key(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// One queued sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeechRequest {
    pub version: u32,
    pub key: String,
    pub spoken: String,
    pub locale: String,
    /// Lower is served first: `PRIORITY_URGENT` for corrections and
    /// bulletins, `PRIORITY_ROUTINE` for everything else.
    #[serde(default = "routine")]
    pub priority: u8,
    /// Where and when the sentence airs; absent in version-1 requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<SpeechPlan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enqueued {
    Queued,
    AlreadyQueued,
    AlreadyCached,
    /// The queue is at its bound; the sentence will air as caption only.
    QueueFull,
}

fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".tmp-{}-{name}", std::process::id()));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, dir.join(name)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn list(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == extension)
                && p.file_stem().and_then(|s| s.to_str()).is_some_and(is_key)
        })
        .take(4_096)
        .collect();
    v.sort();
    v
}

/// Why the worker is not synthesizing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disabled {
    VoiceNotConfigured,
    EngineNotConfigured,
    ModelMissing,
    ModelHashMismatch,
}

impl fmt::Display for Disabled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Disabled::VoiceNotConfigured => "no voice is configured in tts-engine.json",
            Disabled::EngineNotConfigured => "no engine program or model is configured",
            Disabled::ModelMissing => "the model file is missing",
            Disabled::ModelHashMismatch => "the model file does not match its recorded hash",
        })
    }
}

/// What happened to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Synthesized { samples: usize },
    AlreadyCached,
    Disabled(Disabled),
    InvalidRequest(&'static str),
    QueueOverflow,
    EngineFailed(String),
    OutputRejected(String),
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(station_contracts::observation::lower_hex(&h.finalize()))
}

struct Engine {
    program: PathBuf,
    model: PathBuf,
}

/// The synthesis worker. One request at a time.
pub struct Worker {
    config: EngineConfig,
    params: KeyParams,
    state_dir: PathBuf,
    engine: Result<Engine, Disabled>,
}

impl Worker {
    /// Load configuration from `config_dir` and decide whether synthesis may
    /// run. Configuration errors are returned; an unapproved or missing voice
    /// is not an error, it is the disabled state.
    pub fn open(config_dir: &Path, state_dir: &Path) -> Result<Self, String> {
        Self::open_with_program(config_dir, state_dir, None)
    }

    /// As `open`, with the engine executable given by the operator (the
    /// `--engine` flag) instead of `program` in tts-engine.json.
    pub fn open_with_program(
        config_dir: &Path,
        state_dir: &Path,
        program: Option<&Path>,
    ) -> Result<Self, String> {
        let mut config = EngineConfig::load(&config_dir.join(crate::ENGINE_CONFIG_PATH))?;
        if let Some(program) = program {
            config.program = Some(program.to_string_lossy().into_owned());
        }
        let catalog =
            Catalog::load(&config_dir.join(crate::CATALOG_PATH)).map_err(|e| e.join("; "))?;
        let lexicon = Lexicon::load(&config_dir.join(crate::LEXICON_PATH))?;
        let params = KeyParams::new(&config, &catalog, &lexicon);
        let engine = Self::gate(&config, config_dir);
        Ok(Worker {
            config,
            params,
            state_dir: state_dir.to_path_buf(),
            engine,
        })
    }

    fn gate(config: &EngineConfig, config_dir: &Path) -> Result<Engine, Disabled> {
        if config.voice.is_none() {
            return Err(Disabled::VoiceNotConfigured);
        }
        let (Some(program), Some(model), Some(want)) =
            (&config.program, &config.model_path, &config.model_sha256)
        else {
            return Err(Disabled::EngineNotConfigured);
        };
        let model = config_dir.join(model);
        let got = sha256_file(&model).map_err(|_| Disabled::ModelMissing)?;
        if !got.eq_ignore_ascii_case(want) {
            return Err(Disabled::ModelHashMismatch);
        }
        Ok(Engine {
            program: PathBuf::from(program),
            model,
        })
    }

    #[must_use]
    pub fn params(&self) -> &KeyParams {
        &self.params
    }

    #[must_use]
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// `None` when synthesis can run, otherwise the reason it cannot.
    #[must_use]
    pub fn disabled(&self) -> Option<&Disabled> {
        self.engine.as_ref().err()
    }

    /// Serve the queue once: at most `max_queue` requests, most urgent
    /// (lowest priority value) first, then by key; anything beyond the bound is discarded. Every
    /// request file is removed once it has an outcome.
    #[must_use]
    pub fn run_once(&self) -> Vec<(String, Outcome)> {
        let dir = self.state_dir.join(REQUESTS_DIR);
        type Job = (
            u8,
            i64,
            String,
            PathBuf,
            Result<SpeechRequest, &'static str>,
        );
        let mut jobs: Vec<Job> = Vec::new();
        for path in list(&dir, "json") {
            let key = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            let req = self.read_request(&path, &key);
            let priority = req.as_ref().map_or(PRIORITY_ROUTINE, |r| r.priority);
            // Earliest air first within a priority; unplanned requests last.
            let deadline = req
                .as_ref()
                .ok()
                .and_then(|r| r.plan.as_ref())
                .map_or(i64::MAX, |p| p.deadline_unix);
            jobs.push((priority, deadline, key, path, req));
        }
        jobs.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        let mut outcomes = Vec::new();
        for (n, (_, _, key, path, req)) in jobs.into_iter().enumerate() {
            let outcome = if n >= self.config.max_queue {
                Outcome::QueueOverflow
            } else {
                match req {
                    Err(why) => Outcome::InvalidRequest(why),
                    Ok(r) => self.serve(&r),
                }
            };
            let _ = std::fs::remove_file(&path);
            outcomes.push((key, outcome));
        }
        if outcomes
            .iter()
            .any(|(_, o)| matches!(o, Outcome::Synthesized { .. }))
        {
            let keep: Vec<&str> = outcomes.iter().map(|(k, _)| k.as_str()).collect();
            cache::evict(&self.state_dir, self.config.max_cache_bytes, &keep);
        }
        outcomes
    }

    fn read_request(&self, path: &Path, key: &str) -> Result<SpeechRequest, &'static str> {
        let meta = std::fs::symlink_metadata(path).map_err(|_| "unreadable")?;
        if !meta.file_type().is_file() || meta.len() > MAX_REQUEST_BYTES {
            return Err("not a bounded regular file");
        }
        let bytes = std::fs::read(path).map_err(|_| "unreadable")?;
        let req: SpeechRequest = serde_json::from_slice(&bytes).map_err(|_| "malformed")?;
        if req.version != 1 || req.key != key {
            return Err("key does not match file name");
        }
        if req.locale != self.params.locale {
            return Err("locale not served");
        }
        if req.plan.as_ref().is_some_and(|p| {
            p.voice != self.params.voice || p.model_sha256 != self.params.model_sha256
        }) {
            return Err("planned voice or model is not the one served");
        }
        // The text must be bounded plain text: no URLs, markup or controls.
        match format::clean_text(&req.spoken, self.config.max_text_chars) {
            Some(t) if t == req.spoken => {}
            _ => return Err("text is not bounded plain text"),
        }
        // The key must be the one this worker would compute, so a request
        // cannot name an arbitrary cache entry.
        if cache_key(&req.spoken, &self.params) != req.key {
            return Err("key does not match text and configuration");
        }
        Ok(req)
    }

    fn serve(&self, req: &SpeechRequest) -> Outcome {
        let cache = self.state_dir.join(CACHE_DIR);
        let target = cache.join(format!("{}.wav", req.key));
        if target.is_file() {
            if let Ok(f) = std::fs::File::options().append(true).open(&target) {
                let _ = f.set_modified(SystemTime::now());
            }
            return Outcome::AlreadyCached;
        }
        let engine = match &self.engine {
            Ok(e) => e,
            Err(d) => return Outcome::Disabled(d.clone()),
        };
        let work = self.state_dir.join(WORK_DIR);
        if let Err(e) = std::fs::create_dir_all(&work) {
            return Outcome::EngineFailed(format!("work directory: {e}"));
        }
        let raw_path = work.join(format!("{}.engine.wav", req.key));
        let _ = std::fs::remove_file(&raw_path);
        let result = self
            .run_engine(engine, &req.spoken, &raw_path)
            .map_err(Outcome::EngineFailed)
            .and_then(|()| self.accept(&raw_path).map_err(Outcome::OutputRejected));
        let _ = std::fs::remove_file(&raw_path);
        match result {
            Err(o) => o,
            Ok(samples) => {
                let bytes = pcm::wav16_bytes(SPEECH_RATE, 1, &samples);
                match write_atomic(&cache, &format!("{}.wav", req.key), &bytes) {
                    Ok(()) => Outcome::Synthesized {
                        samples: samples.len(),
                    },
                    Err(e) => Outcome::EngineFailed(format!("cache write: {e}")),
                }
            }
        }
    }

    /// Run the engine: fixed program and arguments from configuration, the
    /// text on standard input, a cleared environment, and a deadline.
    fn run_engine(&self, engine: &Engine, text: &str, output: &Path) -> Result<(), String> {
        let args: Vec<String> = self
            .config
            .args
            .iter()
            .map(|a| {
                a.replace("{model}", &engine.model.to_string_lossy())
                    .replace("{output}", &output.to_string_lossy())
            })
            .collect();
        let mut child = Command::new(&engine.program)
            .args(&args)
            .env_clear()
            .envs(&self.config.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("engine did not start: {}", e.kind()))?;
        if let Some(mut stdin) = child.stdin.take() {
            // The text is bounded (well under a pipe buffer), so this cannot
            // block on an engine that is slow to read.
            let _ = stdin.write_all(text.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
        let deadline = Instant::now() + Duration::from_secs(self.config.timeout_seconds);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(format!("engine exited with {status}")),
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("engine timed out".into());
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => return Err(format!("engine wait failed: {}", e.kind())),
            }
        }
    }

    /// Validate the engine's output and convert it to the cache format.
    fn accept(&self, raw_path: &Path) -> Result<Vec<f32>, String> {
        let max_seconds = self.config.max_clip_seconds;
        // Bound the bytes read before parsing anything (float stereo at
        // 48 kHz is the largest accepted encoding).
        let max_bytes = max_seconds * 48_000 * 8 + 4_096;
        let meta = std::fs::symlink_metadata(raw_path)
            .map_err(|_| "engine wrote no output".to_string())?;
        if !meta.file_type().is_file() {
            return Err("engine output is not a regular file".into());
        }
        let describe = |e: DecodeError| match e {
            DecodeError::TooLong => "output exceeds the clip bound".to_string(),
            other => other.to_string(),
        };
        let bytes = pcm::read_bounded(raw_path, max_bytes).map_err(describe)?;
        let probe = pcm::probe_bytes(&bytes).map_err(describe)?;
        if !(16_000..=48_000).contains(&probe.sample_rate) {
            return Err(format!("unexpected sample rate {}", probe.sample_rate));
        }
        let raw = pcm::decode_bytes(&bytes, max_seconds * u64::from(probe.sample_rate))
            .map_err(describe)?;
        let mono = pcm::to_mono(&raw);
        if mono.iter().any(|s| !s.is_finite() || s.abs() > 1.0) {
            return Err("samples out of range".into());
        }
        let resampled = pcm::resample(&mono, raw.sample_rate, SPEECH_RATE);
        let trimmed = trim(&resampled);
        if trimmed.is_empty() {
            return Err("output is silent".into());
        }
        if trimmed.len() as u64 > max_seconds * u64::from(SPEECH_RATE) {
            return Err("output exceeds the clip bound".into());
        }
        Ok(trimmed.iter().map(|s| s.clamp(-1.0, 1.0)).collect())
    }
}

/// Remove at most half a second of near-silence from each end.
fn trim(samples: &[f32]) -> &[f32] {
    let lead = samples
        .iter()
        .take(MAX_TRIM_SAMPLES)
        .position(|s| s.abs() > TRIM_THRESHOLD)
        .unwrap_or(samples.len().min(MAX_TRIM_SAMPLES));
    let rest = &samples[lead..];
    let tail = rest
        .iter()
        .rev()
        .take(MAX_TRIM_SAMPLES)
        .position(|s| s.abs() > TRIM_THRESHOLD)
        .unwrap_or(rest.len().min(MAX_TRIM_SAMPLES));
    &rest[..rest.len() - tail]
}
