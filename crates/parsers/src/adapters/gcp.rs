//! Google Cloud `incidents.json` (`gcp_incidents`): a rolling history array.
//!
//! The feed has no enumerated "monitoring" state, so only two states are
//! derived: an incident with an `end`, or whose most recent update is
//! `AVAILABLE`, is `Resolved`; an open incident whose most recent update is
//! one of the three known service states is `Identified` (the provider has
//! publicly stated it). Anything else is `Unknown`.
//!
//! `status_impact` and `severity` are the provider's own impact labels;
//! the observation contract has no field for them and they are not read.
//! The feed names no provider, so `provider` is the fixed name of the one
//! documented endpoint this adapter reads.

use std::collections::HashSet;

use serde::Deserialize;
use station_contracts::observation::{IncidentState, Outage, Payload};
use time::Duration;

use super::statuspage::COMPONENTS_MAX;
use super::{NAME_MAX, TITLE_MAX, json, provider_id};

const PROVIDER: &str = "Google Cloud";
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
pub fn map_status(has_end: bool, update_status: Option<&str>) -> IncidentState {
    match (has_end, update_status) {
        (true, _) | (_, Some("AVAILABLE")) => IncidentState::Resolved,
        (false, Some("SERVICE_INFORMATION" | "SERVICE_DISRUPTION" | "SERVICE_OUTAGE")) => {
            IncidentState::Identified
        }
        _ => IncidentState::Unknown,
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
        if status == IncidentState::Resolved && last_change.is_none_or(|t| t < cutoff) {
            continue;
        }

        let mut components = Vec::new();
        for p in inc.affected_products.iter().flatten().take(COMPONENTS_MAX) {
            let title = clean(&p.title, NAME_MAX)?;
            if !title.is_empty() && !components.contains(&title) {
                components.push(title);
            }
        }
        let Some(update_at) = last_change.map(timefmt::format_utc) else {
            return Err(ParseError::new(
                "invalid_field",
                format!("incident {id} has no timestamp"),
            ));
        };
        let payload = Outage {
            incident_id: id.clone(),
            provider: PROVIDER.to_string(),
            title: clean_required(&inc.external_desc, TITLE_MAX, "external_desc")?,
            state: status,
            components,
            region_ids: Vec::new(),
            observed_impact: None,
            cause: None,
            url: None,
            update_at: update_at.clone(),
        };
        let mut d = Draft::new(id, update_at.clone(), Payload::Outage(payload));
        d.event_at = begin;
        d.published_at = created;
        d.observed_at = Some(update_at);
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}
