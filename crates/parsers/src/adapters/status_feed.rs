//! Provider status feeds in RSS 2.0 or Atom (`status_feed`): Microsoft
//! Azure, Okta, Fastly and AWS publish their incidents this way.
//!
//! A feed lists one item per provider statement, so an incident appears
//! once per update. Items are grouped by incident (the `incident/<id>`
//! segment of the item's link or identifier, which all three providers
//! use; AWS's `#<service>-<region>_<time>` guid groups by its service and
//! region) and the newest statement stands for the incident: one `outage`
//! observation per incident, dated by that statement (`update_at`). Items
//! whose newest statement is older than the recent window are left out.
//!
//! These feeds carry no structured state. A state is read only where the
//! provider writes one as the first word of the item title, as Okta does
//! ("Resolved Service Disruption"): `Investigating`, `Identified`,
//! `Monitoring` or `Resolved`. AWS leads each title with its dashboard
//! label: "Service is operating normally:" is its resolved state, and
//! "Service disruption:", "Service impact:" and "Service degradation:" mark
//! an event it holds open, read as `Identified` (the provider has publicly
//! stated it, as for Google Cloud). Every other item is `Unknown`; nothing is
//! inferred from the body text, so an incident is never taken as resolved
//! from wording such as "fully restored" or from its absence. The feed
//! states no components, regions, impact rating or cause.

use std::collections::HashMap;

use station_contracts::observation::{IncidentState, Outage, Payload};
use time::{Duration, OffsetDateTime};

use super::syndication::{Item, read_feed};
use super::{NAME_MAX, TITLE_MAX, https_url, provider_id};
use crate::canonical::sha256_hex;
use crate::sanitize::{clean_required, strip_markup};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

/// Longest provider incident id kept as published (the contract allows 128).
const INCIDENT_ID_MAX: usize = 64;

/// AWS's dashboard label for a resolved event, which leads the title of
/// its closing statement ("Service is operating normally: [RESOLVED] ...").
const AWS_RESOLVED_LABEL: &str = "service is operating normally:";

/// AWS's dashboard labels for an event it holds open, as they lead the
/// titles of its statements while the event lasts.
const AWS_OPEN_LABELS: [&str; 3] = [
    "service disruption:",
    "service impact:",
    "service degradation:",
];

/// Whether the title starts with `label`, ignoring ASCII case.
fn led_by(title: &str, label: &str) -> bool {
    title
        .get(..label.len())
        .is_some_and(|t| t.eq_ignore_ascii_case(label))
}

/// The state the provider wrote as the first word of the title, if any.
fn title_state(title: &str) -> IncidentState {
    if led_by(title, AWS_RESOLVED_LABEL) {
        return IncidentState::Resolved;
    }
    if AWS_OPEN_LABELS.iter().any(|l| led_by(title, l)) {
        return IncidentState::Identified;
    }
    let first = title
        .split(|c: char| c.is_whitespace() || matches!(c, ':' | '-'))
        .find(|w| !w.is_empty())
        .unwrap_or("");
    match first.to_ascii_lowercase().as_str() {
        "investigating" => IncidentState::Investigating,
        "identified" => IncidentState::Identified,
        "monitoring" => IncidentState::Monitoring,
        "resolved" => IncidentState::Resolved,
        _ => IncidentState::Unknown,
    }
}

/// The provider's incident id from `…/incident/<id>` or `…#incident/<id>`;
/// otherwise the item's own identifier, hashed when it is not a plain id.
fn incident_key(item: &Item) -> Result<String, ParseError> {
    let from_path = [item.link.as_deref(), item.id.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|s| {
            let (_, rest) = s.split_once("incident/")?;
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                .collect();
            (!id.is_empty() && id.len() <= INCIDENT_ID_MAX).then_some(id)
        });
    if let Some(id) = from_path.or_else(|| item.id.as_deref().and_then(aws_service_key)) {
        return Ok(id);
    }
    let raw = item
        .id
        .as_deref()
        .or(item.link.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ParseError::new("invalid_field", "item has neither an identifier nor a link")
        })?;
    Ok(provider_id(raw, INCIDENT_ID_MAX, "item id")
        .unwrap_or_else(|_| format!("sha256:{}", &sha256_hex(raw.as_bytes())[..32])))
}

/// AWS's item guid, `https://status.aws.amazon.com/#<service>-<region>_<unix>`,
/// names the statement's time; its service and region name the event.
fn aws_service_key(guid: &str) -> Option<String> {
    let fragment = guid.strip_prefix("https://status.aws.amazon.com/#")?;
    let (service, time) = fragment.rsplit_once('_')?;
    let plain = !service.is_empty()
        && service.len() <= INCIDENT_ID_MAX
        && service
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    (plain && !time.is_empty() && time.chars().all(|c| c.is_ascii_digit()))
        .then(|| service.to_string())
}

/// When the provider made the statement: its update time, else its
/// publication time.
fn statement_time(item: &Item) -> Option<OffsetDateTime> {
    [item.updated.as_deref(), item.published.as_deref()]
        .into_iter()
        .flatten()
        .find_map(timefmt::parse)
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let feed = read_feed(body, limits)?;
    let provider = clean_required(
        &strip_markup(feed.title.as_deref().unwrap_or("")),
        NAME_MAX,
        "feed title",
    )?;
    let retrieved = timefmt::parse(&receipt.retrieved_at)
        .ok_or_else(|| ParseError::new("bad_receipt", "retrieved_at"))?;
    let cutoff = retrieved - Duration::days(limits.recent_days);

    // Incident id -> (statement time, item); the first of equal times wins,
    // which is the feed's own newest-first order.
    let mut newest: HashMap<String, (OffsetDateTime, &Item)> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for item in &feed.items {
        let key = incident_key(item)?;
        let at = statement_time(item).ok_or_else(|| {
            ParseError::new("invalid_field", format!("incident {key}: item has no date"))
        })?;
        match newest.get(&key) {
            Some((held, _)) if *held >= at => {}
            Some(_) => {
                newest.insert(key, (at, item));
            }
            None => {
                order.push(key.clone());
                newest.insert(key, (at, item));
            }
        }
    }
    if order.len() > limits.incidents_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} incidents", order.len()),
        ));
    }

    let mut out = Vec::new();
    for key in order {
        let Some(&(at, item)) = newest.get(&key) else {
            continue;
        };
        if at < cutoff {
            continue;
        }
        let title = clean_required(
            &strip_markup(item.title.as_deref().unwrap_or("")),
            TITLE_MAX,
            "item title",
        )?;
        let update_at = timefmt::format_utc(at);
        let payload = Outage {
            incident_id: key.clone(),
            provider: provider.clone(),
            state: title_state(&title),
            title,
            components: Vec::new(),
            region_ids: Vec::new(),
            observed_impact: None,
            cause: None,
            url: item.link.as_deref().and_then(https_url),
            update_at: update_at.clone(),
        };
        let mut d = Draft::new(key, update_at.clone(), Payload::Outage(payload));
        d.published_at = timefmt::normalize_opt(item.published.as_deref());
        d.observed_at = Some(update_at);
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}
