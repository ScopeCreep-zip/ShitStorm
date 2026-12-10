//! Reading observations written before the v0.21 contract (schema version
//! 1). Stored rows keep their original body and digest; they are mapped to
//! the version 2 shape when loaded, so nothing already held is rewritten or
//! lost. Spool lines still in version 1 are mapped the same way and then
//! stored as version 2 records with their own content id.
//!
//! The mapping keeps every fact the version 2 contract has a field for. An
//! advisory or fix record's `withdrawn` flag has none; it is returned beside
//! the record as a local tombstone (the store keeps it in `withdrawals`), so
//! a withdrawn record never airs again after conversion. What else has no
//! field (SSVC points, a remediation category, the update history) stays in
//! the stored body and is not read. docs/08 "Newsroom notes" lists the
//! choices.

use serde_json::{Map, Value, json};
use station_contracts::observation::Observation;

/// The provider label the v1 Radar annotations implied; v1 records did not
/// carry it.
const RADAR_PROVIDER: &str = "Cloudflare Radar";
/// The index the v1 media records were counted in.
const GDELT_INDEX: &str = "gdelt-doc-2.0";

fn take(p: &mut Map<String, Value>, key: &str) -> Value {
    p.remove(key).unwrap_or(Value::Null)
}

fn field<'a>(p: &'a Map<String, Value>, key: &str) -> &'a Value {
    p.get(key).unwrap_or(&Value::Null)
}

fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}

/// The first of the given values that is a non-empty string.
fn first_time(candidates: &[&Value]) -> Option<String> {
    candidates.iter().find_map(|v| text(v)).map(str::to_string)
}

fn cve_list(v: Value) -> Value {
    match v {
        Value::Array(items) => Value::Array(items),
        _ => json!([]),
    }
}

/// What the payload mapping needs from the v1 envelope.
struct Envelope {
    source_id: String,
    revision: Value,
    received_at: Value,
    observed_at: Value,
}

/// A mapped payload: its v2 kind, body, and the provider update time it
/// moves into the envelope's `observed_at` (v1 kept it in the payload).
type Mapped = (&'static str, Value, Option<Value>);

fn kev(p: &mut Map<String, Value>, env: &Envelope) -> Mapped {
    let ransomware = if take(p, "known_ransomware_use") == Value::Bool(true) {
        "known"
    } else {
        "unknown"
    };
    // v1 carried the catalog version as the record's revision.
    let catalog = text(&env.revision).unwrap_or("unknown").to_string();
    let body = json!({
        "cve": take(p, "cve_id"),
        "catalog_version": catalog,
        "date_added": take(p, "date_added"),
        "vendor": take(p, "vendor_project"),
        "product": take(p, "product"),
        "name": take(p, "vulnerability_name"),
        "required_action": take(p, "required_action"),
        "due_date": take(p, "due_date"),
        "ransomware_use": ransomware,
    });
    ("kev", body, None)
}

fn epss(p: &mut Map<String, Value>) -> Mapped {
    let body = json!({
        "cve": take(p, "cve_id"),
        "probability": take(p, "probability"),
        "percentile": take(p, "percentile"),
        "score_date": take(p, "score_date"),
        "model_version": take(p, "model_version"),
    });
    ("epss", body, None)
}

fn affected_entry(vendor: &Value, product: &Value, fixed_version: &Value) -> Value {
    json!({
        "ecosystem": null, "vendor": vendor, "product": product,
        "version_text": null, "status": "unknown", "fixed_version": fixed_version,
    })
}

fn vulnerability(p: &mut Map<String, Value>) -> Mapped {
    let affected: Vec<Value> = match take(p, "affected") {
        Value::Array(items) => items
            .into_iter()
            .map(|a| affected_entry(&a["vendor"], &a["product"], &Value::Null))
            .collect(),
        _ => Vec::new(),
    };
    let severity: Vec<Value> = match take(p, "cvss") {
        Value::Object(mut c) => {
            let version = text(field(&c, "version")).unwrap_or_default().to_string();
            vec![json!({
                "system": format!("CVSS {version}"),
                "score": take(&mut c, "base_score"),
                "vector": take(&mut c, "vector"),
                "assessor": take(&mut c, "issuer"),
            })]
        }
        _ => Vec::new(),
    };
    // v1 left `state` out for a published record.
    let state = match take(p, "state") {
        Value::String(s) => s,
        _ => "published".into(),
    };
    let body = json!({
        "id": take(p, "cve_id"), "aliases": [], "state": state,
        "description": take(p, "title"), "affected": affected,
        "severity": severity, "references": [],
    });
    ("vulnerability", body, None)
}

fn vendor(p: &mut Map<String, Value>) -> Mapped {
    let advisory_id = take(p, "advisory_id");
    let entry = affected_entry(
        &take(p, "vendor"),
        &take(p, "product"),
        &take(p, "fixed_version"),
    );
    let body = json!({
        "advisory_id": advisory_id.clone(), "title": advisory_id, "affected": [entry],
        "cves": cve_list(take(p, "cve_ids")), "guidance": null, "url": null,
    });
    ("vendor", body, None)
}

fn service_status(p: &mut Map<String, Value>, env: &Envelope) -> Result<Mapped, String> {
    // The latest provider time the v1 record held, else when the station
    // saw it.
    let update_at = first_time(&[
        field(p, "updated_at"),
        field(p, "resolved_at"),
        field(p, "started_at"),
        &env.observed_at,
        &env.received_at,
    ])
    .ok_or_else(|| "service status has no time".to_string())?;
    // v1 status records named no provider; the registry source stands in.
    // The provider's rating carries over as the adapter now maps it.
    let rating = take(p, "impact");
    let rating = match rating.as_str() {
        Some("minor" | "major" | "critical") => rating,
        _ => Value::Null,
    };
    let body = json!({
        "incident_id": take(p, "incident_id"), "provider": env.source_id,
        "title": take(p, "name"), "state": take(p, "status"),
        "components": take(p, "components"), "region_ids": [],
        "observed_impact": rating, "cause": null, "url": null, "update_at": update_at,
    });
    Ok(("outage", body, None))
}

fn outage(p: &mut Map<String, Value>, env: &Envelope) -> Result<Mapped, String> {
    let ended = take(p, "ended_at");
    let update_at = first_time(&[&ended, field(p, "started_at"), &env.received_at])
        .ok_or_else(|| "outage has no time".to_string())?;
    let state = if text(&ended).is_some() {
        "resolved"
    } else {
        "unknown"
    };
    let body = json!({
        "incident_id": take(p, "event_id"), "provider": RADAR_PROVIDER,
        "title": take(p, "entity_name"), "state": state, "components": [],
        "region_ids": [take(p, "entity_code")], "observed_impact": take(p, "scope"),
        "cause": take(p, "cause"), "url": null, "update_at": update_at,
    });
    Ok(("outage", body, None))
}

fn advisory(p: &mut Map<String, Value>) -> Mapped {
    let updated = take(p, "updated_at");
    let body = json!({
        "advisory_id": take(p, "advisory_id"), "title": take(p, "title"),
        "cves": cve_list(take(p, "cve_ids")), "excerpt": take(p, "summary"),
        "url": take(p, "url"), "guidance": null,
    });
    ("advisory", body, Some(updated))
}

fn news(p: &mut Map<String, Value>) -> Mapped {
    let updated = take(p, "updated_at");
    let body = json!({
        "native_id": take(p, "guid"), "title": take(p, "title"),
        "excerpt": take(p, "summary"), "url": take(p, "url"),
        "cves": cve_list(take(p, "cve_ids")), "content_class": "unknown",
    });
    ("news", body, Some(updated))
}

fn media(p: &mut Map<String, Value>) -> Mapped {
    let body = json!({
        "query_id": take(p, "query_id"), "start": take(p, "interval_start"),
        "end": take(p, "interval_end"), "matched": take(p, "matched"),
        "total": take(p, "total"), "index": GDELT_INDEX,
    });
    ("media", body, None)
}

/// Map a version 1 envelope to version 2. `Err` names what could not be
/// mapped.
pub fn upgrade(mut v: Value) -> Result<Observation, String> {
    let obj = v
        .as_object_mut()
        .ok_or_else(|| "observation is not an object".to_string())?;
    let kind = obj
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| "observation has no kind".to_string())?
        .to_string();
    let Some(Value::Object(mut payload)) = obj.remove("payload") else {
        return Err("payload is not an object".into());
    };
    let env = Envelope {
        source_id: text(field(obj, "source_id"))
            .unwrap_or_default()
            .to_string(),
        revision: field(obj, "revision").clone(),
        received_at: field(obj, "received_at").clone(),
        observed_at: field(obj, "observed_at").clone(),
    };
    let p = &mut payload;
    let (kind, body, updated) = match kind.as_str() {
        "kev" => kev(p, &env),
        "epss" => epss(p),
        "vulnerability" => vulnerability(p),
        "vendor" => vendor(p),
        "service_status" => service_status(p, &env)?,
        "outage" => outage(p, &env)?,
        "advisory" => advisory(p),
        "news" => news(p),
        "media" => media(p),
        other => return Err(format!("unknown v1 kind {other:?}")),
    };
    if let Some(updated) = updated
        && env.observed_at.is_null()
    {
        obj.insert("observed_at".into(), updated);
    }
    obj.insert("kind".into(), Value::String(kind.into()));
    obj.insert("payload".into(), body);
    obj.insert("schema_version".into(), json!(2));
    serde_json::from_value(v).map_err(|e| format!("v1 record does not map to v2: {e}"))
}

/// A stored or spooled observation, read in either schema version.
#[derive(Debug)]
pub struct Parsed {
    pub obs: Observation,
    /// Read through the version 1 mapping.
    pub legacy: bool,
    /// The version 1 record was marked withdrawn by its issuer.
    pub withdrawn: bool,
}

/// Parse a stored or spooled observation of either schema version.
pub fn parse(text: &str) -> Result<Parsed, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if v.get("schema_version").and_then(Value::as_u64) == Some(1) {
        let withdrawn = v.pointer("/payload/withdrawn") == Some(&Value::Bool(true));
        return upgrade(v).map(|obs| Parsed {
            obs,
            legacy: true,
            withdrawn,
        });
    }
    serde_json::from_value(v)
        .map(|obs| Parsed {
            obs,
            legacy: false,
            withdrawn: false,
        })
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::observation::{self, IncidentState, Payload, RansomwareUse};

    fn envelope(kind: &str, payload: &Value) -> String {
        json!({
            "schema_version": 1, "source_id": "src", "record_id": "r1", "revision": "2026.12.09",
            "received_at": "2026-12-09T18:00:00Z", "event_at": null, "published_at": null,
            "observed_at": null, "effective_date": null, "digest": "a".repeat(64),
            "kind": kind, "payload": payload,
        })
        .to_string()
    }

    #[test]
    fn v1_kev_and_status_rows_read_as_v2() {
        let Parsed { obs: o, legacy, .. } = parse(&envelope(
            "kev",
            &json!({"cve_id": "CVE-2026-0001", "vendor_project": "V", "product": "P",
                   "vulnerability_name": "N", "date_added": "2026-12-09", "due_date": null,
                   "required_action": "Patch", "known_ransomware_use": true}),
        ))
        .unwrap();
        assert!(legacy);
        let Payload::Kev(k) = &o.payload else {
            panic!("kind")
        };
        assert_eq!(
            (k.cve.as_str(), k.catalog_version.as_str(), k.ransomware_use),
            ("CVE-2026-0001", "2026.12.09", RansomwareUse::Known)
        );
        // The stored digest is kept: it identifies the stored row.
        assert_eq!(o.digest, "a".repeat(64));

        let o = parse(&envelope(
            "service_status",
            &json!({"incident_id": "i1", "name": "API errors", "status": "monitoring",
                   "impact": "major", "components": ["API"], "started_at": "2026-12-09T16:00:00Z",
                   "updated_at": null, "resolved_at": null,
                   "updates": [{"update_id": "u1", "status": "investigating", "at": null}]}),
        ))
        .unwrap()
        .obs;
        let Payload::Outage(s) = &o.payload else {
            panic!("kind")
        };
        assert_eq!(s.state, IncidentState::Monitoring);
        assert_eq!(s.update_at, "2026-12-09T16:00:00Z");
        assert_eq!(s.provider, "src");
        assert_eq!(s.observed_impact.as_deref(), Some("major"));
    }

    #[test]
    fn every_other_v1_kind_maps_to_a_valid_v2_shape() {
        let rows = [
            (
                "epss",
                json!({"cve_id": "CVE-2026-0001", "probability": 0.1, "percentile": 0.5,
                            "score_date": "2026-12-09", "model_version": "v4"}),
            ),
            (
                "vulnerability",
                json!({"cve_id": "CVE-2026-0001", "title": null, "ssvc": null,
                "cvss": {"version": "3.1", "base_score": 9.8, "vector": "AV:N", "issuer": "cna"},
                "affected": [{"vendor": "V", "product": "P"}], "state": "rejected"}),
            ),
            (
                "vendor",
                json!({"vendor": "npm", "product": "pkg", "advisory_id": "GHSA-x",
                "cve_ids": ["CVE-2026-0001"], "fixed_version": "1.0.1",
                "remediation": "vendor_fix", "withdrawn": true}),
            ),
            (
                "outage",
                json!({"event_id": "1201", "entity_type": "country", "entity_code": "IQ",
                "entity_name": "Iraq", "scope": "nationwide", "cause": null,
                "started_at": "2026-12-09T04:00:00Z", "ended_at": null}),
            ),
            (
                "advisory",
                json!({"advisory_id": "A-1", "title": "T", "url": null,
                "cve_ids": [], "updated_at": "2026-12-09T10:00:00Z", "withdrawn": true}),
            ),
            (
                "news",
                json!({"guid": "g", "title": "T", "url": null, "cve_ids": []}),
            ),
            (
                "media",
                json!({"query_id": "q", "interval_start": "2026-12-09T10:00:00Z",
                "interval_end": "2026-12-09T10:15:00Z", "matched": 1, "total": 2}),
            ),
        ];
        for (kind, payload) in rows {
            let parsed = parse(&envelope(kind, &payload)).unwrap_or_else(|e| panic!("{kind}: {e}"));
            assert!(parsed.legacy, "{kind}");
            // The withdrawn v1 vendor and advisory rows keep their tombstone.
            assert_eq!(
                parsed.withdrawn,
                payload.get("withdrawn") == Some(&Value::Bool(true)),
                "{kind}"
            );
            let o = parsed.obs;
            // Apart from the stored digest, the mapped record meets every
            // v2 limit.
            let mut sealed = o.clone();
            sealed.digest = observation::content_digest(&o).unwrap();
            observation::validate(&sealed).unwrap_or_else(|e| panic!("{kind}: {e}"));
        }
        let o = parse(&envelope(
            "advisory",
            &json!({"advisory_id": "A-1", "title": "T",
            "url": null, "cve_ids": [], "updated_at": "2026-12-09T10:00:00Z"}),
        ))
        .unwrap()
        .obs;
        assert_eq!(o.observed_at.as_deref(), Some("2026-12-09T10:00:00Z"));
    }

    #[test]
    fn v2_rows_pass_through_and_unknown_v1_kinds_are_errors() {
        let v2 =
            envelope("media", &json!({})).replace("\"schema_version\":1", "\"schema_version\":2");
        assert!(parse(&v2).is_err()); // a malformed v2 body is not mapped
        assert!(parse(&envelope("weather", &json!({}))).is_err());
    }
}
