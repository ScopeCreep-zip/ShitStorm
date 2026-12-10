//! Validation against `intelligence/publication-provenance.schema.json`.
//!
//! A small interpreter for the JSON Schema 2020-12 keywords that schema uses.
//! Any keyword it does not implement is an error, so a schema revision that
//! needs more cannot pass silently. `pattern` is supported only as an
//! anchored literal prefix (`^https://`), the only form the schema uses.

use serde_json::{Map, Value};

use crate::timeutil::{parse_date, parse_rfc3339};

/// The schema the export is built against. It ships with the binary from the
/// repository's `intelligence/` directory.
pub const PROVENANCE_SCHEMA: &str =
    include_str!("../../../../intelligence/publication-provenance.schema.json");

/// Annotation keywords with no effect on validity.
const ANNOTATIONS: &[&str] = &["$schema", "title", "description"];

fn type_matches(name: &str, v: &Value) -> Result<bool, String> {
    Ok(match name {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "number" => v.is_number(),
        "integer" => v.as_i64().is_some() || v.as_u64().is_some(),
        other => return Err(format!("unsupported type {other:?}")),
    })
}

fn length(v: &Value) -> Option<usize> {
    v.as_str().map(|s| s.chars().count())
}

fn bound(schema: &Value) -> Result<usize, String> {
    schema
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| "bound is not a non-negative integer".to_string())
}

/// Validate `v` against `schema`; the error names the JSON path.
pub fn validate(schema: &Value, v: &Value, path: &str) -> Result<(), String> {
    let Some(rules) = schema.as_object() else {
        return Err(format!("{path}: schema is not an object"));
    };
    for (keyword, arg) in rules {
        check(keyword, arg, rules, v, path)?;
    }
    Ok(())
}

fn fail(path: &str, why: impl std::fmt::Display) -> Result<(), String> {
    Err(format!("{path}: {why}"))
}

fn check(
    keyword: &str,
    arg: &Value,
    rules: &Map<String, Value>,
    v: &Value,
    path: &str,
) -> Result<(), String> {
    match keyword {
        k if ANNOTATIONS.contains(&k) => Ok(()),
        "type" => {
            let names: Vec<&str> = match arg {
                Value::String(s) => vec![s.as_str()],
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                _ => return fail(path, "type is not a string or list"),
            };
            for n in &names {
                if type_matches(n, v)? {
                    return Ok(());
                }
            }
            fail(path, format!("is not of type {names:?}"))
        }
        "const" => {
            if v == arg {
                Ok(())
            } else {
                fail(path, format!("must equal {arg}"))
            }
        }
        "enum" => match arg.as_array() {
            Some(list) if list.contains(v) => Ok(()),
            _ => fail(path, format!("is not one of {arg}")),
        },
        "minLength" => match length(v) {
            Some(n) if n < bound(arg)? => fail(path, "is too short"),
            _ => Ok(()),
        },
        "maxLength" => match length(v) {
            Some(n) if n > bound(arg)? => fail(path, "is too long"),
            _ => Ok(()),
        },
        "minimum" => match (v.as_f64(), arg.as_f64()) {
            (Some(x), Some(min)) if x < min => fail(path, format!("is below {min}")),
            (_, None) => fail(path, "minimum is not a number"),
            _ => Ok(()),
        },
        "pattern" => {
            let Some(prefix) = arg.as_str().and_then(|p| p.strip_prefix('^')) else {
                return fail(path, "unsupported pattern");
            };
            if prefix.chars().any(|c| "\\.*+?()[]{}|$".contains(c)) {
                return fail(path, format!("unsupported pattern {arg}"));
            }
            match v.as_str() {
                Some(s) if !s.starts_with(prefix) => fail(path, format!("does not match {arg}")),
                _ => Ok(()),
            }
        }
        "format" => match (arg.as_str(), v.as_str()) {
            (Some("date-time"), Some(s)) if parse_rfc3339(s).is_none() => {
                fail(path, "is not an RFC 3339 date-time")
            }
            (Some("date"), Some(s)) if parse_date(s).is_none() => fail(path, "is not a date"),
            (Some("date-time" | "date"), _) => Ok(()),
            _ => fail(path, format!("unsupported format {arg}")),
        },
        "required" => {
            let Some(obj) = v.as_object() else {
                return Ok(());
            };
            for name in arg
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if !obj.contains_key(name) {
                    return fail(path, format!("missing required {name:?}"));
                }
            }
            Ok(())
        }
        "properties" => {
            let (Some(obj), Some(props)) = (v.as_object(), arg.as_object()) else {
                return Ok(());
            };
            for (name, sub) in props {
                if let Some(value) = obj.get(name) {
                    validate(sub, value, &format!("{path}.{name}"))?;
                }
            }
            Ok(())
        }
        "additionalProperties" => {
            let Some(obj) = v.as_object() else {
                return Ok(());
            };
            if arg != &Value::Bool(false) {
                return fail(path, "only additionalProperties: false is supported");
            }
            let known = rules.get("properties").and_then(Value::as_object);
            match obj
                .keys()
                .find(|k| known.is_none_or(|p| !p.contains_key(*k)))
            {
                Some(extra) => fail(path, format!("unexpected property {extra:?}")),
                None => Ok(()),
            }
        }
        "items" => {
            let Some(list) = v.as_array() else {
                return Ok(());
            };
            for (i, item) in list.iter().enumerate() {
                validate(arg, item, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        "minItems" => match v.as_array() {
            Some(a) if a.len() < bound(arg)? => fail(path, "has too few items"),
            _ => Ok(()),
        },
        "maxItems" => match v.as_array() {
            Some(a) if a.len() > bound(arg)? => fail(path, "has too many items"),
            _ => Ok(()),
        },
        "uniqueItems" => match v.as_array() {
            Some(a) if arg == &Value::Bool(true) => {
                for (i, x) in a.iter().enumerate() {
                    if a[..i].contains(x) {
                        return fail(path, "has duplicate items");
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        },
        "allOf" => {
            for sub in arg.as_array().into_iter().flatten() {
                validate(sub, v, path)?;
            }
            Ok(())
        }
        "if" => {
            if validate(arg, v, path).is_ok()
                && let Some(then) = rules.get("then")
            {
                validate(then, v, path)?;
            }
            Ok(())
        }
        // Applied by "if".
        "then" => Ok(()),
        other => fail(path, format!("unsupported schema keyword {other:?}")),
    }
}

/// Validate a provenance projection against the shipped schema.
pub fn validate_provenance(v: &Value) -> Result<(), String> {
    let schema: Value = serde_json::from_str(PROVENANCE_SCHEMA)
        .map_err(|e| format!("provenance schema does not parse: {e}"))?;
    validate(&schema, v, "$")
}
