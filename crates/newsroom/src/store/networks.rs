//! The countries IODA relates each network to (`ioda_entities` lookups,
//! docs/08 "Network outages placed by country"): the newest answer per
//! AS number. Not an observation: the closed observation schema has no
//! kind for a relation, and an answer belongs to no outage revision.

use std::collections::BTreeMap;

use rusqlite::{Transaction, params};
use station_contracts::lookups::NetworkCountries;
use station_contracts::publication::NetworkCountry;

use super::Store;
use crate::error::{Error, Result};
use crate::timeutil::parse_rfc3339;

pub(super) const MIGRATION: &str = "CREATE TABLE network_countries (
        asn TEXT PRIMARY KEY,
        source_id TEXT NOT NULL,
        countries TEXT NOT NULL,
        received_unix INTEGER NOT NULL
     );";

/// IODA's newest answer for one network: its related countries (none is
/// an answer too) and when it was received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkAnswer {
    pub countries: Vec<NetworkCountry>,
    pub received_unix: i64,
}

impl Store {
    /// Store an answer unless a newer one for the network is held.
    pub fn upsert_network_countries(tx: &Transaction<'_>, line: &NetworkCountries) -> Result<()> {
        if !line.valid() {
            return Err(Error::Invalid(
                "network countries line is not a well-formed answer".into(),
            ));
        }
        let received = parse_rfc3339(&line.received_at)
            .ok_or_else(|| Error::Invalid("received_at is not RFC 3339".into()))?;
        tx.prepare_cached(
            "INSERT INTO network_countries (asn, source_id, countries, received_unix)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (asn) DO UPDATE SET source_id = excluded.source_id,
                 countries = excluded.countries, received_unix = excluded.received_unix
             WHERE excluded.received_unix >= network_countries.received_unix",
        )?
        .execute(params![
            line.asn,
            line.source_id,
            serde_json::to_string(&line.countries)?,
            received
        ])?;
        Ok(())
    }

    /// Every held answer received at or before `as_of`, by AS number.
    pub fn load_network_countries(&self, as_of: i64) -> Result<BTreeMap<String, NetworkAnswer>> {
        let mut stmt = self.conn.prepare(
            "SELECT asn, countries, received_unix FROM network_countries
             WHERE received_unix <= ?1",
        )?;
        let rows = stmt.query_map([as_of], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (asn, countries, received_unix) = row?;
            let countries = serde_json::from_str(&countries)
                .map_err(|e| Error::Invalid(format!("stored countries of AS{asn}: {e}")))?;
            out.insert(
                asn,
                NetworkAnswer {
                    countries,
                    received_unix,
                },
            );
        }
        Ok(out)
    }
}
