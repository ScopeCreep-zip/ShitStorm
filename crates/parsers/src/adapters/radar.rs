//! Cloudflare Radar outage annotations (`radar_outages`),
//! `GET /client/v4/radar/annotations/outages`.
//!
//! Written from the published API reference; no authenticated response was
//! available to check against. One `Outage` per annotation and affected
//! entity: each ASN for `NETWORK` outages, otherwise each location. Scope and
//! cause are the provider's enumerations in lowercase; unknown values and the
//! provider's own `UNKNOWN` become `None`. Nothing is inferred.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;
use station_contracts::observation::{Outage, Payload};

use super::{NAME_MAX, json, provider_id};
use crate::sanitize::clean;
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const ENTITIES_MAX: usize = 32;

const TYPES: &[&str] = &["NATIONWIDE", "REGIONAL", "NETWORK", "PLATFORM"];
const CAUSES: &[&str] = &[
    "BLOCKING",
    "CABLE_CUT",
    "CYBERATTACK",
    "DNS",
    "FIRE",
    "GOVERNMENT_DIRECTED",
    "MAINTENANCE",
    "MECHANICAL",
    "MILITARY_ACTION",
    "MISCONFIGURATION",
    "NATURAL_DISASTER",
    "NETWORK_PROBLEM",
    "POWER_OUTAGE",
    "SOFTWARE",
    "TECHNICAL_PROBLEM",
    "WEATHER",
];

#[derive(Deserialize)]
struct Envelope {
    success: bool,
    result: Option<ResultBody>,
}

#[derive(Deserialize)]
struct ResultBody {
    annotations: Vec<Annotation>,
}

#[derive(Deserialize)]
struct Annotation {
    id: Value,
    #[serde(default, rename = "startDate")]
    start_date: Option<String>,
    #[serde(default, rename = "endDate")]
    end_date: Option<String>,
    #[serde(default)]
    asns: Option<Vec<u64>>,
    #[serde(default, rename = "asnsDetails")]
    asns_details: Option<Vec<AsnDetail>>,
    #[serde(default)]
    locations: Option<Vec<String>>,
    #[serde(default, rename = "locationsDetails")]
    locations_details: Option<Vec<LocationDetail>>,
    #[serde(default)]
    outage: Option<OutageInfo>,
}

#[derive(Deserialize)]
struct AsnDetail {
    asn: Value,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct LocationDetail {
    code: String,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct OutageInfo {
    #[serde(default, rename = "outageCause")]
    cause: Option<String>,
    #[serde(default, rename = "outageType")]
    kind: Option<String>,
}

fn id_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => n.as_u64().map(|n| n.to_string()),
        _ => None,
    }
}

fn enumerated(value: Option<&str>, known: &[&str]) -> Option<String> {
    value
        .filter(|v| known.contains(v))
        .map(str::to_ascii_lowercase)
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let envelope: Envelope = json(body)?;
    if !envelope.success {
        return Err(ParseError::malformed("provider reported success=false"));
    }
    let annotations = envelope
        .result
        .ok_or_else(|| ParseError::malformed("no result object"))?
        .annotations;
    if annotations.len() > limits.outages_max {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} annotations", annotations.len()),
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for a in &annotations {
        let id = id_text(&a.id).ok_or_else(|| ParseError::new("invalid_field", "annotation id"))?;
        let id = provider_id(&id, 64, "annotation id")?;
        if !seen.insert(id.clone()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("annotation {id} appears twice"),
            ));
        }
        let kind = a.outage.as_ref().and_then(|o| o.kind.as_deref());
        let scope = enumerated(kind, TYPES);
        let cause = enumerated(a.outage.as_ref().and_then(|o| o.cause.as_deref()), CAUSES);
        let started_at = timefmt::normalize_opt(a.start_date.as_deref());
        let ended_at = timefmt::normalize_opt(a.end_date.as_deref());
        if a.end_date.as_deref().is_some_and(|e| !e.trim().is_empty()) && ended_at.is_none() {
            return Err(ParseError::new(
                "invalid_field",
                format!("annotation {id}: endDate is not a timestamp"),
            ));
        }

        // (entity_type, entity_code, entity_name)
        let mut entities: Vec<(&str, String, String)> = Vec::new();
        if kind == Some("NETWORK") {
            for asn in a.asns.iter().flatten().take(ENTITIES_MAX) {
                if *asn == 0 || *asn > u64::from(u32::MAX) {
                    return Err(ParseError::new(
                        "invalid_field",
                        format!("annotation {id}: ASN out of range"),
                    ));
                }
                let name = a
                    .asns_details
                    .iter()
                    .flatten()
                    .find(|d| id_text(&d.asn).as_deref() == Some(asn.to_string().as_str()))
                    .and_then(|d| d.name.as_deref())
                    .unwrap_or("");
                entities.push(("network", format!("AS{asn}"), clean(name, NAME_MAX)?));
            }
        } else {
            let entity_type = if kind == Some("NATIONWIDE") {
                "country"
            } else {
                "region"
            };
            for code in a.locations.iter().flatten().take(ENTITIES_MAX) {
                if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
                    return Err(ParseError::new(
                        "invalid_field",
                        format!("annotation {id}: location is not a two-letter code"),
                    ));
                }
                let name = a
                    .locations_details
                    .iter()
                    .flatten()
                    .find(|d| &d.code == code)
                    .and_then(|d| d.name.as_deref())
                    .unwrap_or("");
                entities.push((entity_type, code.clone(), clean(name, NAME_MAX)?));
            }
        }
        // An annotation naming no network or location cannot be expressed as
        // an Outage and is left out.
        let mut codes = HashSet::new();
        for (entity_type, code, name) in entities {
            if !codes.insert(code.clone()) {
                continue;
            }
            let payload = Outage {
                event_id: id.clone(),
                entity_type: entity_type.to_string(),
                entity_name: if name.is_empty() { code.clone() } else { name },
                entity_code: code.clone(),
                scope: scope.clone(),
                cause: cause.clone(),
                started_at: started_at.clone(),
                ended_at: ended_at.clone(),
                coverage: None,
                units: None,
            };
            let revision = ended_at
                .clone()
                .map_or_else(|| "open".to_string(), |e| format!("ended:{e}"));
            let mut d = Draft::new(format!("{id}:{code}"), revision, Payload::Outage(payload));
            d.event_at.clone_from(&started_at);
            out.push(d.finish(receipt)?);
        }
    }
    for o in out {
        sink(o)?;
    }
    Ok(())
}
