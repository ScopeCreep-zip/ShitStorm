//! The local music library: catalog loading and the integrity check.
//!
//! A track plays when its local file exists inside the library directory,
//! matches the catalog's SHA-256 and decodes. An empty set means silence.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::pcm::{self, DecodeError, SAMPLE_RATE};

/// The subset of `production/music/policy.json` the audio path uses.
#[derive(Debug, Clone, Deserialize)]
pub struct MusicPolicy {
    pub allowed_licenses: Vec<String>,
    pub sample_rate: u32,
    pub channels: u32,
    pub stream_lufs: f64,
    /// Level of the music bed where nothing is said: under the speech
    /// target, as EBU Tech 3343 allows a weather music bed (docs/08
    /// "Music level").
    pub bed_lufs: f64,
    pub true_peak_dbtp: f64,
    pub crossfade_samples: u64,
    pub duck_db: f64,
    pub duck_attack_samples: u64,
    pub duck_release_samples: u64,
    /// A gap between two sentences shorter than this keeps the bed ducked,
    /// so music does not swell between sentences (docs/08 "Music level").
    pub duck_hold_samples: u64,
    pub repeat_window_tracks: usize,
    pub artist_repeat_window_tracks: usize,
    /// Rotation role preferred from each hour of the day (UTC), ascending.
    #[serde(default)]
    pub time_of_day: Vec<TimeOfDay>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeOfDay {
    pub from_hour_utc: u8,
    pub role: String,
}

impl MusicPolicy {
    pub fn load(path: &Path) -> Result<Self, LibraryError> {
        let text = std::fs::read_to_string(path).map_err(LibraryError::Io)?;
        let p: MusicPolicy =
            serde_json::from_str(&text).map_err(|e| LibraryError::Parse(e.to_string()))?;
        if p.sample_rate != SAMPLE_RATE || p.channels != 2 {
            return Err(LibraryError::Parse("policy must be 48 kHz stereo".into()));
        }
        if !(p.duck_db.is_finite()
            && p.stream_lufs.is_finite()
            && p.bed_lufs.is_finite()
            && p.true_peak_dbtp.is_finite())
            || p.duck_db > 0.0
            || p.bed_lufs > p.stream_lufs
            || p.true_peak_dbtp > 0.0
        {
            return Err(LibraryError::Parse("policy levels out of range".into()));
        }
        let hours: Vec<u8> = p.time_of_day.iter().map(|t| t.from_hour_utc).collect();
        if hours.iter().any(|h| *h > 23) || hours.windows(2).any(|w| w[0] >= w[1]) {
            return Err(LibraryError::Parse(
                "time_of_day hours must be 0-23 and strictly ascending".into(),
            ));
        }
        Ok(p)
    }
}

/// One catalog record. Fields the pipeline does not use are ignored.
#[derive(Debug, Clone, Deserialize)]
pub struct CatalogTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub source_url: Option<String>,
    pub declared_license: Option<String>,
    pub sha256: Option<String>,
    pub local_path: Option<String>,
    pub status: String,
    #[serde(default)]
    pub credit_text: Option<String>,
    #[serde(default)]
    pub licence_url: Option<String>,
    #[serde(default)]
    pub style_mismatch: Option<String>,
    /// Rotation roles (`signature`, `morning`, `daytime`, ...).
    #[serde(default)]
    pub roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    tracks: Vec<CatalogTrack>,
}

#[derive(Debug)]
pub enum LibraryError {
    Io(std::io::Error),
    Parse(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::Io(e) => write!(f, "io: {e}"),
            LibraryError::Parse(e) => write!(f, "parse: {e}"),
        }
    }
}

impl std::error::Error for LibraryError {}

/// Why a catalog record is not playable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    NoLocalFile,
    UnsafePath,
    MissingFile,
    NoHash,
    HashMismatch,
    Undecodable(String),
    TooShort,
    TooLong,
    DuplicateId,
}

/// Size and duration bounds applied to every track.
#[derive(Debug, Clone, Copy)]
pub struct LibraryLimits {
    pub max_file_bytes: u64,
    pub max_seconds: u64,
    /// Minimum decoded length in frames at 48 kHz (must exceed two crossfades).
    pub min_frames: u64,
}

impl LibraryLimits {
    #[must_use]
    pub fn for_policy(policy: &MusicPolicy) -> Self {
        LibraryLimits {
            max_file_bytes: 512 * 1024 * 1024,
            max_seconds: 20 * 60,
            min_frames: 2 * policy.crossfade_samples + 1,
        }
    }
}

/// A verified, playable track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub path: PathBuf,
    pub sha256: String,
    /// Length in frames once converted to 48 kHz.
    pub frames: u64,
    /// Rate of the file itself (decoding bounds are computed from it).
    pub file_rate: u32,
    pub file_frames: u64,
    pub credit: String,
    /// The short credit shown on air: title, artist and licence.
    pub on_air_credit: String,
    pub roles: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    /// Eligible tracks, ordered by id.
    pub tracks: Vec<Track>,
    pub rejected: Vec<(String, Rejection)>,
    pub limits: Option<LibraryLimits>,
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    station_contracts::observation::lower_hex(&Sha256::digest(bytes))
}

fn credit_line(t: &CatalogTrack) -> String {
    match &t.credit_text {
        Some(c) if !c.trim().is_empty() => c.clone(),
        _ => {
            let lic = t.declared_license.as_deref().unwrap_or("licence on file");
            format!("\"{}\" by {} ({})", t.title, t.artist, lic)
        }
    }
}

fn on_air_credit(t: &CatalogTrack) -> String {
    let licence = t
        .declared_license
        .as_deref()
        .map_or_else(|| "licence on file".to_string(), |l| l.replace('-', " "));
    format!("\"{}\" by {} ({licence})", t.title, t.artist)
}

fn safe_relative(p: &str) -> Option<&Path> {
    let path = Path::new(p);
    if p.is_empty() || path.is_absolute() {
        return None;
    }
    path.components()
        .all(|c| matches!(c, Component::Normal(_)))
        .then_some(path)
}

impl Library {
    /// An empty library: the mixer outputs silence for music.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Load `catalog_path`; local paths resolve against its directory.
    pub fn load(catalog_path: &Path, policy: &MusicPolicy) -> Result<Self, LibraryError> {
        Self::load_with(catalog_path, policy, LibraryLimits::for_policy(policy))
    }

    pub fn load_with(
        catalog_path: &Path,
        _policy: &MusicPolicy,
        limits: LibraryLimits,
    ) -> Result<Self, LibraryError> {
        let text = std::fs::read_to_string(catalog_path).map_err(LibraryError::Io)?;
        let file: CatalogFile =
            serde_json::from_str(&text).map_err(|e| LibraryError::Parse(e.to_string()))?;
        let root = catalog_path.parent().unwrap_or(Path::new("."));
        let mut lib = Library {
            limits: Some(limits),
            ..Library::default()
        };
        for rec in &file.tracks {
            if lib.tracks.iter().any(|t| t.id == rec.id) {
                lib.rejected.push((rec.id.clone(), Rejection::DuplicateId));
                continue;
            }
            match check(rec, root, &limits) {
                Ok(t) => lib.tracks.push(t),
                Err(r) => lib.rejected.push((rec.id.clone(), r)),
            }
        }
        lib.tracks.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(lib)
    }

    /// Read, hash-verify and decode a track to 48 kHz interleaved stereo.
    /// The bytes that are decoded are the bytes that were hashed.
    pub fn decode(&self, track: &Track) -> Result<Vec<f32>, Rejection> {
        let limits = self.limits.ok_or(Rejection::NoLocalFile)?;
        let bytes = read(&track.path, &limits)?;
        if sha256_hex(&bytes) != track.sha256 {
            return Err(Rejection::HashMismatch);
        }
        let raw = pcm::decode_bytes(&bytes, track.file_frames)
            .map_err(|e| Rejection::Undecodable(e.to_string()))?;
        drop(bytes);
        let pcm = pcm::to_stereo_48k(&raw);
        if pcm.len() as u64 != track.frames * 2 {
            return Err(Rejection::Undecodable(
                "length differs from the verified header".into(),
            ));
        }
        Ok(pcm)
    }

    /// Credit lines for the given track ids, in order, without duplicates.
    pub fn credits_for<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids {
            if let Some(t) = self.tracks.iter().find(|t| t.id == id)
                && !out.contains(&t.credit)
            {
                out.push(t.credit.clone());
            }
        }
        out
    }
}

fn read(path: &Path, limits: &LibraryLimits) -> Result<Vec<u8>, Rejection> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => return Err(Rejection::UnsafePath),
        Err(_) => return Err(Rejection::MissingFile),
    }
    pcm::read_bounded(path, limits.max_file_bytes).map_err(|e| match e {
        DecodeError::TooLong => Rejection::TooLong,
        _ => Rejection::MissingFile,
    })
}

fn check(rec: &CatalogTrack, root: &Path, limits: &LibraryLimits) -> Result<Track, Rejection> {
    let rel = rec.local_path.as_deref().ok_or(Rejection::NoLocalFile)?;
    let rel = safe_relative(rel).ok_or(Rejection::UnsafePath)?;
    let path = root.join(rel);
    let want = rec
        .sha256
        .as_deref()
        .ok_or(Rejection::NoHash)?
        .to_ascii_lowercase();
    if want.len() != 64 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Rejection::NoHash);
    }
    let bytes = read(&path, limits)?;
    if sha256_hex(&bytes) != want {
        return Err(Rejection::HashMismatch);
    }
    let probe = pcm::probe_bytes(&bytes).map_err(|e| Rejection::Undecodable(e.to_string()))?;
    if probe.frames > limits.max_seconds * u64::from(probe.sample_rate) {
        return Err(Rejection::TooLong);
    }
    let frames = pcm::resampled_len(probe.frames, probe.sample_rate, SAMPLE_RATE);
    if frames < limits.min_frames {
        return Err(Rejection::TooShort);
    }
    Ok(Track {
        id: rec.id.clone(),
        title: rec.title.clone(),
        artist: rec.artist.clone(),
        path,
        sha256: want,
        frames,
        file_rate: probe.sample_rate,
        file_frames: probe.frames,
        credit: credit_line(rec),
        on_air_credit: on_air_credit(rec),
        roles: rec.roles.clone(),
    })
}
