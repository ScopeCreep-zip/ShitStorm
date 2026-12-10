//! The design package is the specification: `design/` must be the newest
//! design zip unpacked byte for byte, and the build must pass the package's
//! own verifier.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::Findings;
use crate::source::{rel, walk};

fn newest_zip(root: &Path) -> Result<PathBuf, String> {
    let mut zips: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(root)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            // Packages are named PacketWeather-<edition>-v<version>.zip
            // (consolidated, resource-pins, …); the version alone orders them.
            let version = name
                .strip_prefix("PacketWeather-")?
                .strip_suffix(".zip")?
                .rsplit_once("-v")?
                .1;
            let parts = version
                .split('.')
                .map(str::parse)
                .collect::<Result<Vec<u32>, _>>()
                .ok()?;
            Some((parts, p))
        })
        .collect();
    zips.sort();
    zips.pop()
        .map(|(_, p)| p)
        .ok_or_else(|| "no PacketWeather-*-v*.zip design package in the repository root".into())
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Lower-case hexadecimal; sha2 0.11 digests no longer format with `{:x}`.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

fn unzip(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("unzip")
        .args(args)
        .output()
        .map_err(|e| format!("unzip: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

pub fn spec_untouched(root: &Path) -> Result<Findings, String> {
    let zip = newest_zip(root)?;
    let zip_str = zip.to_string_lossy().into_owned();
    let listing = String::from_utf8(unzip(&["-Z1", &zip_str])?).map_err(|e| e.to_string())?;
    let mut expected = BTreeMap::new();
    for member in listing.lines().filter(|m| !m.ends_with('/')) {
        expected.insert(
            member.to_string(),
            sha256(&unzip(&["-p", &zip_str, member])?),
        );
    }
    let top = expected
        .keys()
        .next()
        .and_then(|k| k.split('/').next())
        .unwrap_or_default()
        .to_string();
    let dir = root.join("design").join(&top);
    let mut actual = BTreeMap::new();
    walk(&dir, &mut |p| {
        if let Ok(bytes) = fs::read(p) {
            actual.insert(format!("{top}/{}", rel(&dir, p)), sha256(&bytes));
        }
    });
    let mut findings = Vec::new();
    if !dir.is_dir() {
        findings.push(format!(
            "design/{top} is missing; unpack {} there",
            rel(root, &zip)
        ));
        return Ok(findings);
    }
    for (path, hash) in &expected {
        match actual.get(path) {
            None => findings.push(format!("design/{path}: missing (in {})", rel(root, &zip))),
            Some(h) if h != hash => {
                findings.push(format!("design/{path}: edited; the spec is read-only"));
            }
            Some(_) => {}
        }
    }
    for path in actual.keys().filter(|p| !expected.contains_key(*p)) {
        findings.push(format!("design/{path}: not in the design zip"));
    }
    Ok(findings)
}

fn status(cmd: &mut Command) -> Result<Findings, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(Vec::new());
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(String::from)
        .collect())
}

pub fn verify(root: &Path) -> Result<Findings, String> {
    let mut findings = status(
        Command::new("bash")
            .arg(root.join("tools/verify-design.sh"))
            .current_dir(root),
    )?;
    findings.extend(status(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
            .args(["run", "--quiet", "-p", "stationctl", "--", "check"])
            .current_dir(root),
    )?);
    Ok(findings)
}

pub fn supply_chain(root: &Path) -> Result<Findings, String> {
    if Command::new("cargo-deny")
        .arg("--version")
        .output()
        .is_err()
    {
        return Err("cargo-deny is not installed (cargo install cargo-deny --locked)".into());
    }
    status(
        Command::new("cargo-deny")
            .args(["check", "advisories", "bans", "sources"])
            .current_dir(root),
    )
}
