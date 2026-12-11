//! Publishing: assemble the immutable `Publication`, commit it, then write
//! `publication/revisions/<revision>.json`, the validated public export
//! under `export/` and, last, `publication/current.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use station_contracts::extension::Facts;
use station_contracts::lookups::{
    ALIAS_LOOKUPS_PER_CVE, CVE_LOOKUPS_MAX, CVE_LOOKUPS_PATH, CVE_LOOKUPS_VERSION, CveLookups,
    NETWORK_LOOKUPS_MAX, NETWORK_LOOKUPS_PATH, NETWORK_LOOKUPS_VERSION, NetworkLookups,
};
use station_contracts::publication::{
    PUBLICATION_SCHEMA_VERSION, Publication, PublishedClaim, ScoreUnknown,
};

use crate::config::Config;
use crate::derive::{Derived, Snapshot, derive};
use crate::error::Result;
pub use crate::export::{EXPORT_CURRENT_PATH, export_projection};
use crate::export::{ExportInputs, ExportOutcome, write_export};
use crate::rules;
use crate::store::{NetworkAnswer, Store, StoredObservation};
use crate::util::{atomic_write, sha256_hex};

pub const CURRENT_PATH: &str = "publication/current.json";
pub const REVISIONS_DIR: &str = "publication/revisions";
pub const PAUSE_FLAG: &str = "control/pause-publication";

#[derive(Debug, Clone, PartialEq)]
pub enum PublishOutcome {
    Published(Box<Publication>),
    /// `control/pause-publication` exists; nothing was written.
    Paused,
    /// The derivation airs what revision `standing` airs, apart from the
    /// fields a refresh alone moves (`Publication::content_digest`), and
    /// that revision is not yet due for refresh; nothing was written.
    Unchanged {
        standing: u64,
    },
}

/// The publication on air must be replaced by now: `REFRESH_MARGIN` before
/// it lapses, so playout never airs past `valid_until` while the newsroom
/// runs (02 "Publish immutable approved snapshots, including … expiry").
pub fn due_for_refresh(publication: &Publication, now: i64) -> bool {
    now >= publication.valid_until_unix - rules::REFRESH_MARGIN
}

/// Assemble a publication. The id is a hash of the content, so identical
/// content at the same revision has the same id.
pub fn build(cfg: &Config, derived: &Derived, revision: u64, as_of: i64) -> Result<Publication> {
    let mut publication = Publication {
        schema_version: PUBLICATION_SCHEMA_VERSION,
        publication_id: String::new(),
        revision,
        created_unix: as_of,
        valid_until_unix: as_of + rules::PUBLICATION_VALIDITY,
        policy_version: cfg.policy_version(),
        credits: derived.credits.clone(),
        claims: published_claims(derived),
        views: derived.views.clone(),
    };
    let digest = sha256_hex(&serde_json::to_vec(&publication)?);
    publication.publication_id = format!("pub-{}", &digest[..32]);
    Ok(publication)
}

/// The claims view items name, as pages bind them: every claim of the
/// derivation, in claim-store order.
fn published_claims(derived: &Derived) -> Vec<PublishedClaim> {
    derived
        .claims
        .iter()
        .map(|c| PublishedClaim {
            claim_id: c.claim_id.clone(),
            text: c.text.clone(),
            kind: c.kind.as_str().into(),
            verification: c.verification.into(),
            credit_ids: c.credits.iter().map(|k| k.credit_id.clone()).collect(),
        })
        .collect()
}

pub fn to_bytes(publication: &Publication) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(publication)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Write the files for a committed publication. Safe to repeat. An export
/// that fails validation is withheld and logged; the publication still airs
/// with its on-air credits (02 "Companion public ledger").
pub fn write_outputs(
    cfg: &Config,
    state: &Path,
    store: &Store,
    publication: &Publication,
) -> Result<()> {
    let bytes = to_bytes(publication)?;
    let revision = format!("{}.json", publication.revision);
    atomic_write(&state.join(REVISIONS_DIR).join(&revision), &bytes)?;
    let claims = store.publication_claims(publication.revision)?;
    let inputs = ExportInputs {
        publication,
        claims: &claims,
        archive: &store.correction_archive()?,
        history: &store.publication_history()?,
        advisories: &store.advisory_index()?,
        site: &cfg.site,
        now: publication.created_unix,
    };
    if let ExportOutcome::Withheld(why) = write_export(cfg, state, &inputs)? {
        eprintln!(
            "publish: export for revision {} withheld: {why}",
            publication.revision
        );
    }
    // Last: playout only ever sees a publication whose revision file exists.
    atomic_write(&state.join(CURRENT_PATH), &bytes)?;
    Ok(())
}

pub fn read_current(state: &Path) -> Result<Option<Publication>> {
    match fs::read(state.join(CURRENT_PATH)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn paused(state: &Path) -> bool {
    state.join(PAUSE_FLAG).exists()
}

/// If the database holds a newer publication than the files show (a crash
/// between commit and write), write the files now.
pub fn reconcile(cfg: &Config, state: &Path, store: &Store) -> Result<()> {
    if paused(state) {
        return Ok(());
    }
    let Some(latest) = store.latest_publication()? else {
        return Ok(());
    };
    let on_disk = read_current(state).ok().flatten().map(|p| p.revision);
    if on_disk != Some(latest.revision) {
        write_outputs(cfg, state, store, &latest)?;
    }
    Ok(())
}

/// Derive at `as_of` and publish the next revision, unless paused.
pub fn publish(
    cfg: &Config,
    state: &Path,
    store: &mut Store,
    as_of: i64,
) -> Result<PublishOutcome> {
    publish_when(cfg, state, store, as_of, false)
}

/// Derive at `as_of` and publish the next revision only if it airs
/// something the latest one does not, or the latest is due for refresh
/// (docs/08 "Revision churn"). A source turning stale or fresh changes
/// `source_health` and the items it supports, so it still publishes.
pub fn publish_if_changed(
    cfg: &Config,
    state: &Path,
    store: &mut Store,
    as_of: i64,
) -> Result<PublishOutcome> {
    publish_when(cfg, state, store, as_of, true)
}

fn publish_when(
    cfg: &Config,
    state: &Path,
    store: &mut Store,
    as_of: i64,
    only_if_changed: bool,
) -> Result<PublishOutcome> {
    if paused(state) {
        return Ok(PublishOutcome::Paused);
    }
    let networks = store.load_network_countries(as_of)?;
    let snapshot = Snapshot::new(store.load_observations(as_of)?, as_of)
        .with_checks(store.load_source_checks(as_of)?)
        .with_networks(networks.clone());
    let mut prior = store.load_prior()?;
    prior.aired = crate::aired::load(state);
    store.write_station_days(as_of)?;
    prior.station = store.load_station_record()?;
    let derived = derive(cfg, &snapshot, &prior);
    let revision = store.latest_revision()? + 1;
    let publication = build(cfg, &derived, revision, as_of)?;
    if only_if_changed
        && let Some(latest) = store.latest_publication()?
        && !due_for_refresh(&latest, as_of)
        && latest.content_digest()? == publication.content_digest()?
    {
        return Ok(PublishOutcome::Unchanged {
            standing: latest.revision,
        });
    }
    // Commit first: the database is the record; files follow and can be
    // rewritten from it by `reconcile`.
    store.commit_publication(
        &publication,
        &derived.evidence,
        &derived.rejected,
        &derived.ledger,
        &derived.new_corrections,
        &derived.claims,
    )?;
    write_outputs(cfg, state, store, &publication)?;
    // A lost request only delays a score; the publication stands.
    if let Err(e) = write_lookups(state, &publication, &snapshot.observations) {
        eprintln!("publish: could not write {CVE_LOOKUPS_PATH}: {e}");
    }
    if let Err(e) = write_network_lookups(state, &publication, &networks, as_of) {
        eprintln!("publish: could not write {NETWORK_LOOKUPS_PATH}: {e}");
    }
    Ok(PublishOutcome::Published(Box::new(publication)))
}

/// Ask the broker for the CVE Program record of every card on air that
/// has none (`ScoreUnknown::NotRetrieved`), for every card's CVE from the
/// enrichment sources (NIST NVD, OSV), and from OSV for the records its
/// current record of a card's CVE lists as aliases in other databases:
/// the first [`ALIAS_LOOKUPS_PER_CVE`], GitHub's reviewed advisory first.
/// Only a CVE record's aliases are followed, so a chain stops there.
pub fn write_lookups(
    state: &Path,
    publication: &Publication,
    observations: &[StoredObservation],
) -> Result<()> {
    let cards: Vec<&str> = publication
        .views
        .vulnerabilities
        .iter()
        .map(|c| c.cve_id.as_str())
        .take(CVE_LOOKUPS_MAX)
        .collect();
    let mut osv_alias_ids: Vec<String> = Vec::new();
    for o in observations {
        if o.superseded || !cards.contains(&o.obs.record_id.as_str()) {
            continue;
        }
        for f in &o.facts {
            let Facts::DatabaseAliases { ids } = f else {
                continue;
            };
            let mut ranked: Vec<&String> = ids.iter().collect();
            ranked.sort_by_key(|id| !id.starts_with("GHSA-"));
            for id in ranked.into_iter().take(ALIAS_LOOKUPS_PER_CVE) {
                if !osv_alias_ids.contains(id) {
                    osv_alias_ids.push(id.clone());
                }
            }
        }
    }
    let lookups = CveLookups {
        version: CVE_LOOKUPS_VERSION,
        cve_ids: publication
            .views
            .vulnerabilities
            .iter()
            .filter(|c| c.cvss_unknown == Some(ScoreUnknown::NotRetrieved))
            .map(|c| c.cve_id.clone())
            .take(CVE_LOOKUPS_MAX)
            .collect(),
        enrich_ids: cards.iter().map(|c| (*c).to_string()).collect(),
        osv_alias_ids,
    };
    atomic_write(
        &state.join(CVE_LOOKUPS_PATH),
        &serde_json::to_vec(&lookups)?,
    )?;
    Ok(())
}

/// How long IODA's answer on a network's countries stands before it is
/// asked again. The relation comes from IODA's geolocation of the
/// network's address space, which its answers do not date; a week keeps a
/// network that moves within a week of the move at one request a week
/// (docs/08 "Network outages placed by country").
pub const NETWORK_COUNTRIES_REFRESH: i64 = 7 * crate::timeutil::DAY;

/// Ask the broker for the countries IODA relates each network outage on
/// air to, when no answer is held or the held one is older than
/// [`NETWORK_COUNTRIES_REFRESH`].
pub fn write_network_lookups(
    state: &Path,
    publication: &Publication,
    held: &BTreeMap<String, NetworkAnswer>,
    as_of: i64,
) -> Result<()> {
    let mut asns: Vec<String> = Vec::new();
    for item in &publication.views.outages {
        let Some(asn) = item.entity_code.strip_prefix("AS") else {
            continue;
        };
        let current = held
            .get(asn)
            .is_some_and(|a| as_of - a.received_unix < NETWORK_COUNTRIES_REFRESH);
        if item.entity_type == "network" && !current && !asns.iter().any(|a| a == asn) {
            asns.push(asn.to_string());
        }
    }
    asns.truncate(NETWORK_LOOKUPS_MAX);
    let lookups = NetworkLookups {
        version: NETWORK_LOOKUPS_VERSION,
        asns,
    };
    atomic_write(
        &state.join(NETWORK_LOOKUPS_PATH),
        &serde_json::to_vec(&lookups)?,
    )?;
    Ok(())
}

/// Apply retention to the database and to the revision files that go with
/// pruned publications. The public site follows on its next generation,
/// which carries forward only retained revisions.
pub fn prune(cfg: &Config, state: &Path, store: &mut Store, as_of: i64) -> Result<()> {
    let report = store.prune(
        as_of,
        cfg.retention.normalized_observations_target,
        cfg.retention.publication_ledger_target,
    )?;
    store.prune_aggregates(as_of, cfg.retention.daily_aggregates_target)?;
    prune_rejected(state, cfg.retention.raw_spool_max, as_of);
    if let Some(max) = report.max_pruned_revision {
        {
            let Ok(entries) = fs::read_dir(state.join(REVISIONS_DIR)) else {
                return Ok(());
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(rev) = name
                    .strip_suffix(".json")
                    .and_then(|n| n.parse::<u64>().ok())
                    && rev <= max
                {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
    Ok(())
}

/// Remove observation files moved to `spool/rejected/` more than `days`
/// days before `as_of` (runtime profile `raw_spool_max`). Only the
/// newsroom's own files at the top level; the parser keeps its per-source
/// folders.
fn prune_rejected(state: &Path, days: i64, as_of: i64) {
    let Ok(entries) = fs::read_dir(state.join(crate::ingest::REJECTED_DIR)) else {
        return;
    };
    let cutoff = as_of - days * crate::timeutil::DAY;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs().cast_signed());
        if meta.is_file() && modified.is_some_and(|m| m < cutoff) {
            match fs::remove_file(entry.path()) {
                Ok(()) => eprintln!(
                    "retention: removed rejected spool file {}",
                    entry.file_name().to_string_lossy()
                ),
                Err(e) => eprintln!(
                    "retention: cannot remove rejected spool file {}: {e}",
                    entry.file_name().to_string_lossy()
                ),
            }
        }
    }
}
