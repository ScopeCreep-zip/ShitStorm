//! Station identity and the reviewed local content compiled into pages.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::sources::SourceDirectory;
use crate::time::Zone;
use crate::{EVERGREEN_PATH, STATION_PATH, TIP_MAX_CHARS};

#[derive(Debug)]
pub enum LoadError {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, serde_json::Error),
    Invalid(PathBuf, String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(path, err) => write!(f, "{}: {err}", path.display()),
            LoadError::Parse(path, err) => write!(f, "{}: {err}", path.display()),
            LoadError::Invalid(path, why) => write!(f, "{}: {why}", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Consumer,
    Education,
    Continuity,
}

/// One reviewed, generic defensive tip. Local content, not a sourced claim.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tip {
    pub id: String,
    pub audiences: Vec<Audience>,
    pub heading: String,
    pub text: String,
    /// The reviewed screen form of the text; on load it is set in upper
    /// case on lines of at most 32 characters, at most three (docs/08
    /// "Display forms").
    pub display: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvergreenFile {
    #[expect(
        dead_code,
        reason = "The evergreen file must still supply schema_version under deny_unknown_fields"
    )]
    schema_version: u32,
    #[expect(
        dead_code,
        reason = "The evergreen file must still supply status under deny_unknown_fields"
    )]
    status: String,
    tips: Vec<Tip>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StationFile {
    name: String,
    tagline: String,
    timezone: String,
    #[serde(default)]
    #[expect(
        dead_code,
        reason = "The renderer reads the reduced-motion switch; the station file schema accepts it here"
    )]
    reduced_motion: bool,
    #[serde(default)]
    #[expect(
        dead_code,
        reason = "The optional note is accepted by the station file schema but is never aired"
    )]
    note: Option<String>,
}

/// The on-air identity plus the reviewed evergreen library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    pub name: String,
    pub tagline: String,
    pub timezone: String,
    /// The zone `timezone` names, for the forecast's periods and days.
    pub zone: Zone,
    pub tips: Vec<Tip>,
    /// Registered sources and the products they feed, for source-status.
    pub sources: SourceDirectory,
}

impl Station {
    /// Load `config/station.json`, `production/evergreen.json` and the
    /// source directory from the configuration root. A timezone the
    /// bundled database does not know is an error, never shown as UTC.
    pub fn load(root: &Path) -> Result<Self, LoadError> {
        let station: StationFile = read_json(root, STATION_PATH)?;
        let mut evergreen: EvergreenFile = read_json(root, EVERGREEN_PATH)?;
        let path = root.join(EVERGREEN_PATH);
        for tip in &mut evergreen.tips {
            let Some(display) =
                crate::display::lines(&[&tip.display], crate::display::DETAIL_LINES)
            else {
                return Err(LoadError::Invalid(
                    path,
                    format!(
                        "tip `{}`: display does not fit {} lines of {} characters",
                        tip.id,
                        crate::display::DETAIL_LINES,
                        crate::display::LINE_CHARS
                    ),
                ));
            };
            tip.display = display;
            if tip.heading.trim().is_empty() || tip.text.trim().is_empty() {
                return Err(LoadError::Invalid(
                    path,
                    format!("tip `{}` is empty", tip.id),
                ));
            }
            if tip.text.chars().count() >= TIP_MAX_CHARS
                || tip.heading.chars().count() >= TIP_MAX_CHARS
            {
                return Err(LoadError::Invalid(
                    path,
                    format!("tip `{}` is not under {TIP_MAX_CHARS} characters", tip.id),
                ));
            }
        }
        if station.name.trim().is_empty() {
            return Err(LoadError::Invalid(
                root.join(STATION_PATH),
                "station name is empty".into(),
            ));
        }
        let zone = Zone::named(&station.timezone)
            .map_err(|why| LoadError::Invalid(root.join(STATION_PATH), why))?;
        Ok(Self {
            name: station.name,
            tagline: station.tagline,
            timezone: station.timezone,
            zone,
            tips: evergreen.tips,
            sources: SourceDirectory::load(root)?,
        })
    }
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de>>(
    root: &Path,
    relative: &str,
) -> Result<T, LoadError> {
    let path = root.join(relative);
    let text = fs::read_to_string(&path).map_err(|e| LoadError::Io(path.clone(), e))?;
    serde_json::from_str(&text).map_err(|e| LoadError::Parse(path, e))
}
