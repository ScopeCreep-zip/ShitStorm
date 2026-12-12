//! IODA outage summaries (`ioda`), `GET /v2/outages/summary` with
//! `entityType=country` or `entityType=asn` over the window the broker
//! sends as `from` and `until` (registry `time_window`).
//!
//! Checked against the API's embedded OpenAPI description and a live
//! response of 2026-12-10. The envelope is `{type, metadata,
//! requestParameters, error, perf, data, copyright}`; each summary item is
//! `{scores, event_cnt, entity{code, name, type, ...}}`. IODA aggregates
//! the outage events it detected for the entity in the window: `overall`
//! is the sum of the merged events' scores and each `<datasource>.<method>`
//! key is that datasource's score.
//!
//! One `outage` observation per country or network whose drop more than one IODA
//! datasource saw at once. IODA documents that overlapping events from
//! different sources are merged and the merged event scores the product of
//! theirs, while `overall` sums the merged events; without an overlap
//! `overall` equals the sum of the datasource scores. So `overall` above
//! that sum means at least two independent datasources (BGP, active
//! probing, telescope) saw the same drop; a drop one datasource alone saw
//! is not stored (docs/08 "Measured outage sources"). The entity code
//! (alpha-2, or `AS<n>` for a network) is the single `region_ids` entry
//! and its IODA name the title. One body holds one entity type.
//! `observed_impact` states IODA's own figures verbatim with the window
//! they cover; no severity or level is derived from them, because IODA's
//! scores are unbounded magnitudes that are not comparable across
//! countries. The
//! summary states neither when an outage began nor whether it has ended,
//! so `event_at` is null and the state is `unknown`. `update_at` is the
//! window's end, the latest instant the summary covers.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use serde_json::Value;
use station_contracts::observation::{IncidentState, Outage, Payload};
use time::OffsetDateTime;

use super::{NAME_MAX, json};
use crate::sanitize::clean;
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const PROVIDER: &str = "IODA";
const SUMMARY_TYPE: &str = "outages.summary";
const SCORES_MAX: usize = 16;
const SCORE_KEY_MAX: usize = 64;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    request_parameters: Parameters,
    #[serde(default)]
    error: Option<Value>,
    data: Option<Vec<Summary>>,
}

#[derive(Deserialize)]
struct Parameters {
    from: Value,
    until: Value,
}

#[derive(Deserialize)]
struct Summary {
    scores: BTreeMap<String, Value>,
    event_cnt: u64,
    entity: Entity,
}

#[derive(Deserialize)]
struct Entity {
    code: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type")]
    kind: String,
}

/// IODA echoes the window as strings of Unix seconds.
fn epoch(v: &Value, what: &str) -> Result<OffsetDateTime, ParseError> {
    let seconds = match v {
        Value::String(s) => s.trim().parse::<i64>().ok(),
        Value::Number(n) => n.as_i64(),
        _ => None,
    };
    seconds
        .and_then(|s| OffsetDateTime::from_unix_timestamp(s).ok())
        .ok_or_else(|| ParseError::new("invalid_field", format!("requestParameters.{what}")))
}

fn score_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= SCORE_KEY_MAX
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Relative margin for "above the sum": without an overlap `overall` and
/// the datasource sum differ only by floating-point rounding.
const OVERLAP_MARGIN: f64 = 1e-9;

/// IODA's figures in its own terms (overall first, then each datasource
/// score, then the event count and the window), or `None` when no two
/// datasources' events overlapped.
fn statement(
    code: &str,
    scores: &BTreeMap<String, Value>,
    events: u64,
    window: (&str, &str),
) -> Result<Option<String>, ParseError> {
    let mut parts = Vec::new();
    let mut overall = None;
    let mut datasources = 0.0;
    for (key, value) in scores {
        let number = value
            .as_f64()
            .filter(|n| n.is_finite())
            .filter(|_| score_key(key))
            .ok_or_else(|| ParseError::new("invalid_field", format!("{code}: score {key}")))?;
        if key == "overall" {
            overall = Some(number);
        } else {
            datasources += number;
            parts.push(format!("{key} {number}"));
        }
    }
    let overall = overall
        .ok_or_else(|| ParseError::new("invalid_field", format!("{code}: no overall score")))?;
    if overall <= datasources * (1.0 + OVERLAP_MARGIN) {
        return Ok(None);
    }
    let noun = if events == 1 { "event" } else { "events" };
    parts.insert(0, format!("IODA overall score {overall}"));
    parts.push(format!("{events} outage {noun}"));
    parts.push(format!("window {} to {}", window.0, window.1));
    Ok(Some(parts.join("; ")))
}

/// The record id (`country:<alpha-2>`, `asn:<n>`) and region id (alpha-2,
/// `AS<n>`) of a summary entity; any other entity type is refused.
fn entity(kind: &str, code: &str) -> Result<(String, String), ParseError> {
    match kind {
        "country" if code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()) => {
            Ok((format!("country:{code}"), code.to_string()))
        }
        "asn"
            if (1..=10).contains(&code.len())
                && code.bytes().all(|b| b.is_ascii_digit())
                && !code.starts_with('0') =>
        {
            Ok((format!("asn:{code}"), format!("AS{code}")))
        }
        "country" | "asn" => Err(ParseError::new(
            "invalid_field",
            format!("{kind} code is not well formed"),
        )),
        _ => Err(ParseError::new(
            "invalid_field",
            "summary entity is not a country or a network",
        )),
    }
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let envelope: Envelope = json(body)?;
    if envelope.kind != SUMMARY_TYPE {
        return Err(ParseError::malformed("not an outages.summary response"));
    }
    if envelope.error.as_ref().is_some_and(|e| !e.is_null()) {
        return Err(ParseError::malformed("provider reported an error"));
    }
    let data = envelope
        .data
        .ok_or_else(|| ParseError::malformed("no data array"))?;
    if data.len() > limits.outages_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} summaries", data.len()),
        ));
    }
    let from = epoch(&envelope.request_parameters.from, "from")?;
    let until = epoch(&envelope.request_parameters.until, "until")?;
    if from >= until {
        return Err(ParseError::new("invalid_field", "window is empty"));
    }
    let (from, until) = (timefmt::format_utc(from), timefmt::format_utc(until));

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut kind: Option<&str> = None;
    for item in &data {
        if *kind.get_or_insert(item.entity.kind.as_str()) != item.entity.kind {
            return Err(ParseError::new(
                "invalid_field",
                "summary mixes entity types",
            ));
        }
        let (code, region) = entity(&item.entity.kind, &item.entity.code)?;
        if !seen.insert(code.clone()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{code} appears twice"),
            ));
        }
        if item.scores.len() > SCORES_MAX {
            return Err(ParseError::new(
                "invalid_field",
                format!("{code}: too many scores"),
            ));
        }
        let name = clean(item.entity.name.as_deref().unwrap_or(""), NAME_MAX)?;
        let Some(impact) = statement(&code, &item.scores, item.event_cnt, (&from, &until))? else {
            continue;
        };
        let payload = Outage {
            incident_id: code.clone(),
            provider: PROVIDER.to_string(),
            title: if name.is_empty() {
                region.clone()
            } else {
                name
            },
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec![region],
            observed_impact: Some(impact),
            cause: None,
            url: None,
            update_at: until.clone(),
        };
        let mut d = Draft::new(code, until.clone(), Payload::Outage(payload));
        d.observed_at = Some(until.clone());
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}
