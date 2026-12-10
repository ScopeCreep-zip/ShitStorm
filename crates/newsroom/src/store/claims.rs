//! The claim store: claims written in the same transaction as the
//! publication that carries them, and read back for supersession and for
//! re-exporting a revision.

use std::collections::BTreeMap;

use rusqlite::{Transaction, params};
use station_contracts::publication::Publication;

use super::Store;
use crate::claims::{ClaimKind, ClaimRecord};
use crate::error::{Error, Result};
use crate::export::{AdvisoryEntry, ReportSummary};

/// The claim store (02 "Identity and evidence"), the claims each
/// publication carried, and the receipt's original locator.
pub(super) const MIGRATION: &str = "CREATE TABLE claims (
        claim_id TEXT PRIMARY KEY,
        item_key TEXT NOT NULL,
        subject TEXT NOT NULL,
        predicate TEXT NOT NULL,
        value TEXT NOT NULL,
        text TEXT NOT NULL,
        kind TEXT NOT NULL,
        verification TEXT NOT NULL,
        evidence_ids TEXT NOT NULL,
        credit_ids TEXT NOT NULL,
        derived_by TEXT,
        effective_from INTEGER,
        effective_until INTEGER,
        rule TEXT NOT NULL,
        supersedes TEXT,
        contested INTEGER NOT NULL,
        origins INTEGER NOT NULL,
        first_revision INTEGER NOT NULL,
        first_unix INTEGER NOT NULL
     );
     CREATE INDEX claims_subject ON claims (subject, predicate, first_unix);
     CREATE TABLE publication_claims (
        revision INTEGER NOT NULL REFERENCES publications (revision) ON DELETE CASCADE,
        claim_id TEXT NOT NULL REFERENCES claims (claim_id),
        position INTEGER NOT NULL,
        PRIMARY KEY (revision, claim_id)
     );
     CREATE INDEX publication_claims_claim ON publication_claims (claim_id);
     ALTER TABLE receipts ADD COLUMN locator TEXT;";

fn kind_from(s: &str) -> Result<ClaimKind> {
    match s {
        "external" => Ok(ClaimKind::External),
        "derived" => Ok(ClaimKind::Derived),
        "local" => Ok(ClaimKind::Local),
        other => Err(Error::Invalid(format!("unknown claim kind {other:?}"))),
    }
}

fn verification_from(s: &str) -> Result<&'static str> {
    ["confirmed", "attributed", "disputed", "derived", "local"]
        .into_iter()
        .find(|v| *v == s)
        .ok_or_else(|| Error::Invalid(format!("unknown verification status {s:?}")))
}

impl Store {
    pub(super) fn insert_claims(
        tx: &Transaction<'_>,
        publication: &Publication,
        claims: &[ClaimRecord],
    ) -> Result<()> {
        let revision = publication.revision.cast_signed();
        for (position, c) in claims.iter().enumerate() {
            // A claim is immutable: the same id is the same statement on the
            // same evidence, first recorded with the revision that carried it.
            tx.prepare_cached(
                "INSERT OR IGNORE INTO claims
                    (claim_id, item_key, subject, predicate, value, text, kind, verification,
                     evidence_ids, credit_ids, derived_by, effective_from, effective_until,
                     rule, supersedes, contested, origins, first_revision, first_unix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                         ?16, ?17, ?18, ?19)",
            )?
            .execute(params![
                c.claim_id,
                c.item_key,
                c.subject,
                c.predicate,
                c.value.to_string(),
                c.text,
                c.kind.as_str(),
                c.verification,
                serde_json::to_string(&c.evidence_ids)?,
                serde_json::to_string(&c.credits)?,
                c.derived_by,
                c.effective_from,
                c.effective_until,
                c.rule,
                c.supersedes,
                i64::from(c.contested),
                i64::try_from(c.origins).unwrap_or(i64::MAX),
                revision,
                publication.created_unix,
            ])?;
            tx.prepare_cached(
                "INSERT OR IGNORE INTO publication_claims (revision, claim_id, position)
                 VALUES (?1, ?2, ?3)",
            )?
            .execute(params![
                revision,
                c.claim_id,
                i64::try_from(position).unwrap_or(i64::MAX)
            ])?;
        }
        Ok(())
    }

    pub(super) fn latest_claims(&self) -> Result<BTreeMap<(String, String), String>> {
        let mut stmt = self.conn.prepare(
            "SELECT subject, predicate, claim_id FROM claims ORDER BY first_unix, claim_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (subject, predicate, id) = row?;
            out.insert((subject, predicate), id);
        }
        Ok(out)
    }

    /// The claims a publication carried, in publication order.
    pub fn publication_claims(&self, revision: u64) -> Result<Vec<ClaimRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.claim_id, c.item_key, c.subject, c.predicate, c.value, c.text, c.kind,
                    c.verification, c.evidence_ids, c.credit_ids, c.derived_by,
                    c.effective_from, c.effective_until, c.rule, c.supersedes, c.contested,
                    c.origins
             FROM publication_claims p JOIN claims c ON c.claim_id = p.claim_id
             WHERE p.revision = ?1 ORDER BY p.position",
        )?;
        let rows = stmt.query_map([revision.cast_signed()], |r| {
            Ok((
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ),
                (
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<String>>(10)?,
                ),
                (
                    r.get::<_, Option<i64>>(11)?,
                    r.get::<_, Option<i64>>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, Option<String>>(14)?,
                    r.get::<_, i64>(15)?,
                    r.get::<_, i64>(16)?,
                ),
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                (claim_id, item_key, subject, predicate, value, text),
                (kind, verification, evidence_ids, credit_ids, derived_by),
                (effective_from, effective_until, rule, supersedes, contested, origins),
            ) = row?;
            out.push(ClaimRecord {
                claim_id,
                item_key,
                subject,
                predicate,
                value: serde_json::from_str(&value)?,
                text,
                kind: kind_from(&kind)?,
                verification: verification_from(&verification)?,
                evidence_ids: serde_json::from_str(&evidence_ids)?,
                credits: serde_json::from_str(&credit_ids)?,
                derived_by,
                effective_from,
                effective_until,
                rule,
                supersedes,
                contested: contested != 0,
                origins: usize::try_from(origins).unwrap_or(0),
            });
        }
        Ok(out)
    }

    /// Retained publications, oldest first.
    pub fn publication_history(&self) -> Result<Vec<ReportSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT revision, publication_id, created_unix FROM publications ORDER BY revision",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ReportSummary {
                revision: r.get::<_, i64>(0)?.cast_unsigned(),
                publication_id: r.get(1)?,
                created_unix: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Advisory, patch, vulnerability and bulletin claims carried by a
    /// retained publication, newest first, each with the revision that
    /// first carried it.
    pub fn advisory_index(&self) -> Result<Vec<AdvisoryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT claim_id, predicate, text, first_revision, first_unix FROM claims
             WHERE predicate IN ('advisory', 'patch', 'vulnerability_card', 'bulletin')
               AND claim_id IN (SELECT claim_id FROM publication_claims)
             ORDER BY first_unix DESC, claim_id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AdvisoryEntry {
                claim_id: r.get(0)?,
                predicate: r.get(1)?,
                text: r.get(2)?,
                first_revision: r.get::<_, i64>(3)?.cast_unsigned(),
                first_unix: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn claim_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM claims", [], |r| r.get(0))?)
    }
}
