//! Atlassian Statuspage v2 (`statuspage`): `summary.json` and
//! `incidents.json`, which share the `incidents` array shape.
//!
//! Emits unresolved incidents and incidents updated within the recent window.
//! `scheduled_maintenances` is a separate array and is never read, so
//! maintenance is never reported as an incident. Status and impact map one to
//! one; anything outside the documented enumerations becomes `Unknown`.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::observation::{
    IncidentImpact, IncidentStatus, IncidentUpdate, Payload, ServiceStatus,
};
use time::Duration;

use super::{NAME_MAX, TITLE_MAX, json, provider_id};
use crate::sanitize::{clean, clean_required};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

pub(crate) const COMPONENTS_MAX: usize = 64;
/// Provider updates kept per incident, newest first before sorting.
pub(crate) const UPDATES_MAX: usize = 64;

#[derive(Deserialize)]
struct Document {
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
    #[serde(default, rename = "incident_updates")]
    updates: Option<Vec<Update>>,
}

#[derive(Deserialize)]
struct Component {
    #[serde(default)]
    id: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct Update {
    id: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    display_at: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}

#[must_use]
pub fn map_status(s: Option<&str>) -> IncidentStatus {
    match s {
        Some("investigating") => IncidentStatus::Investigating,
        Some("identified") => IncidentStatus::Identified,
        Some("monitoring") => IncidentStatus::Monitoring,
        // Statuspage closes an incident as "resolved" or "postmortem".
        Some("resolved" | "postmortem") => IncidentStatus::Resolved,
        _ => IncidentStatus::Unknown,
    }
}

#[must_use]
pub fn map_impact(s: Option<&str>) -> IncidentImpact {
    match s {
        Some("none") => IncidentImpact::None,
        Some("maintenance") => IncidentImpact::Maintenance,
        Some("minor") => IncidentImpact::Minor,
        Some("major") => IncidentImpact::Major,
        Some("critical") => IncidentImpact::Critical,
        _ => IncidentImpact::Unknown,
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
        let status = map_status(inc.status.as_deref());
        let resolved_at = timefmt::normalize_opt(inc.resolved_at.as_deref());
        let updated_at = timefmt::normalize_opt(inc.updated_at.as_deref());
        let created_at = timefmt::normalize_opt(inc.created_at.as_deref());
        let started_at =
            timefmt::normalize_opt(inc.started_at.as_deref()).or_else(|| created_at.clone());

        let closed = status == IncidentStatus::Resolved || resolved_at.is_some();
        let last_change = [&updated_at, &resolved_at, &created_at]
            .into_iter()
            .flatten()
            .filter_map(|t| timefmt::parse(t))
            .max();
        if closed && last_change.is_none_or(|t| t < cutoff) {
            continue;
        }

        let mut components = Vec::new();
        let mut component_ids = Vec::new();
        for c in inc.components.iter().flatten().take(COMPONENTS_MAX) {
            let name = clean(&c.name, NAME_MAX)?;
            if !name.is_empty() && !components.contains(&name) {
                components.push(name);
            }
            if let Some(cid) = &c.id {
                let cid = provider_id(cid, 64, "component id")?;
                if !component_ids.contains(&cid) {
                    component_ids.push(cid);
                }
            }
        }
        let updates = updates(inc.updates.as_deref().unwrap_or(&[]))?;
        let revision = updated_at
            .clone()
            .or_else(|| created_at.clone())
            .unwrap_or_default();
        let payload = ServiceStatus {
            incident_id: id.clone(),
            name: clean_required(&inc.name, TITLE_MAX, "incident name")?,
            status,
            impact: map_impact(inc.impact.as_deref()),
            components,
            started_at: started_at.clone(),
            updated_at: updated_at.clone(),
            resolved_at,
            component_ids,
            updates,
        };
        let mut d = Draft::new(id, revision, Payload::ServiceStatus(payload));
        d.event_at = started_at;
        d.published_at = created_at;
        d.observed_at = updated_at;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o)?;
    }
    Ok(())
}

/// The provider's update history, oldest first. Updates may arrive in any
/// order; ties on time keep the provider id order.
fn updates(list: &[Update]) -> Result<Vec<IncidentUpdate>, ParseError> {
    let mut out = Vec::new();
    for u in list.iter().take(UPDATES_MAX) {
        let update_id = provider_id(&u.id, 64, "incident update id")?;
        if out
            .iter()
            .any(|x: &IncidentUpdate| x.update_id == update_id)
        {
            return Err(ParseError::new(
                "duplicate_id",
                format!("incident update {update_id} appears twice"),
            ));
        }
        out.push(IncidentUpdate {
            update_id,
            status: map_status(u.status.as_deref()),
            at: timefmt::normalize_opt(u.display_at.as_deref().or(u.created_at.as_deref())),
        });
    }
    out.sort_by(|a, b| {
        let key = |u: &IncidentUpdate| u.at.as_deref().and_then(timefmt::parse);
        key(a)
            .cmp(&key(b))
            .then_with(|| a.update_id.cmp(&b.update_id))
    });
    Ok(out)
}
