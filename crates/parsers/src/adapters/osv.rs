//! OSV (`osv`): one OSV record asked for by id (`GET /v1/vulns/<id>`, the
//! registry's lookup).
//!
//! The record yields one `vulnerability` observation: its id, its CVE
//! aliases, every affected package (ecosystem and name) with the first
//! fixed version its ranges state, and its summary. OSV states severity as
//! CVSS vectors without scores, and the station computes no score, so no
//! severity is kept. A withdrawn record is emitted as `withdrawn`.
//!
//! Its aliases in other databases ("GHSA-…", "PYSEC-…") follow as a
//! `database_aliases` sidecar: OSV's record for a CVE id is converted from
//! the CVE List and names a git range but no package, and the newsroom asks
//! OSV for the aliased records, which name the package and its fix.

use serde::Deserialize;
use station_contracts::extension::{DATABASE_ALIASES_MAX, Facts};
use station_contracts::lookups::is_database_id;
use station_contracts::observation::{
    Affected, AffectedStatus, Payload, RecordState, Vulnerability,
};

use super::{CVES_MAX, NAME_MAX, https_url, json};
use crate::sanitize::{clean, is_cve_id};
use crate::{Draft, Output, ParseError, Receipt, Sink, timefmt};

const PACKAGES_MAX: usize = 64;
const VERSION_MAX: usize = 64;
const SUMMARY_MAX: usize = 4096;
const REFERENCES_MAX: usize = 8;

#[derive(Deserialize)]
struct Record {
    id: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    published: Option<String>,
    modified: String,
    #[serde(default)]
    withdrawn: Option<String>,
    #[serde(default)]
    affected: Vec<Package>,
    #[serde(default)]
    references: Vec<Reference>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    package: Option<Name>,
    #[serde(default)]
    ranges: Vec<Range>,
}

#[derive(Deserialize)]
struct Name {
    ecosystem: String,
    name: String,
}

#[derive(Deserialize)]
struct Range {
    #[serde(default)]
    events: Vec<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Deserialize)]
struct Reference {
    url: String,
}

/// An OSV id: a bounded prefix-and-name token ("CVE-2025-3248",
/// "GHSA-rvqx-wpfh-mfx7", "PYSEC-2025-36").
fn is_osv_id(s: &str) -> bool {
    (3..=128).contains(&s.len())
        && s.contains('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

pub fn parse(body: &[u8], receipt: &Receipt, sink: &mut Sink<'_>) -> Result<(), ParseError> {
    let r: Record = json(body)?;
    if !is_osv_id(&r.id) {
        return Err(ParseError::new("invalid_field", "id is not an OSV id"));
    }
    let mut aliases: Vec<String> = r
        .aliases
        .iter()
        .filter(|a| is_cve_id(a) && **a != r.id)
        .take(CVES_MAX)
        .cloned()
        .collect();
    aliases.dedup();
    let mut elsewhere: Vec<String> = Vec::new();
    for a in &r.aliases {
        if is_database_id(a) && *a != r.id && !elsewhere.contains(a) {
            elsewhere.push(a.clone());
        }
    }
    elsewhere.truncate(DATABASE_ALIASES_MAX);
    let withdrawn = r.withdrawn.as_deref().is_some_and(|w| !w.trim().is_empty());
    let summary = r
        .summary
        .as_deref()
        .map(|s| clean(s, SUMMARY_MAX))
        .transpose()?
        .filter(|s| !s.is_empty());
    let record = Vulnerability {
        id: r.id.clone(),
        aliases,
        state: if withdrawn {
            RecordState::Withdrawn
        } else {
            RecordState::Published
        },
        description: summary,
        affected: affected(&r.affected)?,
        severity: Vec::new(),
        references: r
            .references
            .iter()
            .filter_map(|x| https_url(&x.url))
            .take(REFERENCES_MAX)
            .collect(),
    };
    let modified = timefmt::normalize_opt(Some(&r.modified))
        .ok_or_else(|| ParseError::new("invalid_field", "modified is not a timestamp"))?;
    let revision = if withdrawn {
        format!("withdrawn:{modified}")
    } else {
        modified.clone()
    };
    let mut d = Draft::new(r.id.clone(), revision, Payload::Vulnerability(record));
    d.published_at = timefmt::normalize_opt(r.published.as_deref());
    d.observed_at = Some(modified);
    let o = d.finish(receipt)?;
    let sidecar = (!elsewhere.is_empty())
        .then(|| Output::sidecar(&o, Facts::DatabaseAliases { ids: elsewhere }));
    sink(o.into())?;
    sidecar.map_or(Ok(()), sink)
}

/// Affected packages, each with the first fixed version its ranges state.
fn affected(list: &[Package]) -> Result<Vec<Affected>, ParseError> {
    let mut out: Vec<Affected> = Vec::new();
    for p in list.iter().take(PACKAGES_MAX) {
        let Some(pkg) = &p.package else { continue };
        let ecosystem = clean(&pkg.ecosystem, 40)?;
        let name = clean(&pkg.name, NAME_MAX)?;
        if ecosystem.is_empty() || name.is_empty() {
            continue;
        }
        let fixed = p
            .ranges
            .iter()
            .flat_map(|r| &r.events)
            .find_map(|e| e.get("fixed").and_then(serde_json::Value::as_str))
            .map(|f| clean(f, VERSION_MAX))
            .transpose()?
            .filter(|f| !f.is_empty());
        out.push(Affected {
            ecosystem: Some(ecosystem),
            vendor: None,
            product: name,
            version_text: None,
            status: AffectedStatus::Affected,
            // A missing fixed event is unknown, not "no fix".
            fixed_version: fixed,
        });
    }
    Ok(out)
}
