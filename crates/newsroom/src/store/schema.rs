//! The newsroom database schema: migrations in order, and the connection
//! settings the design's sql/001 states.

use std::time::Duration;

/// Applied in order; the index + 1 is the schema version it produces.
pub(super) const MIGRATIONS: &[&str] = &[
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
    super::claims::MIGRATION,
    // Local tombstones for withdrawals the observation contract cannot
    // state (`legacy`), and the design's immutable-publication rule
    // (sql/001: a committed publication is never rewritten).
    "CREATE TABLE withdrawals (
        source_id TEXT NOT NULL,
        record_id TEXT NOT NULL,
        digest TEXT NOT NULL,
        PRIMARY KEY (source_id, record_id, digest)
     );
     CREATE TRIGGER immutable_publication_update BEFORE UPDATE ON publications
     BEGIN SELECT RAISE(ABORT, 'publications are immutable'); END;",
    // Observation sidecars (`station_contracts::extension`): source facts
    // the closed observation schema has no field for, per revision.
    "CREATE TABLE extensions (
        source_id TEXT NOT NULL,
        record_id TEXT NOT NULL,
        digest TEXT NOT NULL,
        kind TEXT NOT NULL,
        body TEXT NOT NULL,
        PRIMARY KEY (source_id, record_id, digest, kind)
     );",
    // Daily aggregates (02 "daily aggregates 365 days"): one row per
    // completed UTC day, metric and subject, for the history pages.
    "CREATE TABLE daily_aggregates (
        day TEXT NOT NULL,
        metric TEXT NOT NULL,
        subject TEXT NOT NULL,
        value REAL NOT NULL,
        unit TEXT NOT NULL,
        complete INTEGER NOT NULL,
        origin TEXT NOT NULL CHECK (origin IN ('station', 'backfill')),
        source_id TEXT,
        computed_unix INTEGER NOT NULL,
        calc_version INTEGER NOT NULL,
        PRIMARY KEY (day, metric, subject)
     );",
    // IODA's related countries per network (docs/08 "Network outages
    // placed by country").
    super::networks::MIGRATION,
];

/// SQLite busy timeout (design sql/001: `busy_timeout = 5000`).
pub(super) const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);
