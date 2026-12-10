//! The newsroom's SQLite database: observation revisions, applied spool
//! files, published revisions with the evidence they rest on, the ledger of
//! correctable published items, and issued corrections. Single writer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use station_contracts::observation::{Observation, Payload};
use station_contracts::publication::{CorrectionItem, Credit, Publication};

use crate::claims::ClaimRecord;
use crate::error::{Error, Result};
use crate::timeutil::DAY;

mod claims;
mod receipts;

/// Applied in order; the index + 1 is the schema version it produces.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE observations (
        id INTEGER PRIMARY KEY,
        source_id TEXT NOT NULL,
        record_id TEXT NOT NULL,
        digest TEXT NOT NULL,
        kind TEXT NOT NULL,
        subject TEXT,
        first_received_unix INTEGER NOT NULL,
        last_received_unix INTEGER NOT NULL,
        body TEXT NOT NULL,
        UNIQUE (source_id, record_id, digest)
     );
     CREATE INDEX observations_kind_subject ON observations (kind, subject);
     CREATE INDEX observations_last_received ON observations (last_received_unix);
     CREATE TABLE applied_files (
        name TEXT NOT NULL,
        sha256 TEXT NOT NULL,
        applied_unix INTEGER NOT NULL,
        observations INTEGER NOT NULL,
        PRIMARY KEY (name, sha256)
     );
     CREATE TABLE publications (
        revision INTEGER PRIMARY KEY,
        publication_id TEXT NOT NULL,
        created_unix INTEGER NOT NULL,
        valid_until_unix INTEGER NOT NULL,
        body TEXT NOT NULL
     );
     CREATE TABLE publication_evidence (
        revision INTEGER NOT NULL REFERENCES publications (revision) ON DELETE CASCADE,
        observation_id INTEGER NOT NULL REFERENCES observations (id),
        PRIMARY KEY (revision, observation_id)
     );
     CREATE INDEX publication_evidence_observation ON publication_evidence (observation_id);
     CREATE TABLE published_items (
        key TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        source_id TEXT NOT NULL,
        label TEXT NOT NULL,
        facts TEXT NOT NULL,
        active INTEGER NOT NULL,
        last_revision INTEGER NOT NULL,
        last_published_unix INTEGER NOT NULL
     );
     CREATE TABLE corrections (
        correction_id TEXT PRIMARY KEY,
        issued_unix INTEGER NOT NULL,
        item TEXT NOT NULL,
        credits TEXT NOT NULL
     );",
    // Receipt records (02 "Polling and persistence"): what was fetched or
    // checked, when, by which parser; and the resolver's rejections per
    // publication (02 "Resolver contract", step 5).
    "CREATE TABLE receipts (
        receipt_id TEXT PRIMARY KEY,
        source_id TEXT NOT NULL,
        retrieved_unix INTEGER NOT NULL,
        outcome TEXT NOT NULL,
        http_status INTEGER NOT NULL,
        sha256 TEXT,
        observations INTEGER NOT NULL,
        parser_version TEXT NOT NULL,
        applied_unix INTEGER NOT NULL
     );
     CREATE INDEX receipts_source ON receipts (source_id, retrieved_unix);
     CREATE TABLE publication_rejections (
        revision INTEGER NOT NULL REFERENCES publications (revision) ON DELETE CASCADE,
        evidence_id TEXT NOT NULL,
        reason TEXT NOT NULL,
        PRIMARY KEY (revision, evidence_id, reason)
     );",
    claims::MIGRATION,
];

/// One stored observation revision with the times this store saw it.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredObservation {
    pub id: i64,
    /// Earliest and latest `received_at` across every delivery of this
    /// exact (source, record, digest).
    pub first_received: i64,
    pub last_received: i64,
    /// A different digest of the same record was seen more recently.
    pub superseded: bool,
    pub obs: Observation,
}

impl StoredObservation {
    /// Stable public evidence identifier: source, record and digest prefix.
    pub fn evidence_id(&self) -> String {
        let d = &self.obs.digest;
        format!(
            "{}:{}:{}",
            self.obs.source_id,
            self.obs.record_id,
            d.get(..16).unwrap_or(d)
        )
    }

    /// The evidence identifier the public ledger shows: the registry source
    /// id and the payload digest prefix. Provider record ids (often URLs)
    /// are left out of public files.
    pub fn public_evidence_id(&self) -> String {
        let d = &self.obs.digest;
        format!("{}:{}", self.obs.source_id, d.get(..16).unwrap_or(d))
    }
}

/// A published item a later observation could contradict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerItem {
    /// `kev:<CVE>` or `incident:<source>:<incident id>`.
    pub key: String,
    pub kind: String,
    pub source_id: String,
    /// Trusted-name-plus-title text used when a correction refers back to it.
    pub label: String,
    /// The published facts a revision is compared against.
    pub facts: String,
    pub active: bool,
    /// The last publication that carried the item; `None` until committed.
    pub last_revision: Option<u64>,
    pub last_publication_id: Option<String>,
}

/// A source's latest provider contact as the receipt records tell it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceChecks {
    /// Last fetch, 304 or unchanged body: monitoring freshness only.
    pub last_checked: Option<i64>,
    /// Last body the parser accepted.
    pub last_fetched: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredCorrection {
    pub item: CorrectionItem,
    pub credits: Vec<Credit>,
}

/// Everything from earlier publications that derivation depends on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prior {
    pub ledger: Vec<LedgerItem>,
    pub corrections: Vec<StoredCorrection>,
    /// The newest claim id per (subject, predicate), for supersession.
    pub claims: BTreeMap<(String, String), String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub observations: usize,
    pub publications: usize,
    /// Highest pruned publication revision, so files can follow.
    pub max_pruned_revision: Option<u64>,
}

pub struct Store {
    conn: Connection,
}

/// The CVE a record is about: a GHSA record is about its first CVE alias.
fn subject_of(payload: &Payload) -> Option<String> {
    match payload {
        Payload::Kev(k) => Some(k.cve.to_uppercase()),
        Payload::Epss(e) => Some(e.cve.to_uppercase()),
        Payload::Vulnerability(v) => crate::resolver::vulnerability_cves(v).into_iter().next(),
        _ => None,
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // FULL: a spool file is deleted only after its commit is durable.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut store = Store { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)",
        )?;
        let current: i64 = self
            .conn
            .query_row("SELECT max(version) FROM schema_version", [], |r| {
                r.get::<_, Option<i64>>(0)
            })?
            .unwrap_or(0);
        let Ok(applied) = usize::try_from(current) else {
            return Err(Error::Invalid(format!(
                "database schema version {current} is out of range"
            )));
        };
        if applied > MIGRATIONS.len() {
            return Err(Error::Invalid(format!(
                "database schema version {current} is newer than this binary ({})",
                MIGRATIONS.len()
            )));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute("DELETE FROM schema_version", [])?;
            tx.execute(
                "INSERT INTO schema_version (version) VALUES (?1)",
                [i64::try_from(i + 1).expect("migration number fits in SQLite INTEGER")],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT version FROM schema_version", [], |r| r.get(0))?)
    }

    pub fn transaction(&mut self) -> Result<Transaction<'_>> {
        Ok(self.conn.transaction()?)
    }

    pub fn file_applied(tx: &Transaction<'_>, name: &str, sha256: &str) -> Result<bool> {
        Ok(tx
            .query_row(
                "SELECT 1 FROM applied_files WHERE name = ?1 AND sha256 = ?2",
                params![name, sha256],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn record_file(
        tx: &Transaction<'_>,
        name: &str,
        sha256: &str,
        applied_unix: i64,
        observations: usize,
    ) -> Result<()> {
        // rusqlite has no usize binding; a file's observation count is
        // bounded by the parser's limits, far below i64::MAX.
        let observations = i64::try_from(observations).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT INTO applied_files (name, sha256, applied_unix, observations)
             VALUES (?1, ?2, ?3, ?4)",
            params![name, sha256, applied_unix, observations],
        )?;
        Ok(())
    }

    /// Insert a revision, or widen the sighting interval of one already held.
    /// Idempotent: applying the same observation again changes nothing.
    pub fn upsert_observation(
        tx: &Transaction<'_>,
        obs: &Observation,
        received_unix: i64,
    ) -> Result<()> {
        let body = serde_json::to_string(obs)?;
        let kind = obs.payload.kind();
        tx.prepare_cached(
            "INSERT INTO observations
                (source_id, record_id, digest, kind, subject,
                 first_received_unix, last_received_unix, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)
             ON CONFLICT (source_id, record_id, digest) DO UPDATE SET
                body = CASE WHEN excluded.last_received_unix > last_received_unix
                            THEN excluded.body ELSE body END,
                first_received_unix = min(first_received_unix, excluded.first_received_unix),
                last_received_unix = max(last_received_unix, excluded.last_received_unix)",
        )?
        .execute(params![
            obs.source_id,
            obs.record_id,
            obs.digest,
            kind,
            subject_of(&obs.payload),
            received_unix,
            body
        ])?;
        // EPSS publishes a fresh score for every CVE daily, one record per
        // CVE and day. Keep the scores of the last seven days for CVEs a card
        // can show (the 7-day change, 02 "Metrics and conditions"), only the
        // newest for the rest, and anything a retained publication cites;
        // otherwise the table grows by ~400k rows a day.
        if let Payload::Epss(e) = &obs.payload {
            tx.prepare_cached(
                "DELETE FROM observations
                 WHERE source_id = ?1 AND kind = 'epss' AND subject = ?6
                   AND NOT (record_id = ?2 AND digest = ?3)
                   AND last_received_unix <= ?4
                   AND id NOT IN (SELECT observation_id FROM publication_evidence)
                   AND (json_extract(body, '$.payload.score_date') < date(?5, '-7 days')
                        OR NOT EXISTS (SELECT 1 FROM observations
                                       WHERE kind IN ('kev', 'vulnerability')
                                         AND subject = ?6))",
            )?
            .execute(params![
                obs.source_id,
                obs.record_id,
                obs.digest,
                received_unix,
                e.score_date,
                e.cve.to_uppercase()
            ])?;
        }
        Ok(())
    }

    pub fn observation_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM observations", [], |r| r.get(0))?)
    }

    /// Everything known at `as_of`. EPSS rows are loaded only for CVEs that
    /// some KEV or CVE-record observation mentions, since nothing else can
    /// use them. `superseded` is left false; `Snapshot::new` computes it.
    pub fn load_observations(&self, as_of: i64) -> Result<Vec<StoredObservation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, first_received_unix, last_received_unix, body FROM observations
             WHERE first_received_unix <= ?1
               AND (kind != 'epss' OR subject IN (
                    SELECT subject FROM observations
                    WHERE kind IN ('kev', 'vulnerability') AND subject IS NOT NULL))
             ORDER BY id",
        )?;
        let rows = stmt.query_map([as_of], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, first_received, last_received, body) = row?;
            // Rows stored before the v0.21 contract are read through the
            // version 1 mapping; their body is left as stored.
            let (obs, _) = crate::legacy::parse(&body)
                .map_err(|e| Error::Invalid(format!("stored observation {id}: {e}")))?;
            out.push(StoredObservation {
                id,
                first_received,
                last_received,
                superseded: false,
                obs,
            });
        }
        Ok(out)
    }

    pub fn load_prior(&self) -> Result<Prior> {
        let mut prior = Prior::default();
        let mut stmt = self.conn.prepare(
            "SELECT i.key, i.kind, i.source_id, i.label, i.facts, i.active, i.last_revision,
                    p.publication_id
             FROM published_items i LEFT JOIN publications p ON p.revision = i.last_revision
             ORDER BY i.key",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(LedgerItem {
                key: r.get(0)?,
                kind: r.get(1)?,
                source_id: r.get(2)?,
                label: r.get(3)?,
                facts: r.get(4)?,
                active: r.get::<_, i64>(5)? != 0,
                last_revision: Some(r.get::<_, i64>(6)?.cast_unsigned()),
                last_publication_id: r.get(7)?,
            })
        })?;
        for row in rows {
            prior.ledger.push(row?);
        }
        let mut stmt = self
            .conn
            .prepare("SELECT item, credits FROM corrections ORDER BY issued_unix, correction_id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (item, credits) = row?;
            prior.corrections.push(StoredCorrection {
                item: serde_json::from_str(&item)?,
                credits: serde_json::from_str(&credits)?,
            });
        }
        prior.claims = self.latest_claims()?;
        Ok(prior)
    }

    pub fn latest_publication(&self) -> Result<Option<Publication>> {
        let body: Option<String> = self
            .conn
            .query_row(
                "SELECT body FROM publications ORDER BY revision DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match body {
            Some(b) => Some(serde_json::from_str(&b)?),
            None => None,
        })
    }

    pub fn latest_revision(&self) -> Result<u64> {
        let rev: Option<i64> =
            self.conn
                .query_row("SELECT max(revision) FROM publications", [], |r| r.get(0))?;
        Ok(rev.unwrap_or(0).cast_unsigned())
    }

    /// Record a publication, the evidence it rests on, the ledger changes and
    /// any newly issued corrections, atomically.
    pub fn commit_publication(
        &mut self,
        publication: &Publication,
        evidence: &BTreeSet<i64>,
        rejected: &BTreeSet<(String, String)>,
        ledger: &[LedgerItem],
        new_corrections: &[StoredCorrection],
        claims: &[ClaimRecord],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        let revision = publication.revision.cast_signed();
        tx.execute(
            "INSERT INTO publications (revision, publication_id, created_unix, valid_until_unix, body)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                revision,
                publication.publication_id,
                publication.created_unix,
                publication.valid_until_unix,
                serde_json::to_string(publication)?
            ],
        )?;
        for id in evidence {
            tx.execute(
                "INSERT OR IGNORE INTO publication_evidence (revision, observation_id) VALUES (?1, ?2)",
                params![revision, id],
            )?;
        }
        for (evidence_id, reason) in rejected {
            tx.execute(
                "INSERT OR IGNORE INTO publication_rejections (revision, evidence_id, reason)
                 VALUES (?1, ?2, ?3)",
                params![revision, evidence_id, reason],
            )?;
        }
        for item in ledger {
            tx.execute(
                "INSERT INTO published_items
                    (key, kind, source_id, label, facts, active, last_revision, last_published_unix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (key) DO UPDATE SET
                    kind = excluded.kind, source_id = excluded.source_id, label = excluded.label,
                    facts = excluded.facts, active = excluded.active,
                    last_revision = excluded.last_revision,
                    last_published_unix = excluded.last_published_unix",
                params![
                    item.key,
                    item.kind,
                    item.source_id,
                    item.label,
                    item.facts,
                    i64::from(item.active),
                    revision,
                    publication.created_unix
                ],
            )?;
        }
        for c in new_corrections {
            tx.execute(
                "INSERT OR IGNORE INTO corrections (correction_id, issued_unix, item, credits)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    c.item.correction_id,
                    c.item.issued_unix,
                    serde_json::to_string(&c.item)?,
                    serde_json::to_string(&c.credits)?
                ],
            )?;
        }
        Self::insert_claims(&tx, publication, claims)?;
        tx.commit()?;
        Ok(())
    }

    /// Drop publications past the ledger retention and observations past the
    /// observation retention, except evidence a retained publication cites.
    pub fn prune(
        &mut self,
        as_of: i64,
        observation_days: i64,
        publication_days: i64,
    ) -> Result<PruneReport> {
        let tx = self.conn.transaction()?;
        let pub_cutoff = as_of - publication_days * DAY;
        let obs_cutoff = as_of - observation_days * DAY;
        let max_pruned: Option<i64> = tx.query_row(
            "SELECT max(revision) FROM publications WHERE created_unix < ?1",
            [pub_cutoff],
            |r| r.get(0),
        )?;
        // Evidence rows go with their publication (ON DELETE CASCADE).
        let publications = tx.execute(
            "DELETE FROM publications WHERE created_unix < ?1",
            [pub_cutoff],
        )?;
        let observations = tx.execute(
            "DELETE FROM observations
             WHERE last_received_unix < ?1
               AND id NOT IN (SELECT observation_id FROM publication_evidence)",
            [obs_cutoff],
        )?;
        tx.execute(
            "DELETE FROM published_items WHERE last_published_unix < ?1",
            [pub_cutoff],
        )?;
        // Corrections are never pruned: the archive is append-only
        // (02 "Companion public ledger").
        tx.execute(
            "DELETE FROM applied_files WHERE applied_unix < ?1",
            [obs_cutoff],
        )?;
        tx.execute("DELETE FROM receipts WHERE applied_unix < ?1", [obs_cutoff])?;
        tx.execute(
            "DELETE FROM publication_rejections
             WHERE revision NOT IN (SELECT revision FROM publications)",
            [],
        )?;
        // A claim lives as long as a retained publication carries it.
        tx.execute(
            "DELETE FROM claims
             WHERE first_unix < ?1
               AND claim_id NOT IN (SELECT claim_id FROM publication_claims)",
            [pub_cutoff],
        )?;
        tx.commit()?;
        Ok(PruneReport {
            observations,
            publications,
            max_pruned_revision: max_pruned.map(i64::cast_unsigned),
        })
    }
}
