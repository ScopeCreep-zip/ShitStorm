//! Observation sidecars (`station_contracts::extension`): stored per
//! revision and kind, joined to their observation on load.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Transaction, params};
use station_contracts::extension::{Extension, Facts};

use super::Store;
use crate::error::{Error, Result};

impl Store {
    /// Store a sidecar. The observation it names, by source, record and
    /// digest, must already be held: a sidecar never stands alone. A later
    /// delivery of the same kind for the same revision replaces it.
    pub fn upsert_extension(tx: &Transaction<'_>, ext: &Extension) -> Result<()> {
        let kind = match &ext.facts {
            Facts::Ssvc(_) => "ssvc",
            Facts::KevTriage { .. } => "kev_triage",
            Facts::Weaknesses { .. } => "weaknesses",
            Facts::Components { .. } => "components",
            Facts::DatabaseAliases { .. } => "database_aliases",
        };
        let held: Option<String> = tx
            .prepare_cached(
                "SELECT kind FROM observations
                 WHERE source_id = ?1 AND record_id = ?2 AND digest = ?3",
            )?
            .query_row(params![ext.source_id, ext.record_id, ext.digest], |r| {
                r.get(0)
            })
            .optional()?;
        let expected: &[&str] = match &ext.facts {
            Facts::Ssvc(_) | Facts::DatabaseAliases { .. } => &["vulnerability"],
            Facts::KevTriage { .. } => &["kev"],
            Facts::Weaknesses { .. } => &["kev", "vulnerability"],
            Facts::Components { .. } => &["outage"],
        };
        match held.as_deref() {
            None => return Err(Error::Invalid("sidecar for an observation not held".into())),
            Some(k) if !expected.contains(&k) => {
                return Err(Error::Invalid(format!(
                    "{kind} sidecar on a {k} observation"
                )));
            }
            Some(_) => {}
        }
        tx.prepare_cached(
            "INSERT INTO extensions (source_id, record_id, digest, kind, body)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (source_id, record_id, digest, kind) DO UPDATE SET body = excluded.body",
        )?
        .execute(params![
            ext.source_id,
            ext.record_id,
            ext.digest,
            kind,
            serde_json::to_string(&ext.facts)?
        ])?;
        Ok(())
    }

    /// Sidecar facts by observation row id.
    pub(super) fn load_facts(&self) -> Result<HashMap<i64, Vec<Facts>>> {
        let mut stmt = self.conn.prepare(
            "SELECT o.id, e.body FROM extensions e JOIN observations o
               ON o.source_id = e.source_id AND o.record_id = e.record_id
              AND o.digest = e.digest
             ORDER BY o.id, e.kind",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut out: HashMap<i64, Vec<Facts>> = HashMap::new();
        for row in rows {
            let (id, body) = row?;
            let fact = serde_json::from_str(&body)
                .map_err(|e| Error::Invalid(format!("stored sidecar for {id}: {e}")))?;
            out.entry(id).or_default().push(fact);
        }
        Ok(out)
    }
}
