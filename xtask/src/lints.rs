//! Lint inheritance and panic-class lints on untrusted-input crates.

use std::fs;
use std::path::Path;

use crate::Findings;
use crate::source::{members, rel};

/// Crates that decode bytes from the network or the spool. A panic there is
/// a remote crash (docs 06 "Input and availability"), so these deny the
/// panic-class lints in shipped code.
const UNTRUSTED_INPUT: &[&str] = &["station-parsers", "station-flv", "station-acquisition"];
const PANIC_LINTS: &[&str] = &[
    "clippy::unwrap_used",
    "clippy::expect_used",
    "clippy::panic",
];

pub fn workspace_lints(root: &Path) -> Result<Findings, String> {
    let mut findings = Vec::new();
    for member in members(root)? {
        let inherits = member
            .manifest
            .get("lints")
            .and_then(|l| l.get("workspace"))
            .and_then(toml::Value::as_bool)
            == Some(true);
        if !inherits {
            findings.push(format!(
                "{}/Cargo.toml: `{}` must have `[lints] workspace = true`",
                rel(root, &member.dir),
                member.name
            ));
        }
    }
    Ok(findings)
}

pub fn panic_lints(root: &Path) -> Result<Findings, String> {
    let mut findings = Vec::new();
    for member in members(root)? {
        if !UNTRUSTED_INPUT.contains(&member.name.as_str()) {
            continue;
        }
        let lib = member.dir.join("src/lib.rs");
        let text = fs::read_to_string(&lib).map_err(|e| format!("{}: {e}", lib.display()))?;
        let header: String = text
            .lines()
            .take_while(|l| {
                !l.starts_with("pub ") && !l.starts_with("mod ") && !l.starts_with("use ")
            })
            // Whitespace-insensitive, so rustfmt's line breaks do not matter.
            .flat_map(str::split_whitespace)
            .collect();
        for lint in PANIC_LINTS {
            if !(header.contains("#![cfg_attr(not(test),deny(") && header.contains(lint)) {
                findings.push(format!(
                    "{}:1: `{}` must declare `#![cfg_attr(not(test), deny({lint}, ...))]`",
                    rel(root, &lib),
                    member.name
                ));
            }
        }
    }
    Ok(findings)
}
