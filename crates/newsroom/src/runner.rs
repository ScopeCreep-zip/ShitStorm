//! One pass of the `run` loop, and what it does when storage is full.
//!
//! A full disk or database (`SQLITE_FULL`, `ENOSPC`, quota) must not end the
//! service: a crash loop would stop the airing-status updates too. On such
//! an error the pass logs the cause, stops the non-essential writes (spool
//! ingestion, retention, new publications) and retries them after a backoff
//! that doubles up to `STORAGE_RETRY_MAX`. Playout keeps the last valid
//! publication, which carries its own expiry; `export/airing.json` turns
//! stale when it expires, as it does while paused. Any other error still
//! ends the service, so systemd restarts it with a fresh state.

use std::path::Path;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::export::{self, ExportOutcome};
use crate::ingest;
use crate::publish::{self, PublishOutcome};
use crate::store::Store;
use crate::timeutil::HOUR;

pub const STORAGE_RETRY_MIN: i64 = 30;
pub const STORAGE_RETRY_MAX: i64 = 600;

/// `ENOSPC` and `EDQUOT` on Linux and the BSDs.
const NO_SPACE_ERRNOS: &[i32] = &[28, 69, 122];

impl Error {
    /// The write failed for want of space, not because of its content.
    pub fn is_storage_full(&self) -> bool {
        match self {
            Error::Sql(rusqlite::Error::SqliteFailure(e, _)) => {
                e.code == rusqlite::ErrorCode::DiskFull
            }
            Error::Io(e) => {
                matches!(
                    e.kind(),
                    std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded
                ) || e
                    .raw_os_error()
                    .is_some_and(|n| NO_SPACE_ERRNOS.contains(&n))
            }
            _ => false,
        }
    }
}

/// Storage state across passes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageHealth {
    /// Writes resume at this time; `None` while storage is healthy.
    pub retry_at: Option<i64>,
    backoff: i64,
}

impl StorageHealth {
    pub fn writes_allowed(&self, now: i64) -> bool {
        self.retry_at.is_none_or(|t| now >= t)
    }

    /// Absorb a storage-full error into a backoff; return any other error.
    pub fn absorb(&mut self, e: Error, now: i64) -> Result<()> {
        if !e.is_storage_full() {
            return Err(e);
        }
        self.backoff = (self.backoff * 2).clamp(STORAGE_RETRY_MIN, STORAGE_RETRY_MAX);
        self.retry_at = Some(now + self.backoff);
        eprintln!(
            "newsroom: storage full ({e}); ingestion, retention and publishing paused, retry in {}s",
            self.backoff
        );
        Ok(())
    }

    fn recovered(&mut self) {
        if self.retry_at.take().is_some() {
            eprintln!("newsroom: storage writable again; resuming");
        }
        self.backoff = 0;
    }
}

/// State the `run` loop carries between passes.
#[derive(Debug, Clone)]
pub struct Runner {
    last_prune: i64,
    was_paused: bool,
    /// Inputs applied while paused stay pending; so do any applied before a
    /// restart, hence the first pass always derives. It publishes only if
    /// that changes what airs or the publication on air is due for refresh.
    pending: bool,
    /// Stale flag last written to `export/airing.json`.
    airing_stale: Option<bool>,
    pub storage: StorageHealth,
}

impl Default for Runner {
    fn default() -> Self {
        Runner {
            last_prune: i64::MIN,
            was_paused: false,
            pending: true,
            airing_stale: None,
            storage: StorageHealth::default(),
        }
    }
}

impl Runner {
    /// One pass: ingest, prune, publish when due, then the airing status.
    pub fn step(&mut self, cfg: &Config, state: &Path, store: &mut Store, now: i64) -> Result<()> {
        if self.storage.writes_allowed(now) {
            match self.writes(cfg, state, store, now) {
                Ok(()) => self.storage.recovered(),
                Err(e) => self.storage.absorb(e, now)?,
            }
        }
        // While paused, stalled or out of space, the public status must say
        // the publication on air is stale once it expires.
        if let Some(p) = store.latest_publication()? {
            let stale = !p.is_current(now);
            if self.airing_stale != Some(stale) {
                match export::write_airing(state, &p, now) {
                    Ok(ExportOutcome::Written) => self.airing_stale = Some(stale),
                    Ok(ExportOutcome::Withheld(why)) => {
                        eprintln!("publish: airing status withheld: {why}");
                        self.airing_stale = Some(stale);
                    }
                    Err(e) => self.storage.absorb(e, now)?,
                }
            }
        }
        Ok(())
    }

    fn writes(&mut self, cfg: &Config, state: &Path, store: &mut Store, now: i64) -> Result<()> {
        let report = ingest::ingest_spool(store, state, now)?;
        log_ingest(&report);
        self.pending |= report.changed();
        if now.saturating_sub(self.last_prune) >= HOUR {
            publish::prune(cfg, state, store, now)?;
            self.last_prune = now;
        }
        let expiring = store
            .latest_publication()?
            .as_ref()
            .is_none_or(|p| publish::due_for_refresh(p, now));
        if publish::paused(state) {
            if !self.was_paused {
                eprintln!("publish: paused by control/pause-publication");
            }
            self.was_paused = true;
        } else {
            self.was_paused = false;
            if self.pending || expiring {
                let outcome = publish::publish_if_changed(cfg, state, store, now)?;
                log_publish(&outcome);
                self.pending = false;
                if matches!(outcome, PublishOutcome::Published(_)) {
                    self.airing_stale = Some(false);
                }
            }
        }
        Ok(())
    }
}

pub fn log_ingest(report: &ingest::IngestReport) {
    for name in &report.applied {
        eprintln!("ingest: applied {name}");
    }
    for name in &report.duplicates {
        eprintln!("ingest: already applied {name}");
    }
    for (name, reason) in &report.rejected {
        eprintln!("ingest: rejected {name}: {reason}");
    }
}

pub fn log_publish(outcome: &PublishOutcome) {
    match outcome {
        PublishOutcome::Published(p) => {
            eprintln!("publish: revision {} {}", p.revision, p.publication_id);
        }
        PublishOutcome::Paused => eprintln!("publish: paused by control/pause-publication"),
        PublishOutcome::Unchanged { standing } => {
            eprintln!("publish: nothing on air changes; revision {standing} stands");
        }
    }
}
