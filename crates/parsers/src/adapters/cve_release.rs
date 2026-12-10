//! CVE List V5 release archives (`cve_release`): the hourly delta, a zip of
//! CVE Record Format 5.x JSON files, and the midnight baseline, a zip whose
//! single entry is that zip (`cve_baseline`).
//!
//! Archive hygiene, checked for every entry before anything is decompressed:
//! no absolute paths, no `.`/`..` components, no backslashes, no symbolic
//! links, no encrypted entries, no duplicate paths, bounded entry count,
//! bounded per-entry and total declared size. The same byte limits are then
//! enforced again on the decompressed stream, because declared sizes can lie.
//! Nothing is ever written to disk.
//!
//! Only `CVE-*.json` records are read; any other file type is refused, and so
//! is a nested archive anywhere but as the baseline's single entry.
//! Published records become `vulnerability` observations (adapter contract
//! `cve_release`): the CNA's English description, one affected entry per
//! stated version with its original range text and status, the CNA's CVSS
//! score attributed to the CNA (the CISA ADP's when the CNA gives none) and
//! the record's `https://` references as inert text. The ADP's SSVC
//! decision points have no field in the observation contract and are not
//! read. A rejected record is emitted as a revision with `state: rejected`
//! and no facts, so anything published about the CVE can be withdrawn;
//! reserved records are not emitted.

use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;
use station_contracts::extension::{Facts, Ssvc, collect_cwes};
use station_contracts::observation::{
    Affected, AffectedStatus, Observation, Payload, RecordState, Severity, Vulnerability,
};
use zip::ZipArchive;

use super::{EXCERPT_MAX, NAME_MAX, https_url};
use crate::sanitize::{clean, is_cve_id};
use crate::{Draft, Limits, Output, ParseError, Receipt, Sink, timefmt};

const AFFECTED_MAX: usize = 256;
const REFERENCES_MAX: usize = 32;
const VERSION_MAX: usize = 200;
const IGNORED_FILES: &[&str] = &["delta.json", "deltaLog.json"];

pub(crate) fn archive_err(detail: impl Into<String>) -> ParseError {
    ParseError::new("archive", detail)
}

/// Returns the base name of a file entry, `None` for a directory entry.
pub(crate) fn check_name(raw: &[u8]) -> Result<Option<&str>, ParseError> {
    let name = std::str::from_utf8(raw).map_err(|_| archive_err("entry name is not UTF-8"))?;
    if name.is_empty() || name.len() > 512 {
        return Err(archive_err("entry name empty or too long"));
    }
    if name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
    {
        return Err(archive_err(
            "entry name is absolute or contains forbidden characters",
        ));
    }
    let (path, is_dir) = match name.strip_suffix('/') {
        Some(p) => (p, true),
        None => (name, false),
    };
    let mut last = "";
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(archive_err(
                "entry name has an empty, '.' or '..' component",
            ));
        }
        last = part;
    }
    Ok((!is_dir).then_some(last))
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter()
        .try_fold(v, |v, k| v.get(k))
        .and_then(Value::as_str)
}

fn cvss_from(metrics: Option<&Value>, issuer: &str) -> Result<Option<Severity>, ParseError> {
    let Some(list) = metrics.and_then(Value::as_array) else {
        return Ok(None);
    };
    for key in ["cvssV4_0", "cvssV3_1", "cvssV3_0"] {
        for m in list.iter().take(64) {
            let Some(c) = m.get(key) else { continue };
            let (Some(score), Some(vector)) = (
                c.get("baseScore").and_then(Value::as_f64),
                c.get("vectorString").and_then(Value::as_str),
            ) else {
                continue;
            };
            let version = match key {
                "cvssV4_0" => "4.0",
                "cvssV3_1" => "3.1",
                _ => "3.0",
            };
            let vector_ok = vector.len() <= 256
                && vector.starts_with("CVSS:")
                && vector
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'/' | b'.'));
            if !(0.0..=10.0).contains(&score) || !vector_ok {
                continue;
            }
            return Ok(Some(Severity {
                system: format!("CVSS {version}"),
                score,
                vector: Some(vector.to_string()),
                assessor: clean(issuer, 80)?,
            }));
        }
    }
    Ok(None)
}

/// One affected entry per stated version, keeping the CNA's own range
/// text; a product with no versions is one entry of unknown status.
fn affected_from(cna: Option<&Value>) -> Result<Vec<Affected>, ParseError> {
    let mut out: Vec<Affected> = Vec::new();
    for a in cna
        .and_then(|c| c.get("affected"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(AFFECTED_MAX)
    {
        let Some(product) = a.get("product").and_then(Value::as_str) else {
            continue;
        };
        let product = clean(product, NAME_MAX)?;
        if product.is_empty() {
            continue;
        }
        let vendor = match a.get("vendor").and_then(Value::as_str) {
            Some(v) => Some(clean(v, NAME_MAX)?).filter(|v| !v.is_empty()),
            None => None,
        };
        let versions: Vec<&Value> = a
            .get("versions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(AFFECTED_MAX)
            .collect();
        let entry = |version_text: Option<String>, status: AffectedStatus| Affected {
            ecosystem: None,
            vendor: vendor.clone(),
            product: product.clone(),
            version_text,
            status,
            fixed_version: None,
        };
        let mut push = |e: Affected| {
            if !out.contains(&e) {
                out.push(e);
            }
        };
        if versions.is_empty() {
            push(entry(None, AffectedStatus::Unknown));
        }
        for v in versions {
            let mut text = v
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            for (key, op) in [("lessThan", "<"), ("lessThanOrEqual", "<=")] {
                if let Some(bound) = v.get(key).and_then(Value::as_str) {
                    text = format!("{text} {op}{bound}");
                }
            }
            let status = match v.get("status").and_then(Value::as_str) {
                Some("affected") => AffectedStatus::Affected,
                Some("unaffected") => AffectedStatus::Unaffected,
                _ => AffectedStatus::Unknown,
            };
            let text = Some(clean(text.trim(), VERSION_MAX)?).filter(|t| !t.is_empty());
            push(entry(text, status));
        }
        if out.len() >= AFFECTED_MAX {
            out.truncate(AFFECTED_MAX);
            break;
        }
    }
    Ok(out)
}

/// CISA's SSVC decision points from its ADP container's `metrics[].other`
/// entry of type `ssvc`. Missing or unrecognised decision points yield
/// nothing rather than a partial assessment.
fn ssvc_from(adp: &Value) -> Result<Option<Ssvc>, ParseError> {
    let Some(content) = adp
        .get("metrics")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(16)
        .filter_map(|m| m.get("other"))
        .find(|o| o.get("type").and_then(Value::as_str) == Some("ssvc"))
        .and_then(|o| o.get("content"))
    else {
        return Ok(None);
    };
    let option = |name: &str| {
        content
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(16)
            .find_map(|o| o.get(name).and_then(Value::as_str))
    };
    let (Some(exploitation), Some(automatable), Some(technical_impact), Some(version)) = (
        option("Exploitation").filter(|v| ["none", "poc", "active"].contains(v)),
        option("Automatable").filter(|v| ["yes", "no"].contains(v)),
        option("Technical Impact").filter(|v| ["partial", "total"].contains(v)),
        content.get("version").and_then(Value::as_str),
    ) else {
        return Ok(None);
    };
    Ok(Some(Ssvc {
        version: clean(version, 16)?,
        assessed_at: timefmt::normalize_opt(content.get("timestamp").and_then(Value::as_str)),
        assessor: clean(
            str_at(adp, &["providerMetadata", "shortName"]).unwrap_or("CISA-ADP"),
            64,
        )?,
        exploitation: exploitation.to_string(),
        automatable: automatable.to_string(),
        technical_impact: technical_impact.to_string(),
    }))
}

/// One CVE record and its sidecars: CISA's SSVC assessment and the CNA's
/// CWE ids, each if the record has them. `Ok(None)` for states that are
/// neither published nor rejected.
pub fn record(
    bytes: &[u8],
    expected_id: &str,
    receipt: &Receipt,
) -> Result<Option<(Observation, Vec<Output>)>, ParseError> {
    let v: Value = super::json(bytes)
        .map_err(|e| ParseError::malformed(format!("{expected_id}: {}", e.detail)))?;
    if v.get("dataType").and_then(Value::as_str) != Some("CVE_RECORD") {
        return Err(ParseError::malformed(format!(
            "{expected_id}: not a CVE_RECORD"
        )));
    }
    let id = str_at(&v, &["cveMetadata", "cveId"]).unwrap_or("");
    if id != expected_id {
        return Err(ParseError::malformed(format!(
            "{expected_id}: cveId does not match the file name"
        )));
    }
    let revision = clean(
        str_at(&v, &["cveMetadata", "dateUpdated"]).unwrap_or(""),
        64,
    )?;
    match str_at(&v, &["cveMetadata", "state"]) {
        Some("PUBLISHED") => {}
        Some("REJECTED") => {
            let payload = Vulnerability {
                id: id.to_string(),
                aliases: Vec::new(),
                state: RecordState::Rejected,
                description: None,
                affected: Vec::new(),
                severity: Vec::new(),
                references: Vec::new(),
            };
            let mut d = Draft::new(id, revision, Payload::Vulnerability(payload));
            d.published_at = timefmt::normalize_opt(str_at(&v, &["cveMetadata", "dateRejected"]));
            return Ok(Some((d.finish(receipt)?, Vec::new())));
        }
        _ => return Ok(None),
    }
    let cna = v.get("containers").and_then(|c| c.get("cna"));
    let description = match cna
        .and_then(|c| c.get("descriptions"))
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter().take(64).find(|d| {
                d.get("lang")
                    .and_then(Value::as_str)
                    .is_some_and(|l| l.starts_with("en"))
            })
        })
        .and_then(|d| d.get("value"))
        .and_then(Value::as_str)
    {
        Some(t) => Some(clean(t, EXCERPT_MAX)?).filter(|t| !t.is_empty()),
        None => None,
    };
    let affected = affected_from(cna)?;
    let references = cna
        .and_then(|c| c.get("references"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| r.get("url").and_then(Value::as_str).and_then(https_url))
        .filter(|u| u.chars().count() <= 2048)
        .take(REFERENCES_MAX)
        .collect();
    let cisa_adp = v
        .get("containers")
        .and_then(|c| c.get("adp"))
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .take(16)
                .find(|a| str_at(a, &["providerMetadata", "shortName"]) == Some("CISA-ADP"))
        });

    // The CNA's score takes precedence over the ADP's, as CISA specifies.
    let cna_name = cna
        .and_then(|c| str_at(c, &["providerMetadata", "shortName"]))
        .unwrap_or("CNA");
    let mut cvss = cvss_from(cna.and_then(|c| c.get("metrics")), cna_name)?;
    if cvss.is_none() {
        cvss = cvss_from(cisa_adp.and_then(|a| a.get("metrics")), "CISA-ADP")?;
    }
    let payload = Vulnerability {
        id: id.to_string(),
        aliases: Vec::new(),
        state: RecordState::Published,
        description,
        affected,
        severity: cvss.into_iter().collect(),
        references,
    };
    let ssvc = match cisa_adp {
        Some(adp) => ssvc_from(adp)?,
        None => None,
    };
    let mut d = Draft::new(id, revision, Payload::Vulnerability(payload));
    d.published_at = timefmt::normalize_opt(str_at(&v, &["cveMetadata", "datePublished"]));
    let cwes = cwes_from(cna);
    let o = d.finish(receipt)?;
    let mut sidecars: Vec<Output> = ssvc
        .map(|s| Output::sidecar(&o, Facts::Ssvc(s)))
        .into_iter()
        .collect();
    if !cwes.is_empty() {
        sidecars.push(Output::sidecar(&o, Facts::Weaknesses { cwes }));
    }
    Ok(Some((o, sidecars)))
}

/// The CNA's `problemTypes[].descriptions[].cweId`, in record order.
fn cwes_from(cna: Option<&Value>) -> Vec<String> {
    let ids = cna
        .and_then(|c| c.get("problemTypes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|p| p.get("descriptions").and_then(Value::as_array))
        .flat_map(|d| d.iter().take(64))
        .filter_map(|d| d.get("cweId").and_then(Value::as_str));
    collect_cwes(ids)
}

/// The entry count the archive's own end-of-central-directory record
/// declares. The zip reader indexes entries by name and silently keeps one of
/// any duplicates, so this is the only way to notice a repeated path.
fn declared_entries<R: Read + Seek>(reader: &mut R) -> Result<u64, ParseError> {
    const EOCD_MIN: u64 = 22;
    let io = |e: std::io::Error| archive_err(format!("reading archive directory: {e}"));
    let len = reader.seek(SeekFrom::End(0)).map_err(io)?;
    if len < EOCD_MIN {
        return Err(archive_err("too short to be a zip archive"));
    }
    let tail_len = len.min(EOCD_MIN + 65_535);
    let tail_start = len - tail_len;
    reader.seek(SeekFrom::Start(tail_start)).map_err(io)?;
    let mut tail = vec![0u8; tail_len as usize];
    reader.read_exact(&mut tail).map_err(io)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "EOCD_MIN is the 22-byte ZIP end-of-central-directory header length"
    )]
    let eocd = (0..=tail.len() - EOCD_MIN as usize)
        .rev()
        .find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| archive_err("no end-of-central-directory record"))?;
    let total16 = u16::from_le_bytes([tail[eocd + 10], tail[eocd + 11]]);
    if total16 != u16::MAX {
        return Ok(u64::from(total16));
    }
    // ZIP64: the locator sits immediately before the EOCD record.
    if eocd < 20 || tail[eocd - 20..eocd - 16] != [0x50, 0x4b, 0x06, 0x07] {
        return Ok(u64::from(total16));
    }
    let mut offset = [0u8; 8];
    offset.copy_from_slice(&tail[eocd - 12..eocd - 4]);
    reader
        .seek(SeekFrom::Start(u64::from_le_bytes(offset)))
        .map_err(io)?;
    let mut record = [0u8; 40];
    reader.read_exact(&mut record).map_err(io)?;
    if record[..4] != [0x50, 0x4b, 0x06, 0x06] {
        return Err(archive_err("bad ZIP64 end-of-central-directory record"));
    }
    let mut total = [0u8; 8];
    total.copy_from_slice(&record[32..40]);
    Ok(u64::from_le_bytes(total))
}

/// One CVE JSON 5 record fetched by id (`cve_record`, the broker's lookup
/// endpoint): parsed as an archive entry is, with the id it names.
pub fn parse_record(body: &[u8], receipt: &Receipt, sink: &mut Sink<'_>) -> Result<(), ParseError> {
    let v: Value = super::json(body)?;
    let id = str_at(&v, &["cveMetadata", "cveId"])
        .filter(|id| crate::sanitize::is_cve_id(id))
        .ok_or_else(|| ParseError::malformed("record has no valid cveMetadata.cveId"))?
        .to_string();
    if let Some((observation, sidecars)) = record(body, &id, receipt)? {
        sink(observation.into())?;
        for s in sidecars {
            sink(s)?;
        }
    }
    Ok(())
}

/// A delta archive. A baseline needs a scratch file: see [`parse_archive`].
pub fn parse<R: Read + Seek>(
    reader: R,
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    parse_archive(reader, receipt, limits, None, sink)
}

/// A delta, or a baseline whose inner archive is unpacked to `scratch`
/// (bounded, deleted afterwards) because a zip can only be read seekably.
pub fn parse_archive<R: Read + Seek>(
    reader: R,
    receipt: &Receipt,
    limits: &Limits,
    scratch: Option<&Path>,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let mut zip = open(reader, limits.archive_max_entries)?;
    if let Some(index) = super::cve_baseline::nested_entry(&mut zip)? {
        let scratch = scratch.ok_or_else(|| {
            archive_err("a nested baseline archive needs a scratch file next to the spooled body")
        })?;
        return super::cve_baseline::parse(zip, index, scratch, receipt, limits, sink);
    }
    records(zip, receipt, limits, sink)
}

/// Open an archive after checking its declared entry count and that the
/// reader saw exactly that many entries (no silently merged duplicates).
pub(crate) fn open<R: Read + Seek>(
    mut reader: R,
    max_entries: usize,
) -> Result<ZipArchive<R>, ParseError> {
    let declared = declared_entries(&mut reader)?;
    if declared > max_entries as u64 {
        return Err(ParseError::new(
            "too_many_records",
            format!("{declared} archive entries"),
        ));
    }
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|e| archive_err(format!("rewind: {e}")))?;
    let zip =
        ZipArchive::new(reader).map_err(|e| archive_err(format!("not a readable zip: {e}")))?;
    if zip.len() as u64 != declared {
        return Err(archive_err(
            "archive contains a duplicate path or an inconsistent directory",
        ));
    }
    Ok(zip)
}

/// Declared size over compressed size, rounded up. Non-empty content from
/// no compressed bytes is unbounded.
pub(crate) fn ratio(size: u64, compressed: u64) -> u64 {
    if compressed == 0 {
        u64::from(size > 0) * u64::MAX
    } else {
        size.div_ceil(compressed)
    }
}

/// Every record of an archive of CVE records.
pub(crate) fn records<R: Read + Seek>(
    mut zip: ZipArchive<R>,
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    // Pass 1: metadata only.
    let mut names: HashSet<Vec<u8>> = HashSet::with_capacity(zip.len());
    let mut records: Vec<(usize, String)> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    let mut declared_total: u64 = 0;
    for i in 0..zip.len() {
        let entry = zip
            .by_index_raw(i)
            .map_err(|e| archive_err(format!("entry {i}: {e}")))?;
        let raw = entry.name_raw().to_vec();
        let base = check_name(&raw)?.map(str::to_string);
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|m| m & 0o170_000 == 0o120_000)
        {
            return Err(archive_err("archive contains a symbolic link"));
        }
        if entry.encrypted() {
            return Err(archive_err("archive contains an encrypted entry"));
        }
        if !names.insert(raw) {
            return Err(archive_err("archive contains a duplicate path"));
        }
        let Some(base) = base else { continue };
        if entry.size() > limits.archive_entry_max_bytes {
            return Err(ParseError::new(
                "too_large",
                "archive entry larger than the per-entry cap",
            ));
        }
        if ratio(entry.size(), entry.compressed_size()) > limits.archive_max_ratio {
            return Err(ParseError::new(
                "too_large",
                "archive entry compression ratio exceeds the cap",
            ));
        }
        declared_total = declared_total.saturating_add(entry.size());
        if declared_total > limits.bulk_expanded_max_bytes {
            return Err(ParseError::new(
                "too_large",
                "archive expands beyond the extraction cap",
            ));
        }
        if IGNORED_FILES.contains(&base.as_str()) {
            continue;
        }
        let id = base.strip_suffix(".json").filter(|id| is_cve_id(id)).ok_or_else(|| {
            archive_err("archive contains a file that is not a CVE record (nested archives are not supported)")
        })?;
        if !ids.insert(id.to_string()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{id} appears twice in the archive"),
            ));
        }
        records.push((i, id.to_string()));
    }

    // Pass 2: bounded decompression, one record in memory at a time.
    let mut budget = limits.bulk_expanded_max_bytes;
    let mut buf = Vec::new();
    for (i, id) in records {
        let entry = zip
            .by_index(i)
            .map_err(|e| archive_err(format!("{id}: {e}")))?;
        buf.clear();
        let cap = limits.archive_entry_max_bytes.min(budget);
        let n = entry
            .take(cap + 1)
            .read_to_end(&mut buf)
            .map_err(|e| archive_err(format!("{id}: {e}")))? as u64;
        if n > cap {
            return Err(ParseError::new(
                "too_large",
                format!("{id}: entry expands beyond its cap"),
            ));
        }
        budget -= n;
        if let Some((observation, sidecars)) = record(&buf, &id, receipt)? {
            sink(observation.into())?;
            for s in sidecars {
                sink(s)?;
            }
        }
    }
    Ok(())
}
