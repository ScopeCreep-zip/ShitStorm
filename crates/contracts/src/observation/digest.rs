//! Canonical JSON and the observation content id (02 "Polling and
//! persistence": SHA-256 over the canonical validated record, sorted keys,
//! UTF-8, no non-finite numbers; `received_at` is not part of the content
//! identity).
//!
//! The record hashed is the envelope without `schema_version`, `revision`,
//! `received_at` and `digest`: source, record id, kind, the four provider
//! times and the payload. This is the design's reference identity
//! (`tools/reference.py`), so the same provider statement fetched twice has
//! one id.

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::Observation;

/// Envelope fields outside the content identity.
const NOT_CONTENT: [&str; 4] = ["schema_version", "revision", "received_at", "digest"];

/// Object keys sorted by byte order, no insignificant whitespace, strings
/// and numbers as `serde_json` writes them. `serde_json` cannot hold a
/// non-finite number, so none can appear.
#[must_use]
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn write(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String((*key).clone()).to_string());
                out.push(':');
                write(&map[key.as_str()], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    lower_hex(&Sha256::digest(bytes))
}

/// `bytes` as lower-case hexadecimal, two digits a byte. sha2 0.11 digests
/// no longer format themselves with `{:x}`.
#[must_use]
pub fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// The content id of `obs`, whatever its `digest` field holds.
///
/// # Errors
/// When the observation does not serialize to a JSON object (a non-finite
/// number in the payload).
pub fn content_digest(obs: &Observation) -> Result<String, serde_json::Error> {
    let mut value = serde_json::to_value(obs)?;
    if let Value::Object(map) = &mut value {
        for key in NOT_CONTENT {
            map.remove(key);
        }
    }
    Ok(sha256_hex(canonical_json(&value).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observation::{Media, OBSERVATION_SCHEMA_VERSION, Payload};

    #[test]
    fn keys_are_sorted_and_whitespace_free() {
        let v: Value =
            serde_json::from_str(r#"{ "b": [1, {"z": null, "a": "x\"y"}], "a": 1.5 }"#).unwrap();
        assert_eq!(
            canonical_json(&v),
            r#"{"a":1.5,"b":[1,{"a":"x\"y","z":null}]}"#
        );
    }

    #[test]
    fn content_id_covers_the_record_but_not_receipt_or_revision() {
        let mut o = Observation {
            schema_version: OBSERVATION_SCHEMA_VERSION,
            source_id: "gdelt".into(),
            record_id: "q".into(),
            revision: "r1".into(),
            received_at: "2026-12-08T00:20:00Z".into(),
            event_at: None,
            published_at: None,
            observed_at: Some("2026-12-08T00:15:00Z".into()),
            effective_date: None,
            digest: String::new(),
            payload: Payload::Media(Media {
                query_id: "q".into(),
                start: "2026-12-08T00:00:00Z".into(),
                end: "2026-12-08T00:15:00Z".into(),
                matched: 3,
                total: 100,
                index: "gdelt-doc".into(),
            }),
        };
        let expected = sha256_hex(
            concat!(
                r#"{"effective_date":null,"event_at":null,"kind":"media","#,
                r#""observed_at":"2026-12-08T00:15:00Z","payload":{"end":"2026-12-08T00:15:00Z","#,
                r#""index":"gdelt-doc","matched":3,"query_id":"q","start":"2026-12-08T00:00:00Z","#,
                r#""total":100},"published_at":null,"record_id":"q","source_id":"gdelt"}"#
            )
            .as_bytes(),
        );
        let first = content_digest(&o).unwrap();
        assert_eq!(first, expected);
        o.received_at = "2026-12-09T00:00:00Z".into();
        o.revision = "r2".into();
        o.digest = first.clone();
        assert_eq!(content_digest(&o).unwrap(), first);
        o.observed_at = None;
        assert_ne!(content_digest(&o).unwrap(), first);
    }
}
