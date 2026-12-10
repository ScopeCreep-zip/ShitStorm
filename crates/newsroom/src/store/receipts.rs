//! Receipt records, source checks, resolver rejections and the correction
//! archive.

use std::collections::BTreeMap;

use rusqlite::{Transaction, params};
use station_contracts::observation::{CheckOutcome, ReceiptRecord};
use station_contracts::publication::CorrectionItem;

use super::{SourceChecks, Store};
use crate::error::Result;

impl Store {
    /// Store a receipt record. Idempotent on `receipt_id`.
    pub fn insert_receipt(
        tx: &Transaction<'_>,
        record: &ReceiptRecord,
        retrieved_unix: i64,
        applied_unix: i64,
    ) -> Result<()> {
        let outcome = match record.outcome {
            CheckOutcome::Fetched => "fetched",
            CheckOutcome::NotModified => "not_modified",
            CheckOutcome::Unchanged => "unchanged",
        };
        let observations = i64::try_from(record.observations.unwrap_or(0)).unwrap_or(i64::MAX);
        tx.execute(
            "INSERT OR IGNORE INTO receipts
                (receipt_id, source_id, retrieved_unix, outcome, http_status, sha256,
                 observations, parser_version, applied_unix, locator)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.receipt_id,
                record.source_id,
                retrieved_unix,
                outcome,
                record.http_status,
                record.sha256,
                observations,
                record.parser_version,
                applied_unix,
                record
                    .locator
                    .as_deref()
                    .and_then(station_contracts::locator::public_locator)
            ],
        )?;
        Ok(())
    }

    /// Per source, the latest check and the latest accepted fetch at `as_of`.
    pub fn load_source_checks(&self, as_of: i64) -> Result<BTreeMap<String, SourceChecks>> {
        let mut stmt = self.conn.prepare(
            "SELECT source_id, max(retrieved_unix),
                    max(CASE WHEN outcome = 'fetched' THEN retrieved_unix END)
             FROM receipts WHERE retrieved_unix <= ?1 GROUP BY source_id",
        )?;
        let rows = stmt.query_map([as_of], |r| {
            Ok((
                r.get::<_, String>(0)?,
                SourceChecks {
                    last_checked: r.get(1)?,
                    last_fetched: r.get(2)?,
                },
            ))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (id, checks) = row?;
            out.insert(id, checks);
        }
        Ok(out)
    }

    /// The original locator recorded with a receipt, if any.
    pub fn receipt_locator(&self, receipt_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row(
            "SELECT locator FROM receipts WHERE receipt_id = ?1",
            [receipt_id],
            |r| r.get(0),
        )?)
    }

    pub fn receipt_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM receipts", [], |r| r.get(0))?)
    }

    /// Rejected evidence recorded with a publication: (evidence id, reason).
    pub fn rejections(&self, revision: u64) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT evidence_id, reason FROM publication_rejections
             WHERE revision = ?1 ORDER BY evidence_id, reason",
        )?;
        let rows = stmt.query_map([revision.cast_signed()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Every correction ever issued, oldest first: the append-only archive.
    pub fn correction_archive(&self) -> Result<Vec<CorrectionItem>> {
        let mut stmt = self
            .conn
            .prepare("SELECT item FROM corrections ORDER BY issued_unix, correction_id")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }
}
