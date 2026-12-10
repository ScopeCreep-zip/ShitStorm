//! CISA Known Exploited Vulnerabilities catalog (`kev_json`).
//!
//! The catalog is accepted whole or not at all: `count` must equal the number
//! of entries, every CVE ID must be well formed and unique, every date a real
//! calendar date. `forensicTriage` and `cwes` travel as sidecars; other
//! additive upstream fields are ignored.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::extension::{Facts, collect_cwes};
use station_contracts::observation::{Kev, Payload, RansomwareUse};

use super::{LONG_TEXT_MAX, NAME_MAX, TITLE_MAX, json};
use crate::sanitize::{clean_required, is_cve_id};
use crate::{Draft, Limits, Output, ParseError, Receipt, Sink, timefmt};

#[derive(Deserialize)]
struct Catalog {
    #[serde(rename = "catalogVersion")]
    version: String,
    #[serde(rename = "dateReleased")]
    date_released: String,
    count: u64,
    vulnerabilities: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "cveID")]
    cve_id: String,
    #[serde(rename = "vendorProject")]
    vendor_project: String,
    product: String,
    #[serde(rename = "vulnerabilityName")]
    vulnerability_name: String,
    #[serde(rename = "dateAdded")]
    date_added: String,
    #[serde(rename = "requiredAction")]
    required_action: String,
    #[serde(rename = "dueDate", default)]
    due_date: Option<String>,
    #[serde(rename = "knownRansomwareCampaignUse", default)]
    known_ransomware_campaign_use: Option<String>,
    /// BOD 26-04's triage flag ("Yes"/"No"); absent in older entries.
    #[serde(rename = "forensicTriage", default)]
    forensic_triage: Option<String>,
    /// CWE ids; absent or empty in older entries.
    #[serde(default)]
    cwes: Vec<String>,
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let catalog: Catalog = json(body)?;
    let n = catalog.vulnerabilities.len();
    if n > limits.kev_max_records {
        return Err(ParseError::new(
            "too_many_records",
            format!("{n} catalog entries"),
        ));
    }
    if catalog.count != n as u64 {
        return Err(ParseError::malformed(format!(
            "count {} does not match {n} entries",
            catalog.count
        )));
    }
    let revision = clean_required(&catalog.version, 64, "catalogVersion")?;
    let released = timefmt::normalize(&catalog.date_released)
        .ok_or_else(|| ParseError::new("invalid_field", "dateReleased is not a timestamp"))?;

    // Validate everything before emitting anything.
    let mut seen = HashSet::with_capacity(n);
    let mut drafts = Vec::with_capacity(n);
    for e in &catalog.vulnerabilities {
        if !is_cve_id(&e.cve_id) {
            return Err(ParseError::new(
                "invalid_field",
                "cveID is not a CVE identifier",
            ));
        }
        if !seen.insert(e.cve_id.as_str()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{} appears twice", e.cve_id),
            ));
        }
        if !timefmt::is_date(&e.date_added) {
            return Err(ParseError::new(
                "invalid_field",
                format!("{}: dateAdded is not a date", e.cve_id),
            ));
        }
        let due_date = match e.due_date.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(d) if timefmt::is_date(d) => Some(d.to_string()),
            Some(_) => {
                return Err(ParseError::new(
                    "invalid_field",
                    format!("{}: dueDate is not a date", e.cve_id),
                ));
            }
        };
        let kev = Kev {
            cve: e.cve_id.clone(),
            catalog_version: revision.clone(),
            date_added: e.date_added.clone(),
            vendor: clean_required(&e.vendor_project, NAME_MAX, "vendorProject")?,
            product: clean_required(&e.product, NAME_MAX, "product")?,
            name: clean_required(&e.vulnerability_name, TITLE_MAX, "vulnerabilityName")?,
            required_action: clean_required(&e.required_action, LONG_TEXT_MAX, "requiredAction")?,
            due_date,
            // "Unknown" means CISA lacks confirmation, not that there is none.
            ransomware_use: if e.known_ransomware_campaign_use.as_deref() == Some("Known") {
                RansomwareUse::Known
            } else {
                RansomwareUse::Unknown
            },
        };
        let mut d = Draft::new(e.cve_id.clone(), revision.clone(), Payload::Kev(kev));
        d.published_at = Some(released.clone());
        d.effective_date = Some(e.date_added.clone());
        let forensic_triage = match e.forensic_triage.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if t.eq_ignore_ascii_case("yes") => Some(true),
            Some(t) if t.eq_ignore_ascii_case("no") => Some(false),
            Some(_) => {
                return Err(ParseError::new(
                    "invalid_field",
                    format!("{}: forensicTriage is neither Yes nor No", e.cve_id),
                ));
            }
        };
        let cwes = collect_cwes(e.cwes.iter().map(String::as_str));
        drafts.push((d.finish(receipt)?, forensic_triage, cwes));
    }
    for (o, forensic_triage, cwes) in drafts {
        let triage =
            forensic_triage.map(|t| Output::sidecar(&o, Facts::KevTriage { forensic_triage: t }));
        let weaknesses =
            (!cwes.is_empty()).then(|| Output::sidecar(&o, Facts::Weaknesses { cwes }));
        sink(o.into())?;
        for s in triage.into_iter().chain(weaknesses) {
            sink(s)?;
        }
    }
    Ok(())
}
