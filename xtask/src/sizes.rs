//! The 600-line ceiling for Rust files (Rekindle's rule). Files already over
//! it are listed in `xtask/known-oversize.txt` with their current length; a
//! listed file may shrink but never grow, and an entry that is back under
//! the ceiling must be removed. New files get no allowance.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::Findings;
use crate::source::{rel, rust_files};

pub const MAX_LINES: usize = 600;
const BASELINE: &str = "xtask/known-oversize.txt";

fn lengths(root: &Path) -> BTreeMap<String, usize> {
    rust_files(root)
        .into_iter()
        .filter_map(|p| Some((rel(root, &p), fs::read_to_string(&p).ok()?.lines().count())))
        .collect()
}

fn baseline(root: &Path) -> BTreeMap<String, usize> {
    fs::read_to_string(root.join(BASELINE))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (path, n) = l.rsplit_once(' ')?;
            Some((path.to_string(), n.parse().ok()?))
        })
        .collect()
}

pub fn check(root: &Path) -> Findings {
    let allowed = baseline(root);
    let mut findings = Vec::new();
    for (path, lines) in lengths(root) {
        match allowed.get(&path) {
            Some(&max) if lines > max => findings.push(format!(
                "{path}: {lines} lines, grew past its baseline of {max}; split it instead"
            )),
            Some(_) if lines <= MAX_LINES => findings.push(format!(
                "{path}: now {lines} lines; remove it from {BASELINE}"
            )),
            None if lines > MAX_LINES => findings.push(format!(
                "{path}: {lines} lines exceeds the {MAX_LINES}-line ceiling"
            )),
            _ => {}
        }
    }
    for path in allowed.keys() {
        if !root.join(path).exists() {
            findings.push(format!("{BASELINE}: `{path}` no longer exists; remove it"));
        }
    }
    findings
}

pub fn write_baseline(root: &Path) -> Result<(), String> {
    let mut text = format!(
        "# Rust files over the {MAX_LINES}-line ceiling and their current length.\n\
         # A listed file may shrink, never grow. Burn this list down to empty.\n"
    );
    for (path, lines) in lengths(root) {
        if lines > MAX_LINES {
            let _ = writeln!(text, "{path} {lines}");
        }
    }
    fs::write(root.join(BASELINE), text).map_err(|e| e.to_string())
}
