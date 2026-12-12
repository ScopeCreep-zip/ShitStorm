//! Per-source acquisition state, persisted atomically in
//! `state/acquisition/cursors.json`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CURSOR_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    /// Last time a request was attempted, whatever the result.
    pub last_attempt_at: Option<String>,
    /// Last time the provider answered 200 or 304.
    pub last_checked_at: Option<String>,
    /// Last time new bytes were spooled. A 304 does not move this.
    pub last_success_at: Option<String>,
    /// Validators of the last body the parser accepted. A fetch's validators
    /// wait in `pending` until then (02 "Verification": a body that fails to
    /// parse cannot advance the cursor).
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// SHA-256 of the last accepted body, to avoid re-spooling identical bytes.
    pub last_sha256: Option<String>,
    /// The newest spooled body the parser has not yet acknowledged.
    #[serde(default)]
    pub pending: Option<Pending>,
    pub last_receipt_id: Option<String>,
    pub consecutive_failures: u32,
    /// Machine-readable class of the most recent failure; cleared on success.
    pub last_failure: Option<String>,
    /// Next regular poll.
    pub next_poll_at: Option<String>,
    /// Not before this time after a failure or a provider `Retry-After`.
    pub backoff_until: Option<String>,
}

/// Validators held back until the parser accepts the body they describe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub receipt_id: String,
    pub sha256: String,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct CursorFile {
    version: u32,
    sources: BTreeMap<String, Cursor>,
}

#[derive(Debug)]
pub struct CursorStore {
    path: PathBuf,
    file: CursorFile,
}

impl CursorStore {
    /// Load the store. An unreadable file is set aside as
    /// `cursors.json.corrupt` and an empty store is used, so a damaged cursor
    /// file cannot take acquisition down.
    pub fn open(state_dir: &Path) -> io::Result<Self> {
        let dir = state_dir.join("acquisition");
        fs::create_dir_all(&dir)?;
        let path = dir.join("cursors.json");
        let file = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<CursorFile>(&text) {
                Ok(f) if f.version == CURSOR_VERSION => f,
                _ => {
                    eprintln!(
                        "station-broker: cursors.json unreadable; set aside as cursors.json.corrupt"
                    );
                    fs::rename(&path, dir.join("cursors.json.corrupt"))?;
                    CursorFile::default()
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => CursorFile::default(),
            Err(e) => return Err(e),
        };
        Ok(CursorStore {
            path,
            file: CursorFile {
                version: CURSOR_VERSION,
                sources: file.sources,
            },
        })
    }

    #[must_use]
    pub fn get(&self, source_id: &str) -> Cursor {
        self.file
            .sources
            .get(source_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Replace one source's cursor and persist the whole file: temp file,
    /// fsync, rename, fsync directory.
    pub fn put(&mut self, source_id: &str, cursor: Cursor) -> io::Result<()> {
        self.file.sources.insert(source_id.to_string(), cursor);
        let tmp = self.path.with_extension("json.tmp");
        let mut f = File::create(&tmp)?;
        serde_json::to_writer_pretty(&mut f, &self.file).map_err(io::Error::from)?;
        f.write_all(b"\n")?;
        f.sync_all()?;
        fs::rename(&tmp, &self.path)?;
        if let Some(dir) = self.path.parent().and_then(|d| File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        Ok(())
    }
}
