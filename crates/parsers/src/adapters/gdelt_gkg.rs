//! GDELT Global Knowledge Graph 2.1 update batch (`gdelt_gkg`): one
//! `YYYYMMDDHHMMSS.gkg.csv.zip` from the 15-minute bulk feed, reduced to
//! one media-attention interval (docs/08 "GDELT bulk files").
//!
//! The archive holds one tab-separated file, one row per document, 27
//! fields a row (GKG 2.1 codebook). Every row's `V2.1DATE` is the batch
//! stamp the file is named after; the interval is the 15 minutes ending at
//! that stamp, since GDELT publishes the batch before its stamp. Only open
//! web documents (`V2SOURCECOLLECTIONIDENTIFIER` 1) are counted. `total` is
//! the number of distinct `V2DOCUMENTIDENTIFIER`s, `matched` those whose
//! `V1THEMES` lists `CYBER_ATTACK`.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use station_contracts::observation::{Media, Payload};
use time::Duration;

use super::cve_release::{archive_err, open, ratio};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

/// The coverage index the counts are drawn from.
const INDEX: &str = "gdelt-gkg-2.1";
/// The GDELT theme a document must carry to be matched.
const THEME: &[u8] = b"CYBER_ATTACK";
const FIELDS: usize = 27;
const RECORD_ID: usize = 0;
const DATE: usize = 1;
const COLLECTION: usize = 2;
const DOCUMENT: usize = 4;
const V1_THEMES: usize = 7;
/// Open web: the document identifier is the article URL.
const COLLECTION_WEB: &[u8] = b"1";
const ENTRY_SUFFIX: &str = ".gkg.csv";
const BATCH: Duration = Duration::minutes(15);

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let (stamp, table) = entry(body, limits)?;
    let end = timefmt::parse_compact(&format!("{}T{}Z", &stamp[..8], &stamp[8..]))
        .filter(|t| t.minute() % 15 == 0 && t.second() == 0)
        .ok_or_else(|| ParseError::new("invalid_field", "batch stamp is not a quarter hour"))?;
    let retrieved = timefmt::parse(&receipt.retrieved_at)
        .ok_or_else(|| ParseError::new("bad_receipt", "retrieved_at"))?;
    if end - retrieved > BATCH {
        return Err(ParseError::new(
            "invalid_field",
            "batch stamped more than one interval after retrieval",
        ));
    }
    let (matched, total) = count(&table, stamp.as_bytes(), limits)?;
    if total == 0 {
        return Ok(());
    }
    let start = timefmt::format_utc(end - BATCH);
    let payload = Media {
        query_id: receipt.source_id.clone(),
        start: start.clone(),
        end: timefmt::format_utc(end),
        matched,
        total,
        index: INDEX.to_string(),
    };
    let mut d = Draft::new(
        format!("{}:{start}", receipt.source_id),
        "",
        Payload::Media(payload),
    );
    d.observed_at = Some(start);
    sink(d.finish(receipt)?.into())
}

/// The archive's single `<stamp>.gkg.csv` entry, read within the limits.
fn entry(body: &[u8], limits: &Limits) -> Result<(String, Vec<u8>), ParseError> {
    let mut zip = open(Cursor::new(body), 1)?;
    if zip.len() != 1 {
        return Err(archive_err("expected exactly one entry"));
    }
    let stamp = {
        let raw = zip
            .by_index_raw(0)
            .map_err(|e| archive_err(format!("entry: {e}")))?;
        if raw.encrypted() || raw.is_symlink() || raw.is_dir() {
            return Err(archive_err("entry is not a plain file"));
        }
        if raw.size() > limits.gkg_entry_max_bytes {
            return Err(ParseError::new(
                "too_large",
                "entry larger than the GKG cap",
            ));
        }
        if ratio(raw.size(), raw.compressed_size()) > limits.archive_max_ratio {
            return Err(ParseError::new(
                "too_large",
                "entry compression ratio exceeds the cap",
            ));
        }
        std::str::from_utf8(raw.name_raw())
            .ok()
            .and_then(|n| n.strip_suffix(ENTRY_SUFFIX))
            .filter(|s| s.len() == 14 && s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| archive_err("entry is not named <YYYYMMDDHHMMSS>.gkg.csv"))?
            .to_string()
    };
    let cap = limits.gkg_entry_max_bytes;
    let mut table = Vec::new();
    let n = zip
        .by_index(0)
        .map_err(|e| archive_err(format!("entry: {e}")))?
        .take(cap + 1)
        .read_to_end(&mut table)
        .map_err(|e| archive_err(format!("entry: {e}")))? as u64;
    if n > cap {
        return Err(ParseError::new("too_large", "entry expands beyond its cap"));
    }
    Ok((stamp, table))
}

/// Matched and total distinct web documents of the batch `stamp`.
fn count(table: &[u8], stamp: &[u8], limits: &Limits) -> Result<(u64, u64), ParseError> {
    let mut documents: HashMap<&[u8], bool> = HashMap::new();
    if table.is_empty() {
        return Ok((0, 0));
    }
    let rows = table
        .strip_suffix(b"\n")
        .unwrap_or(table)
        .split(|&b| b == b'\n');
    for (i, row) in rows.enumerate() {
        if i >= limits.gkg_max_records {
            return Err(ParseError::new(
                "too_many_records",
                format!("more than {} rows", limits.gkg_max_records),
            ));
        }
        let row = row.strip_suffix(b"\r").unwrap_or(row);
        let fields: Vec<&[u8]> = row.split(|&b| b == b'\t').collect();
        if fields.len() != FIELDS {
            return Err(ParseError::malformed(format!(
                "row {i} has {} fields, not {FIELDS}",
                fields.len()
            )));
        }
        let batch = fields[RECORD_ID]
            .split(|&b| b == b'-')
            .next()
            .unwrap_or_default();
        if fields[DATE] != stamp || batch != stamp {
            return Err(ParseError::new(
                "invalid_field",
                format!("row {i} is not from the batch the file is named after"),
            ));
        }
        if fields[COLLECTION] != COLLECTION_WEB {
            continue;
        }
        if fields[DOCUMENT].is_empty() {
            return Err(ParseError::malformed(format!(
                "row {i} has no document identifier"
            )));
        }
        let hit = fields[V1_THEMES].split(|&b| b == b';').any(|t| t == THEME);
        *documents.entry(fields[DOCUMENT]).or_default() |= hit;
    }
    let matched = documents.values().filter(|&&hit| hit).count();
    Ok((matched as u64, documents.len() as u64))
}
