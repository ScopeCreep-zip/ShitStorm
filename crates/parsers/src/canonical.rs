//! Canonical JSON and the observation digest.
//!
//! Canonical form: object keys sorted by byte order, no insignificant
//! whitespace, strings and numbers as `serde_json` writes them. The digest is
//! the lowercase hex SHA-256 of the canonical form of the observation's
//! `payload` object (the value beside `kind`, not the envelope).

use serde_json::Value;
use sha2::{Digest, Sha256};
use station_contracts::observation::Payload;

use crate::ParseError;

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
    let digest = Sha256::digest(bytes);
    format!("{digest:x}")
}

pub fn payload_digest(payload: &Payload) -> Result<String, ParseError> {
    let tagged = serde_json::to_value(payload)
        .map_err(|e| ParseError::new("invalid_field", format!("payload not serialisable: {e}")))?;
    let inner = tagged
        .get("payload")
        .ok_or_else(|| ParseError::new("invalid_field", "payload object missing"))?;
    Ok(sha256_hex(canonical_json(inner).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn digest_is_stable_and_covers_only_the_payload() {
        use station_contracts::observation::Media;
        let p = Payload::Media(Media {
            query_id: "q".into(),
            interval_start: "2026-12-08T00:00:00Z".into(),
            interval_end: "2026-12-08T00:15:00Z".into(),
            matched: 3,
            total: 100,
        });
        let expected = sha256_hex(
            br#"{"interval_end":"2026-12-08T00:15:00Z","interval_start":"2026-12-08T00:00:00Z","matched":3,"query_id":"q","total":100}"#,
        );
        assert_eq!(payload_digest(&p).unwrap(), expected);
    }
}
