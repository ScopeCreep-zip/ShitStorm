//! Records fetched by name for the newsroom (`station_contracts::lookups`):
//! the CVE Program record of each card on air that has none, so its score
//! is not shown as missing merely because the hourly delta never carried
//! the CVE, every card's record from the enrichment sources (NIST NVD,
//! OSV) and OSV's records under the card's aliases in other databases
//! (GHSA, PYSEC), and the countries IODA relates each network outage on air to.
//! The ids come from files another station identity writes, so each is
//! checked to be a CVE id, a database id or an AS number before it reaches a URL, and the
//! request goes only to the origin the owning source's registry entry
//! names.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use station_contracts::lookups::{
    CVE_LOOKUPS_PATH, CveLookups, NETWORK_LOOKUPS_PATH, NetworkLookups,
};
use time::OffsetDateTime;

use crate::broker::{Broker, Outcome, SourceReport};
use crate::config::{
    LOOKUP_ADAPTER_CVE_RECORD, LOOKUP_ADAPTER_NETWORK_COUNTRIES, LOOKUP_ADAPTER_OSV,
    LOOKUP_ADAPTERS_ENRICH, Source,
};
use crate::cursor::Cursor;

/// Most records requested in one cycle; the rest wait for the next.
pub const LOOKUPS_PER_CYCLE: usize = 16;

/// When each (owner, id) was last requested, and each owner's last
/// request. In memory: after a restart each id still wanted is asked for
/// once more, paced by the owner's `spacing_seconds`.
#[derive(Default)]
pub struct Attempts(Mutex<Requests>);

#[derive(Default)]
struct Requests {
    ids: HashMap<(String, String), OffsetDateTime>,
    last: HashMap<String, OffsetDateTime>,
}

impl Broker {
    /// Fetch, for every enabled source with a lookup, the wanted records
    /// not requested within its poll interval. Each body is spooled under
    /// the owning source with the lookup's adapter; nothing is held on a
    /// cursor, since each record is asked for only while it is wanted.
    pub fn run_lookups(&self, now: OffsetDateTime) -> Vec<SourceReport> {
        let owners: Vec<&Source> = self
            .registry()
            .sources
            .iter()
            .filter(|s| s.live_enabled && s.lookup.is_some())
            .collect();
        if owners.is_empty() {
            return Vec::new();
        }
        let cves: Option<CveLookups> = self.wanted(CVE_LOOKUPS_PATH);
        let networks: Option<NetworkLookups> = self.wanted(NETWORK_LOOKUPS_PATH);
        let mut reports = Vec::new();
        for owner in owners {
            let Some(lookup) = &owner.lookup else {
                continue;
            };
            let ids = if lookup.adapter == LOOKUP_ADAPTER_CVE_RECORD {
                cves.as_ref().map(CveLookups::valid_ids)
            } else if lookup.adapter == LOOKUP_ADAPTER_OSV {
                // One list, so the owner's request times cover both.
                cves.as_ref().map(|c| {
                    let mut ids = c.valid_enrich_ids();
                    ids.extend(c.valid_osv_alias_ids());
                    ids
                })
            } else if LOOKUP_ADAPTERS_ENRICH.contains(&lookup.adapter.as_str()) {
                cves.as_ref().map(CveLookups::valid_enrich_ids)
            } else if lookup.adapter == LOOKUP_ADAPTER_NETWORK_COUNTRIES {
                networks.as_ref().map(NetworkLookups::valid_ids)
            } else {
                None
            };
            if let Some(ids) = ids {
                reports.extend(self.lookups_of(owner, &ids, now));
            }
        }
        reports
    }

    /// The newsroom's request file at `relative`; `None` when it has
    /// written none yet, or (logged) when it cannot be read.
    fn wanted<T: DeserializeOwned>(&self, relative: &str) -> Option<T> {
        match std::fs::read(self.state_dir.join(relative)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| eprintln!("station-broker: {relative} is not readable: {e}"))
                .ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("station-broker: {relative}: {}", e.kind());
                None
            }
        }
    }

    fn lookups_of(&self, owner: &Source, ids: &[&str], now: OffsetDateTime) -> Vec<SourceReport> {
        let Some(lookup) = &owner.lookup else {
            return Vec::new();
        };
        let interval = owner.poll_interval();
        let spacing = time::Duration::seconds(i64::try_from(lookup.spacing_seconds).unwrap_or(60));
        let due: Vec<String> = {
            let mut requests = self
                .lookups
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            requests
                .ids
                .retain(|(o, id), _| *o != owner.id || ids.contains(&id.as_str()));
            // A spaced lookup asks for one record a cycle, and none until
            // its spacing has passed since the last.
            let room = if spacing.is_zero() {
                LOOKUPS_PER_CYCLE
            } else {
                usize::from(
                    requests
                        .last
                        .get(&owner.id)
                        .is_none_or(|&t| now - t >= spacing),
                )
            };
            let due: Vec<String> = ids
                .iter()
                .copied()
                .filter(|id| {
                    requests
                        .ids
                        .get(&(owner.id.clone(), (*id).to_string()))
                        .is_none_or(|&t| now - t >= interval)
                })
                .take(room)
                .map(str::to_string)
                .collect();
            for id in &due {
                requests.ids.insert((owner.id.clone(), id.clone()), now);
                requests.last.insert(owner.id.clone(), now);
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
                // Only an enrichment lookup asks for every card, so only
                // there is a missing record an expected answer.
                Err(e)
                    if e.status == Some(404)
                        && LOOKUP_ADAPTERS_ENRICH.contains(&endpoint.adapter.as_str()) =>
                {
                    Outcome::NotHeld
                }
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
