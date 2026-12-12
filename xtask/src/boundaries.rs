//! Dependency and type boundaries that the design relies on.

use std::fs;
use std::path::Path;

use crate::Findings;
use crate::source::{is_test_path, members, rel, rust_files};

/// Crates that open sockets to the internet, and the services allowed to use
/// them. The broker (station-acquisition) is the only fetcher; the
/// transmitter is the only uplink (docs 01 "Services", 06 "Network").
const NETWORK_CRATES: &[&str] = &[
    "ureq",
    "reqwest",
    "hyper",
    "rustls",
    "tokio-rustls",
    "webpki-roots",
    "rml_rtmp",
    "curl",
    "isahc",
];
const NETWORK_ALLOWED: &[&str] = &["station-acquisition", "station-transmitter"];

pub fn network(root: &Path) -> Result<Findings, String> {
    let mut findings = Vec::new();
    for member in members(root)? {
        if NETWORK_ALLOWED.contains(&member.name.as_str()) || member.name == "xtask" {
            continue;
        }
        let Some(deps) = member
            .manifest
            .get("dependencies")
            .and_then(toml::Value::as_table)
        else {
            continue;
        };
        for dep in deps.keys() {
            if NETWORK_CRATES.contains(&dep.as_str()) {
                findings.push(format!(
                    "{}/Cargo.toml: `{}` depends on `{dep}`; only {} may reach the network",
                    rel(root, &member.dir),
                    member.name,
                    NETWORK_ALLOWED.join(" and ")
                ));
            }
        }
    }
    Ok(findings)
}

/// Field types and names that mark a struct as holding secret material.
const SECRET_MARKERS: &[&str] = &[
    "Zeroizing",
    "SecretString",
    "SecretBox",
    "stream_key",
    "password",
    "api_key",
];

/// A struct holding a secret must not derive `Debug`; it implements a
/// redacting `Debug` by hand (or none at all). Mirrors Rekindle's
/// `check-secret-debug`.
pub fn secret_debug(root: &Path) -> Result<Findings, String> {
    let mut findings = Vec::new();
    for path in rust_files(root) {
        if is_test_path(&path) || path.starts_with(root.join("xtask")) {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let file = syn::parse_file(&text).map_err(|e| format!("{}: {e}", rel(root, &path)))?;
        for item in &file.items {
            let syn::Item::Struct(s) = item else { continue };
            let derives_debug = s.attrs.iter().any(|a| {
                a.path().is_ident("derive")
                    && quote::ToTokens::to_token_stream(a)
                        .to_string()
                        .contains("Debug")
            });
            if !derives_debug {
                continue;
            }
            let fields = quote::ToTokens::to_token_stream(&s.fields).to_string();
            if let Some(marker) = SECRET_MARKERS.iter().find(|m| fields.contains(*m)) {
                findings.push(format!(
                    "{}:{}: `{}` holds `{marker}` and derives Debug; write a redacting Debug instead",
                    rel(root, &path),
                    s.ident.span().start().line,
                    s.ident
                ));
            }
        }
    }
    Ok(findings)
}
