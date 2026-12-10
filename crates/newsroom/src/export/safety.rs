//! What may appear in a public export: inert strings, `https://` links
//! only, no local paths, nothing shaped like a credential.

use serde_json::Value;

/// Make feed-derived text inert: markup delimiters become look-alike
/// quotation marks, and a string carrying a non-https link scheme has its
/// colons replaced, so neither can act as markup or a link on the site.
pub(crate) fn inert(v: Value) -> Value {
    match v {
        Value::String(s) => {
            let mut s = s.replace('<', "\u{2039}").replace('>', "\u{203a}");
            if unsafe_text(&s) == Some(NON_HTTPS) {
                s = s.replace(':', "\u{2236}");
            }
            Value::String(s)
        }
        Value::Array(a) => Value::Array(a.into_iter().map(inert).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, v)| (k, inert(v))).collect()),
        other => other,
    }
}

const TOKEN_PREFIXES: &[&str] = &[
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "ghu_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "live_",
    "oauth:",
    "-----BEGIN",
];
const LOCAL_PATHS: &[&str] = &[
    "/var/",
    "/home/",
    "/Users/",
    "/tmp/",
    "/etc/",
    "/run/",
    "/nix/store",
    "/root/",
    "/srv/",
    "/private/",
];

/// A credential is one long unbroken mixed-case alphanumeric run.
/// Identifiers such as `patch:GHSA-abcd-1234-efgh:example-bindings` are
/// long only across their separators, so each run between separators is
/// judged on its own; the export's own ids are lowercase hex. In an
/// `https://` link `/` separates path segments, which are judged one by one
/// (elsewhere `/` may be part of a base64 key).
fn credential_like(word: &str) -> bool {
    if let Some(rest) = word.find("https://").map(|i| &word[i + 8..]) {
        return rest.split('/').any(credential_like);
    }
    word.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')))
        .any(|run| {
            run.len() >= 32
                && run.chars().any(|c| c.is_ascii_uppercase())
                && run.chars().any(|c| c.is_ascii_lowercase())
                && run.chars().any(|c| c.is_ascii_digit())
        })
}

const NON_HTTPS: &str = "link scheme other than https";

/// Why a string may not appear in a public export, if it may not.
pub(crate) fn unsafe_text(s: &str) -> Option<&'static str> {
    if s.chars().any(char::is_control) {
        return Some("control character");
    }
    if s.contains(['<', '>']) {
        return Some("markup");
    }
    let lower = s.to_ascii_lowercase();
    for scheme in ["javascript:", "data:", "file:", "vbscript:"] {
        if lower.contains(scheme) {
            return Some(NON_HTTPS);
        }
    }
    if lower
        .match_indices("://")
        .any(|(i, _)| !lower[..i].ends_with("https"))
    {
        return Some(NON_HTTPS);
    }
    if s.starts_with('/')
        || s.starts_with("~/")
        || s.contains(":\\")
        || LOCAL_PATHS.iter().any(|p| s.contains(p))
    {
        return Some("local path");
    }
    for word in s.split_whitespace() {
        if TOKEN_PREFIXES.iter().any(|p| word.starts_with(p)) {
            return Some("key-shaped string");
        }
        if credential_like(word) {
            return Some("key-shaped string");
        }
    }
    None
}

/// Validate every key and string in an export document.
pub fn validate(v: &Value) -> std::result::Result<(), String> {
    match v {
        Value::String(s) => match unsafe_text(s) {
            Some(why) => Err(format!(
                "{why}: {:?}",
                s.chars().take(60).collect::<String>()
            )),
            None => Ok(()),
        },
        Value::Array(a) => a.iter().try_for_each(validate),
        Value::Object(m) => m.iter().try_for_each(|(k, v)| {
            validate(&Value::String(k.clone()))?;
            validate(v)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

/// Secret scanning for a whole file (HTML, XML, JSON): no local path and no
/// key-shaped word anywhere in it, markup included.
pub fn scan_secrets(text: &str) -> std::result::Result<(), String> {
    if let Some(p) = LOCAL_PATHS.iter().find(|p| text.contains(**p)) {
        return Err(format!("local path {p:?}"));
    }
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '='))
    {
        if word.is_empty() {
            continue;
        }
        if TOKEN_PREFIXES.iter().any(|p| word.starts_with(p)) || credential_like(word) {
            return Err(format!(
                "key-shaped string {:?}",
                word.chars().take(12).collect::<String>()
            ));
        }
    }
    Ok(())
}
