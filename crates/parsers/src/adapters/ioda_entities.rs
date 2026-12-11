//! IODA's entity query for the countries a network is related to
//! (`ioda_entities`), `GET /v2/entities/query?entityType=country&
//! relatedTo=asn/<n>`, the `ioda_asn` source's lookup.
//!
//! Checked against the API's embedded OpenAPI description ("relatedTo:
//! Find entities related to another entity. Format:
//! entityType[/entityCode]"; its example lists "all ASes operate in New
//! Zealand") and live responses of 2026-12-11. The envelope is `{type:
//! "entities.lookup", metadata, requestParameters{relatedTo, entityType,
//! ...}, error, perf, data, copyright}`; each item is `{code, name, type,
//! subnames, attrs{fqid}}`, the fqid naming IODA's geolocation
//! (`geo.netacuity.AF.TN`). The answer is one `NetworkCountries` line: the
//! AS number IODA echoes, and the countries it relates the network to,
//! sorted by code so the same answer is the same line. An empty `data` is
//! IODA's answer that it relates the network to no country (an unknown
//! AS number answers so), carried as such.

use serde::Deserialize;
use station_contracts::lookups::{NETWORK_COUNTRIES_VERSION, NetworkCountries};
use station_contracts::publication::NetworkCountry;

use super::{NAME_MAX, json};
use crate::sanitize::clean;
use crate::{Output, ParseError, Receipt, Sink};

const LOOKUP_TYPE: &str = "entities.lookup";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    request_parameters: Parameters,
    #[serde(default)]
    error: Option<serde_json::Value>,
    data: Option<Vec<Entity>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parameters {
    related_to: String,
    entity_type: String,
}

#[derive(Deserialize)]
struct Entity {
    code: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

pub fn parse(body: &[u8], receipt: &Receipt, sink: &mut Sink<'_>) -> Result<(), ParseError> {
    let envelope: Envelope = json(body)?;
    if envelope.kind != LOOKUP_TYPE {
        return Err(ParseError::malformed("not an entities.lookup response"));
    }
    if envelope.error.as_ref().is_some_and(|e| !e.is_null()) {
        return Err(ParseError::malformed("provider reported an error"));
    }
    if envelope.request_parameters.entity_type != "country" {
        return Err(ParseError::new(
            "invalid_field",
            "lookup is not for countries",
        ));
    }
    let asn = envelope
        .request_parameters
        .related_to
        .strip_prefix("asn/")
        .filter(|n| station_contracts::lookups::is_asn(n))
        .ok_or_else(|| ParseError::new("invalid_field", "relatedTo is not a network"))?;
    let data = envelope
        .data
        .ok_or_else(|| ParseError::malformed("no data array"))?;
    let mut countries = Vec::with_capacity(data.len());
    for entity in &data {
        if entity.kind != "country" {
            return Err(ParseError::new("invalid_field", "entity is not a country"));
        }
        countries.push(NetworkCountry {
            code: entity.code.clone(),
            name: clean(&entity.name, NAME_MAX)?,
        });
    }
    countries.sort_by(|a, b| a.code.cmp(&b.code));
    let line = NetworkCountries {
        network_countries_version: NETWORK_COUNTRIES_VERSION,
        source_id: receipt.source_id.clone(),
        asn: asn.to_string(),
        countries,
        received_at: receipt.retrieved_at.clone(),
    };
    if !line.valid() {
        return Err(ParseError::new(
            "invalid_field",
            format!("AS{asn}: countries are not distinct named alpha-2 codes"),
        ));
    }
    sink(Output::NetworkCountries(line))
}
