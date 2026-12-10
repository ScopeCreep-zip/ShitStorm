//! GitHub Advisory Database, global advisories REST list (`github_advisory`).
//!
//! Each reviewed advisory yields one `Advisory` and, per
//! affected package entry, one `Vendor` record carrying the first patched
//! version when the database states one. The `vendor` field holds the package
//! ecosystem ("npm", "pip", ...): the database, not the package author, is the
//! party making the statement, and the envelope's `source_id` says so.
//! A withdrawn advisory is emitted with `withdrawn` set on every record, as a
//! revision, so anything that aired from it can be corrected. Unreviewed and
//! malware entries are not emitted.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use station_contracts::observation::{Advisory, Payload, Remediation, VendorFix};

use super::{NAME_MAX, TITLE_MAX, json};
use crate::canonical::sha256_hex;
use crate::sanitize::{clean, clean_required, is_cve_id, safe_url};
use crate::{Draft, Limits, ParseError, RECORD_ID_MAX, Receipt, Sink, timefmt};

const PACKAGES_MAX: usize = 64;
const VERSION_MAX: usize = 64;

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
    vulnerabilities: Option<Vec<Vulnerable>>,
}

#[derive(Deserialize)]
struct Vulnerable {
    #[serde(default)]
    package: Option<Package>,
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
        let cve_ids: Vec<String> = match item.cve_id.as_deref() {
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

        let advisory = Advisory {
            advisory_id: item.ghsa_id.clone(),
            title: clean_required(&item.summary, TITLE_MAX, "summary")?,
            url: item.html_url.as_deref().and_then(safe_url),
            cve_ids: cve_ids.clone(),
            updated_at: updated.clone(),
            // The GHSA summary is already the title.
            summary: None,
            withdrawn,
        };
        let mut d = Draft::new(
            item.ghsa_id.clone(),
            revision.clone(),
            Payload::Advisory(advisory),
        );
        d.published_at.clone_from(&published);
        out.push(d.finish(receipt)?);

        let mut occurrence: HashMap<(String, String), usize> = HashMap::new();
        for v in item.vulnerabilities.iter().flatten().take(PACKAGES_MAX) {
            let Some(pkg) = &v.package else { continue };
            let ecosystem = clean(&pkg.ecosystem, 40)?;
            let name = clean(&pkg.name, NAME_MAX)?;
            if ecosystem.is_empty() || name.is_empty() {
                continue;
            }
            let fixed_version = match v
                .first_patched_version
                .as_deref()
                .map(|s| clean(s, VERSION_MAX))
                .transpose()?
            {
                Some(s) if !s.is_empty() => Some(s),
                _ => None,
            };
            let n = occurrence
                .entry((ecosystem.clone(), name.clone()))
                .or_insert(0);
            let mut record_id = format!("{}/{}/{}/{}", item.ghsa_id, ecosystem, name, *n);
            *n += 1;
            if record_id.len() > RECORD_ID_MAX {
                record_id = format!(
                    "{}/sha256:{}",
                    item.ghsa_id,
                    sha256_hex(record_id.as_bytes())
                );
            }
            let fix = VendorFix {
                vendor: ecosystem,
                product: name,
                advisory_id: item.ghsa_id.clone(),
                cve_ids: cve_ids.clone(),
                // A missing patched version is unknown, not "no fix".
                remediation: if fixed_version.is_some() {
                    Remediation::VendorFix
                } else {
                    Remediation::Unknown
                },
                fixed_version,
                withdrawn,
            };
            let mut d = Draft::new(record_id, revision.clone(), Payload::Vendor(fix));
            d.published_at.clone_from(&published);
            out.push(d.finish(receipt)?);
        }
    }
    for o in out {
        sink(o)?;
    }
    Ok(())
}
