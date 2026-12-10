//! Atlassian Statuspage v2 (`statuspage`): `summary.json` and
//! `incidents.json`, which share the `incidents` array shape.
//!
//! Emits unresolved incidents and incidents updated within the recent window
//! as `outage` observations. `scheduled_maintenances` is a separate array and
//! is never read, so maintenance is never reported as an incident. The
//! provider's status maps one to one; anything outside the documented
//! enumeration becomes `Unknown`. The provider's own impact rating
//! (`minor`, `major`, `critical`) is carried verbatim in `observed_impact`
//! as an attributed label; it sets no impact predicate (evidence-rules
//! `outage`: incident state alone does not establish impact). `none` and
//! unrecognised ratings leave it null. Each affected component's status,
//! which Statuspage gives as the component's status while the incident is
//! listed, goes in a `components` sidecar: the structured consequence the
//! newsroom reads (docs/08 "Provider incidents"). A status outside the
//! documented enumeration is not carried. The update history has no field
//! in the observation contract and is not read.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::extension::{ComponentState, ComponentStatus, Facts};
use station_contracts::observation::{IncidentState, Outage, Payload};
use time::Duration;

use super::{NAME_MAX, TITLE_MAX, https_url, json, provider_id};
use crate::sanitize::{clean, clean_required};
use crate::{Draft, Limits, Output, ParseError, Receipt, Sink, timefmt};

pub(crate) const COMPONENTS_MAX: usize = 64;

#[derive(Deserialize)]
struct Page {
    name: String,
}

#[derive(Deserialize)]
struct Document {
    page: Page,
    incidents: Vec<Incident>,
}

#[derive(Deserialize)]
struct Incident {
    id: String,
    name: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    impact: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    started_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    resolved_at: Option<String>,
    #[serde(default)]
    components: Option<Vec<Component>>,
    #[serde(default)]
    shortlink: Option<String>,
}

#[derive(Deserialize)]
struct Component {
    name: String,
    #[serde(default)]
    status: Option<String>,
}

#[must_use]
/// The provider's impact rating when it is one of Statuspage's stated
/// levels above `none`.
fn provider_rating(s: Option<&str>) -> Option<String> {
    s.filter(|r| matches!(*r, "minor" | "major" | "critical"))
        .map(str::to_string)
}

pub fn map_status(s: Option<&str>) -> IncidentState {
    match s {
        Some("investigating") => IncidentState::Investigating,
        Some("identified") => IncidentState::Identified,
        Some("monitoring") => IncidentState::Monitoring,
        // Statuspage closes an incident as "resolved" or "postmortem".
        Some("resolved" | "postmortem") => IncidentState::Resolved,
        Some("scheduled") => IncidentState::Scheduled,
        _ => IncidentState::Unknown,
    }
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let doc: Document = json(body)?;
    if doc.incidents.len() > limits.incidents_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} incidents", doc.incidents.len()),
        ));
    }
    let retrieved = timefmt::parse(&receipt.retrieved_at)
        .ok_or_else(|| ParseError::new("bad_receipt", "retrieved_at"))?;
    let cutoff = retrieved - Duration::days(limits.recent_days);

    let provider = clean_required(&doc.page.name, NAME_MAX, "page name")?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for inc in &doc.incidents {
        let id = provider_id(&inc.id, 64, "incident id")?;
        if !seen.insert(id.clone()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("incident {id} appears twice"),
            ));
        }
        let state = map_status(inc.status.as_deref());
        let resolved_at = timefmt::normalize_opt(inc.resolved_at.as_deref());
        let updated_at = timefmt::normalize_opt(inc.updated_at.as_deref());
        let created_at = timefmt::normalize_opt(inc.created_at.as_deref());
        let started_at =
            timefmt::normalize_opt(inc.started_at.as_deref()).or_else(|| created_at.clone());

        let closed = state == IncidentState::Resolved || resolved_at.is_some();
        let last_change = [&updated_at, &resolved_at, &created_at]
            .into_iter()
            .flatten()
            .filter_map(|t| timefmt::parse(t))
            .max();
        if closed && last_change.is_none_or(|t| t < cutoff) {
            continue;
        }
        // The provider's latest statement about the incident; an incident
        // with no time at all cannot be placed and is refused.
        let update_at = last_change.map(timefmt::format_utc).ok_or_else(|| {
            ParseError::new("invalid_field", format!("incident {id} has no timestamp"))
        })?;

        let mut components = Vec::new();
        let mut states = Vec::new();
        for c in inc.components.iter().flatten().take(COMPONENTS_MAX) {
            let name = clean(&c.name, NAME_MAX)?;
            if name.is_empty() || components.contains(&name) {
                continue;
            }
            if let Some(status) = c.status.as_deref().and_then(ComponentStatus::parse) {
                states.push(ComponentState {
                    name: name.clone(),
                    status,
                });
            }
            components.push(name);
        }
        let payload = Outage {
            incident_id: id.clone(),
            provider: provider.clone(),
            title: clean_required(&inc.name, TITLE_MAX, "incident name")?,
            state,
            components,
            region_ids: Vec::new(),
            observed_impact: provider_rating(inc.impact.as_deref()),
            cause: None,
            url: inc.shortlink.as_deref().and_then(https_url),
            update_at: update_at.clone(),
        };
        let mut d = Draft::new(id, update_at.clone(), Payload::Outage(payload));
        d.event_at = started_at;
        d.published_at = created_at;
        d.observed_at = Some(update_at);
        out.push((d.finish(receipt)?, states));
    }
    for (o, components) in out {
        let sidecar =
            (!components.is_empty()).then(|| Output::sidecar(&o, Facts::Components { components }));
        sink(o.into())?;
        if let Some(s) = sidecar {
            sink(s)?;
        }
    }
    Ok(())
}
