//! GitHub Advisory Database, global advisories REST list (`github_advisory`).
//!
//! Each reviewed advisory yields one `vulnerability` observation (adapter
//! contract): the GHSA id, its CVE aliases, every affected package with the
//! database's vulnerable range as version text and the first patched
//! version when stated, and the database's CVSS score attributed to GitHub:
//! the legacy `cvss` object, else `cvss_severities.cvss_v3`, else
//! `cvss_severities.cvss_v4` (GitHub leaves `cvss` null when it scores an
//! advisory in CVSS 4.0 only), each labelled by its vector's own version.
//! The database, not the package author, makes the statement, and the
//! envelope's `source_id` says so. A withdrawn advisory is emitted with state
//! `withdrawn`, as a revision, so anything that aired from it can be
//! corrected. Unreviewed and malware entries are not emitted.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::observation::{
    Affected, AffectedStatus, Payload, RecordState, Severity, Vulnerability,
};

use super::{NAME_MAX, https_url, json};
use crate::sanitize::{clean, clean_required, is_cve_id};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const PACKAGES_MAX: usize = 64;
const VERSION_MAX: usize = 64;
/// Longest advisory summary kept as the description, in bytes.
const DESCRIPTION_MAX: usize = 4096;

#[derive(Deserialize)]
struct Item {
    ghsa_id: String,
    #[serde(default)]
    cve_id: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    summary: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    withdrawn_at: Option<String>,
    #[serde(default)]
    vulnerabilities: Option<Vec<AffectedPackage>>,
    #[serde(default)]
    cvss: Option<Cvss>,
    #[serde(default)]
    cvss_severities: Option<CvssSeverities>,
}

#[derive(Deserialize)]
struct CvssSeverities {
    #[serde(default)]
    cvss_v3: Option<Cvss>,
    #[serde(default)]
    cvss_v4: Option<Cvss>,
}

#[derive(Deserialize)]
struct Cvss {
    #[serde(default)]
    score: Option<f64>,
    #[serde(default)]
    vector_string: Option<String>,
}

#[derive(Deserialize)]
struct AffectedPackage {
    #[serde(default)]
    package: Option<Package>,
    #[serde(default)]
    vulnerable_version_range: Option<String>,
    #[serde(default)]
    first_patched_version: Option<String>,
}

#[derive(Deserialize)]
struct Package {
    ecosystem: String,
    name: String,
}

fn is_ghsa_id(s: &str) -> bool {
    let mut parts = s.split('-');
    parts.next() == Some("GHSA")
        && parts.clone().count() == 3
        && parts.all(|p| {
            p.len() == 4
                && p.bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
        })
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let items: Vec<Item> = json(body)?;
    if items.len() > limits.advisories_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} advisories", items.len()),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in &items {
        if !is_ghsa_id(&item.ghsa_id) {
            return Err(ParseError::new(
                "invalid_field",
                "ghsa_id is not a GHSA identifier",
            ));
        }
        if !seen.insert(item.ghsa_id.as_str()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{} appears twice", item.ghsa_id),
            ));
        }
        let aliases: Vec<String> = match item.cve_id.as_deref() {
            None | Some("") => Vec::new(),
            Some(c) if is_cve_id(c) => vec![c.to_string()],
            Some(_) => {
                return Err(ParseError::new(
                    "invalid_field",
                    format!("{}: cve_id is not a CVE identifier", item.ghsa_id),
                ));
            }
        };
        let withdrawn = item
            .withdrawn_at
            .as_deref()
            .is_some_and(|w| !w.trim().is_empty());
        if item.kind.as_deref() != Some("reviewed") {
            continue;
        }
        let published = timefmt::normalize_opt(item.published_at.as_deref());
        let updated = timefmt::normalize_opt(item.updated_at.as_deref());
        let mut revision = updated
            .clone()
            .or_else(|| published.clone())
            .unwrap_or_default();
        if withdrawn {
            revision = format!("withdrawn:{revision}");
        }
        let record = Vulnerability {
            id: item.ghsa_id.clone(),
            aliases,
            state: if withdrawn {
                RecordState::Withdrawn
            } else {
                RecordState::Published
            },
            description: Some(clean_required(&item.summary, DESCRIPTION_MAX, "summary")?),
            affected: affected(item.vulnerabilities.as_deref().unwrap_or(&[]))?,
            severity: severity(item)?,
            references: item
                .html_url
                .as_deref()
                .and_then(https_url)
                .into_iter()
                .collect(),
        };
        let mut d = Draft::new(
            item.ghsa_id.clone(),
            revision,
            Payload::Vulnerability(record),
        );
        d.published_at = published;
        d.observed_at = updated;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}

/// Affected packages, each with the database's range and first fix.
fn affected(list: &[AffectedPackage]) -> Result<Vec<Affected>, ParseError> {
    let mut out = Vec::new();
    for v in list.iter().take(PACKAGES_MAX) {
        let Some(pkg) = &v.package else { continue };
        let ecosystem = clean(&pkg.ecosystem, 40)?;
        let name = clean(&pkg.name, NAME_MAX)?;
        if ecosystem.is_empty() || name.is_empty() {
            continue;
        }
        let text = |s: Option<&str>| -> Result<Option<String>, ParseError> {
            Ok(s.map(|s| clean(s, VERSION_MAX))
                .transpose()?
                .filter(|s| !s.is_empty()))
        };
        out.push(Affected {
            ecosystem: Some(ecosystem),
            vendor: None,
            product: name,
            version_text: text(v.vulnerable_version_range.as_deref())?,
            status: AffectedStatus::Affected,
            // A missing patched version is unknown, not "no fix".
            fixed_version: text(v.first_patched_version.as_deref())?,
        });
    }
    Ok(out)
}

/// The database's CVSS score, attributed to GitHub, with the system read
/// from the vector's own version prefix; no vector, no score. GitHub
/// writes an unscored version as a null vector with score 0.
fn severity(item: &Item) -> Result<Vec<Severity>, ParseError> {
    let listed = item.cvss_severities.as_ref();
    let scored = [
        item.cvss.as_ref(),
        listed.and_then(|c| c.cvss_v3.as_ref()),
        listed.and_then(|c| c.cvss_v4.as_ref()),
    ]
    .into_iter()
    .flatten()
    .find_map(|c| match c {
        Cvss {
            score: Some(score),
            vector_string: Some(vector),
        } => Some((score, vector)),
        _ => None,
    });
    let Some((score, vector)) = scored else {
        return Ok(Vec::new());
    };
    let vector = clean(vector, 512)?;
    let Some(version) = vector
        .strip_prefix("CVSS:")
        .and_then(|v| v.split('/').next())
        .filter(|v| !v.is_empty() && v.len() <= 8)
    else {
        return Ok(Vec::new());
    };
    if !(score.is_finite() && (0.0..=10.0).contains(score)) {
        return Err(ParseError::new(
            "invalid_field",
            "cvss score is outside 0..=10",
        ));
    }
    Ok(vec![Severity {
        system: format!("CVSS {version}"),
        score: *score,
        vector: Some(vector.clone()),
        assessor: "GitHub".to_string(),
    }])
}
