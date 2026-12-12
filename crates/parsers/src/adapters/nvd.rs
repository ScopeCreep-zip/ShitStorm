//! NIST NVD CVE API 2.0 (`nvd`), one record asked for by id
//! (`/rest/json/cves/2.0?cveId=<id>`, the registry's lookup).
//!
//! NVD relays the CNA's and CISA-ADP's data alongside its own (registry
//! `endpoint_note`); a relay is never independent corroboration. So the
//! record keeps only what NVD itself authored: CVSS metrics whose `source`
//! is `nvd@nist.gov`, newest CVSS version first, attributed to NIST NVD.
//! Descriptions, references, weaknesses and the relayed metrics are left
//! out. A rejected CVE is emitted as `rejected` so anything that aired from
//! it can be corrected. A response listing no record (an id NVD does not
//! hold) is an accepted document with nothing in it.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::observation::{Payload, RecordState, Severity, Vulnerability};

use super::json;
use crate::sanitize::{clean, is_cve_id};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

/// NVD's own metrics, as opposed to the CNA's and ADP's it relays.
const NVD_SOURCE: &str = "nvd@nist.gov";
const ASSESSOR: &str = "NIST NVD";
/// The metric arrays in the order a card prefers them.
const METRICS: [&str; 4] = [
    "cvssMetricV40",
    "cvssMetricV31",
    "cvssMetricV30",
    "cvssMetricV2",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    format: String,
    vulnerabilities: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    cve: Cve,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cve {
    id: String,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
    #[serde(default)]
    vuln_status: Option<String>,
    #[serde(default)]
    metrics: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metric {
    source: String,
    cvss_data: CvssData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CvssData {
    version: String,
    #[serde(default)]
    vector_string: Option<String>,
    base_score: f64,
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let response: Response = json(body)?;
    if response.format != "NVD_CVE" {
        return Err(ParseError::malformed("format is not NVD_CVE"));
    }
    if response.vulnerabilities.len() > limits.advisories_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} records", response.vulnerabilities.len()),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for Entry { cve } in &response.vulnerabilities {
        if !is_cve_id(&cve.id) {
            return Err(ParseError::new("invalid_field", "id is not a CVE id"));
        }
        if !seen.insert(cve.id.as_str()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{} appears twice", cve.id),
            ));
        }
        let state = match cve.vuln_status.as_deref() {
            Some("Rejected") => RecordState::Rejected,
            Some(_) => RecordState::Published,
            None => RecordState::Unknown,
        };
        let record = Vulnerability {
            id: cve.id.clone(),
            aliases: Vec::new(),
            state,
            description: None,
            affected: Vec::new(),
            severity: severity(&cve.metrics)?,
            references: Vec::new(),
        };
        let published = timefmt::normalize_opt(cve.published.as_deref());
        let modified = timefmt::normalize_opt(cve.last_modified.as_deref());
        let revision = modified
            .clone()
            .or_else(|| published.clone())
            .unwrap_or_default();
        let mut d = Draft::new(cve.id.clone(), revision, Payload::Vulnerability(record));
        d.published_at = published;
        d.observed_at = modified;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}

/// NVD's own scores, at most one per CVSS version, newest version first.
fn severity(
    metrics: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<Severity>, ParseError> {
    let mut out = Vec::new();
    for key in METRICS {
        let Some(list) = metrics.get(key) else {
            continue;
        };
        let list: Vec<Metric> = serde_json::from_value(list.clone())
            .map_err(|e| ParseError::malformed(format!("{key}: {e}")))?;
        let Some(m) = list.iter().find(|m| m.source == NVD_SOURCE) else {
            continue;
        };
        let score = m.cvss_data.base_score;
        if !(score.is_finite() && (0.0..=10.0).contains(&score)) {
            return Err(ParseError::new(
                "invalid_field",
                format!("{key}: baseScore is outside 0..=10"),
            ));
        }
        let version = clean(&m.cvss_data.version, 8)?;
        if version.is_empty() {
            continue;
        }
        out.push(Severity {
            system: format!("CVSS {version}"),
            score,
            vector: m
                .cvss_data
                .vector_string
                .as_deref()
                .map(|v| clean(v, 512))
                .transpose()?
                .filter(|v| !v.is_empty()),
            assessor: ASSESSOR.to_string(),
        });
    }
    Ok(out)
}
