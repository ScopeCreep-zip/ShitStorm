//! Records fetched by name for the newsroom (`station_contracts::lookups`):
//! the CVE Program record of each card on air that has none, so its score
//! is not shown as missing merely because the hourly delta never carried
//! the CVE. The ids come from a file another station identity writes, so
//! each is checked to be a CVE id before it reaches a URL, and the request
//! goes only to the origin the owning source's registry entry names.

use std::collections::HashMap;
use std::sync::Mutex;

use station_contracts::lookups::{CVE_LOOKUPS_PATH, CveLookups};
use time::OffsetDateTime;

use crate::broker::{Broker, Outcome, SourceReport};
use crate::config::LOOKUP_ADAPTER_CVE_RECORD;
use crate::cursor::Cursor;

/// Most records requested in one cycle; the rest wait for the next.
pub const LOOKUPS_PER_CYCLE: usize = 16;

/// When each id was last requested. In memory: after a restart each id
/// still wanted is asked for once more, which the provider's rate limit
/// (25,000 requests a minute) absorbs.
#[derive(Default)]
pub struct Attempts(Mutex<HashMap<String, OffsetDateTime>>);

impl Broker {
    /// Fetch the wanted records not requested within the owning source's
    /// poll interval. Each body is spooled under the owning source with the
    /// lookup's adapter; nothing is held on a cursor, since each record is
    /// asked for only until the newsroom has it.
    pub fn run_lookups(&self, now: OffsetDateTime) -> Vec<SourceReport> {
        let Some(owner) = self.registry().sources.iter().find(|s| {
            s.live_enabled
                && s.lookup
                    .as_ref()
                    .is_some_and(|l| l.adapter == LOOKUP_ADAPTER_CVE_RECORD)
        }) else {
            return Vec::new();
        };
        let path = self.state_dir.join(CVE_LOOKUPS_PATH);
        let wanted: CveLookups = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("station-broker: {CVE_LOOKUPS_PATH} is not readable: {e}");
                    return Vec::new();
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                eprintln!("station-broker: {CVE_LOOKUPS_PATH}: {}", e.kind());
                return Vec::new();
            }
        };
        let interval = owner.poll_interval();
        let due: Vec<String> = {
            let mut attempts = self
                .lookups
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let ids = wanted.valid_ids();
            attempts.retain(|id, _| ids.contains(&id.as_str()));
            let due: Vec<String> = ids
                .into_iter()
                .filter(|id| attempts.get(*id).is_none_or(|&t| now - t >= interval))
                .take(LOOKUPS_PER_CYCLE)
                .map(str::to_string)
                .collect();
            for id in &due {
                attempts.insert(id.clone(), now);
            }
            due
        };
        let mut reports = Vec::new();
        for id in due {
            let Some(endpoint) = owner.lookup_endpoint(&id) else {
                continue;
            };
            let key = format!("{}#{id}", owner.id);
            let (result, attempts) =
                self.fetch_with_retries(&endpoint, &Cursor::default(), "-lookup");
            let outcome = match result {
                Ok(done) => Self::record_success(done, &mut Cursor::default(), now),
                Err(e) => Outcome::Failed {
                    kind: e.kind.code(),
                    status: e.status,
                    detail: e.detail,
                    attempts,
                },
            };
            crate::outcome::log_outcome(&key, &outcome);
            reports.push(SourceReport {
                source_id: key,
                outcome,
            });
        }
        reports
    }
}
