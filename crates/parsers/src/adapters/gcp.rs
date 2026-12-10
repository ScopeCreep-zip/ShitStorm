//! Google Cloud `incidents.json` (`gcp_incidents`): a rolling history array.
//!
//! The feed has no enumerated "monitoring" state, so only two states are
//! derived: an incident with an `end`, or whose most recent update is
//! `AVAILABLE`, is `Resolved`; an open incident whose most recent update is
//! one of the three known service states is `Identified` (the provider has
//! publicly stated it). Anything else is `Unknown`.
//!
//! Impact carries the provider's own `status_impact` and `severity`; it is not
//! a station severity:
//!
//! | `status_impact`        | low   | medium | high     |
//! |----------------------|-------|--------|----------|
//! | `SERVICE_INFORMATION`  | None  | None   | None     |
//! | `SERVICE_DISRUPTION`   | Minor | Minor  | Major    |
//! | `SERVICE_OUTAGE`       | Major | Major  | Critical |
//!
//! Unknown values of either field give `Unknown`.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::observation::{IncidentImpact, IncidentStatus, Payload, ServiceStatus};
use time::Duration;

use super::statuspage::COMPONENTS_MAX;
use super::{NAME_MAX, TITLE_MAX, json, provider_id};
use crate::sanitize::{clean, clean_required};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

#[derive(Deserialize)]
struct Incident {
    id: String,
    #[serde(default)]
    begin: Option<String>,
    #[serde(default)]
    end: Option<String>,
    #[serde(default)]
    created: Option<String>,
    #[serde(default)]
    modified: Option<String>,
    external_desc: String,
    #[serde(default)]
    most_recent_update: Option<Update>,
    #[serde(default)]
    status_impact: Option<String>,
    #[serde(default)]
    severity: Option<String>,
    #[serde(default)]
    affected_products: Option<Vec<Product>>,
}

#[derive(Deserialize)]
struct Update {
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
struct Product {
    title: String,
}

#[must_use]
pub fn map_impact(status_impact: Option<&str>, severity: Option<&str>) -> IncidentImpact {
    let level = match severity {
        Some("low") => 0,
        Some("medium") => 1,
        Some("high") => 2,
        _ => return IncidentImpact::Unknown,
    };
    match (status_impact, level) {
        (Some("SERVICE_INFORMATION"), _) => IncidentImpact::None,
        (Some("SERVICE_DISRUPTION"), 0 | 1) => IncidentImpact::Minor,
        (Some("SERVICE_DISRUPTION"), _) | (Some("SERVICE_OUTAGE"), 0 | 1) => IncidentImpact::Major,
        (Some("SERVICE_OUTAGE"), _) => IncidentImpact::Critical,
        _ => IncidentImpact::Unknown,
    }
}

#[must_use]
pub fn map_status(has_end: bool, update_status: Option<&str>) -> IncidentStatus {
    match (has_end, update_status) {
        (true, _) | (_, Some("AVAILABLE")) => IncidentStatus::Resolved,
        (false, Some("SERVICE_INFORMATION" | "SERVICE_DISRUPTION" | "SERVICE_OUTAGE")) => {
            IncidentStatus::Identified
        }
        _ => IncidentStatus::Unknown,
    }
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let incidents: Vec<Incident> = json(body)?;
    if incidents.len() > limits.incidents_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} incidents", incidents.len()),
        ));
    }
    let retrieved = timefmt::parse(&receipt.retrieved_at)
        .ok_or_else(|| ParseError::new("bad_receipt", "retrieved_at"))?;
    let cutoff = retrieved - Duration::days(limits.recent_days);

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for inc in &incidents {
        let id = provider_id(&inc.id, 64, "incident id")?;
        if !seen.insert(id.clone()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("incident {id} appears twice"),
            ));
        }
        let begin = timefmt::normalize_opt(inc.begin.as_deref());
        let end = timefmt::normalize_opt(inc.end.as_deref());
        let created = timefmt::normalize_opt(inc.created.as_deref());
        let modified = timefmt::normalize_opt(inc.modified.as_deref());
        // A non-empty `end` we cannot read still means the provider closed it.
        let has_end = inc.end.as_deref().is_some_and(|e| !e.trim().is_empty());
        let status = map_status(
            has_end,
            inc.most_recent_update
                .as_ref()
                .and_then(|u| u.status.as_deref()),
        );

        let last_change = [&modified, &end, &created, &begin]
            .into_iter()
            .flatten()
            .filter_map(|t| timefmt::parse(t))
            .max();
        if status == IncidentStatus::Resolved && last_change.is_none_or(|t| t < cutoff) {
            continue;
        }

        let mut components = Vec::new();
        for p in inc.affected_products.iter().flatten().take(COMPONENTS_MAX) {
            let title = clean(&p.title, NAME_MAX)?;
            if !title.is_empty() && !components.contains(&title) {
                components.push(title);
            }
        }
        let payload = ServiceStatus {
            incident_id: id.clone(),
            name: clean_required(&inc.external_desc, TITLE_MAX, "external_desc")?,
            status,
            impact: map_impact(inc.status_impact.as_deref(), inc.severity.as_deref()),
            components,
            started_at: begin.clone(),
            updated_at: modified.clone(),
            resolved_at: end,
            component_ids: Vec::new(),
            updates: Vec::new(),
        };
        let revision = modified
            .clone()
            .or_else(|| created.clone())
            .unwrap_or_default();
        let mut d = Draft::new(id, revision, Payload::ServiceStatus(payload));
        d.event_at = begin;
        d.published_at = created;
        d.observed_at = modified;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o)?;
    }
    Ok(())
}
