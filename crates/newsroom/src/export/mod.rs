//! The public ledger export (02 "Companion public ledger").
//!
//! One generation is a complete site: the current report and every retained
//! revision (JSON), the provenance projection per revision, the daily
//! archive, the advisory index, the history index, the correction archive,
//! the methodology page, the asset and music credits, HTML pages and RSS,
//! Atom and JSON feeds. It is built in `export/generations/.<name>.tmp/`,
//! every file is validated (provenance schema, inert strings, `https://`
//! links only, escaped markup, secret scanning), the directory is renamed
//! into place and the `export/site` symbolic link is replaced by a rename,
//! so a reader that resolves `export/site` sees one whole generation, never a
//! mix. A set that fails validation is withheld; the publication still airs.
//!
//! `export/airing.json` (what is on air, with an explicit stale status) is a
//! single file beside the site, rewritten whenever the stale state changes.

mod inputs;
mod project;
mod safety;
pub mod schema;
mod site;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use station_contracts::publication::{CorrectionItem, Publication};

pub use inputs::{ASSET_MANIFESTS, AssetCredit, MUSIC_CATALOG_PATH, SiteInputs, methodology};
pub use project::{
    airing, claim_value, correction_archive, export_projection, provenance_projection,
};
pub use safety::{scan_secrets, validate};
pub use site::{check_markup, escape};

use crate::claims::ClaimRecord;
use crate::config::Config;
use crate::error::Result;
use crate::util::atomic_write;

pub const EXPORT_DIR: &str = "export";
/// The symbolic link to the live generation.
pub const SITE_LINK: &str = "export/site";
pub const GENERATIONS_DIR: &str = "export/generations";
pub const EXPORT_CURRENT_PATH: &str = "export/site/current.json";
pub const EXPORT_REVISIONS_DIR: &str = "export/site/revisions";
pub const EXPORT_CORRECTIONS_PATH: &str = "export/site/corrections.json";
pub const EXPORT_AIRING_PATH: &str = "export/airing.json";
/// Generations kept: the live one and the one before it, which a reader may
/// still be walking.
const GENERATIONS_KEPT: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportOutcome {
    Written,
    /// Validation failed; nothing was replaced.
    Withheld(String),
}

/// A retained publication, for the history index and the daily archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportSummary {
    pub revision: u64,
    pub publication_id: String,
    pub created_unix: i64,
}

/// An advisory, patch, vulnerability or bulletin claim, for the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvisoryEntry {
    pub claim_id: String,
    pub predicate: String,
    pub text: String,
    pub first_revision: u64,
    pub first_unix: i64,
}

/// Everything one generation is built from.
pub struct ExportInputs<'a> {
    pub publication: &'a Publication,
    pub claims: &'a [ClaimRecord],
    /// Every correction ever issued, oldest first.
    pub archive: &'a [CorrectionItem],
    /// Retained publications, oldest first.
    pub history: &'a [ReportSummary],
    pub advisories: &'a [AdvisoryEntry],
    pub site: &'a SiteInputs,
    pub now: i64,
}

fn json_bytes(v: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(v)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// The generation's files that are rebuilt every time, validated.
fn build(
    cfg: &Config,
    x: &ExportInputs<'_>,
) -> std::result::Result<Vec<(String, Vec<u8>)>, String> {
    let p = x.publication;
    let report = export_projection(cfg, p, x.claims);
    let provenance = provenance_projection(cfg, p, x.claims);
    schema::validate_provenance(&provenance).map_err(|e| format!("provenance: {e}"))?;
    let methodology = methodology(cfg, &x.site.station_name);
    let credits = x.site.credits_value();
    let history: Vec<Value> = x
        .history
        .iter()
        .map(|r| {
            json!({"report_id": r.publication_id, "revision": r.revision,
                   "assessment_time": project::time(Some(r.created_unix)),
                   "report": format!("revisions/{}.json", r.revision)})
        })
        .collect();
    let advisories: Vec<Value> = x
        .advisories
        .iter()
        .map(|a| {
            json!({"claim_id": a.claim_id, "kind": a.predicate, "text": a.text,
                   "first_revision": a.first_revision,
                   "first_published": project::time(Some(a.first_unix))})
        })
        .collect();
    let site = site::Site {
        station: &x.site.station_name,
        publication: p,
        claims: x.claims,
        archive: x.archive,
        history: x.history,
        advisories: x.advisories,
        methodology: &methodology,
        credits: &credits,
        now: x.now,
    };
    let mut documents: Vec<(String, Value)> = vec![
        ("current.json".into(), report.clone()),
        (format!("revisions/{}.json", p.revision), report),
        ("provenance/current.json".into(), provenance.clone()),
        (format!("provenance/{}.json", p.revision), provenance),
        ("corrections.json".into(), correction_archive(x.archive)),
        (
            "history.json".into(),
            safety::inert(json!({ "reports": history })),
        ),
        (
            "advisories.json".into(),
            safety::inert(json!({ "advisories": advisories })),
        ),
        (
            "methodology.json".into(),
            safety::inert(methodology.clone()),
        ),
        ("credits.json".into(), safety::inert(credits.clone())),
    ];
    for (day, reports) in site.days() {
        let list: Vec<Value> = reports
            .iter()
            .map(|r| {
                json!({"report_id": r.publication_id, "revision": r.revision,
                            "assessment_time": project::time(Some(r.created_unix))})
            })
            .collect();
        documents.push((
            format!("archive/{day}.json"),
            json!({ "date": day, "reports": list }),
        ));
    }
    let mut files = Vec::new();
    for (path, value) in documents {
        validate(&value).map_err(|e| format!("{path}: {e}"))?;
        let bytes = json_bytes(&value).map_err(|e| format!("{path}: {e}"))?;
        files.push((path, bytes));
    }
    for (path, text) in site.files() {
        check_markup(&text).map_err(|e| format!("{path}: {e}"))?;
        files.push((path, text.into_bytes()));
    }
    for (path, bytes) in &files {
        let text = std::str::from_utf8(bytes).map_err(|_| format!("{path}: not UTF-8"))?;
        scan_secrets(text).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(files)
}

/// The directory the site link points at, if any.
fn live_generation(state: &Path) -> Option<PathBuf> {
    let target = fs::read_link(state.join(SITE_LINK)).ok()?;
    Some(state.join(EXPORT_DIR).join(target))
}

/// Revision and provenance files of retained revisions that an earlier
/// generation holds, carried into the new one unchanged.
fn carry_forward(
    state: &Path,
    staging: &Path,
    history: &[ReportSummary],
    current: u64,
) -> io::Result<()> {
    let Some(live) = live_generation(state) else {
        return Ok(());
    };
    for r in history.iter().filter(|r| r.revision != current) {
        for dir in ["revisions", "provenance"] {
            let from = live.join(dir).join(format!("{}.json", r.revision));
            if from.is_file() {
                let to = staging.join(dir).join(format!("{}.json", r.revision));
                fs::create_dir_all(staging.join(dir))?;
                if fs::hard_link(&from, &to).is_err() {
                    fs::copy(&from, &to)?;
                }
            }
        }
    }
    Ok(())
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

#[cfg(unix)]
fn point_site_at(state: &Path, name: &str) -> io::Result<()> {
    let export = state.join(EXPORT_DIR);
    let tmp = export.join(".site.tmp");
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::os::unix::fs::symlink(Path::new("generations").join(name), &tmp)?;
    fs::rename(&tmp, export.join("site"))?;
    sync_dir(&export);
    Ok(())
}

/// Remove generations other than the newest `GENERATIONS_KEPT`, and any
/// staging directory a crash left behind.
fn prune_generations(state: &Path) -> io::Result<()> {
    let dir = state.join(GENERATIONS_DIR);
    let mut names: Vec<String> = fs::read_dir(&dir)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    let live: Vec<String> = names
        .iter()
        .filter(|n| !n.starts_with('.'))
        .cloned()
        .collect();
    let excess = live.len().saturating_sub(GENERATIONS_KEPT);
    for name in names
        .iter()
        .filter(|n| n.starts_with('.'))
        .chain(&live[..excess])
    {
        fs::remove_dir_all(dir.join(name))?;
    }
    Ok(())
}

/// Stage, validate and install a whole generation for `publication`.
pub fn write_export(cfg: &Config, state: &Path, x: &ExportInputs<'_>) -> Result<ExportOutcome> {
    let files = match build(cfg, x) {
        Ok(f) => f,
        Err(why) => return Ok(ExportOutcome::Withheld(why)),
    };
    let generations = state.join(GENERATIONS_DIR);
    fs::create_dir_all(&generations)?;
    // Zero-padded so names sort by revision, then by build time.
    let name = format!("{:012}-{:012}", x.publication.revision, x.now.max(0));
    let staging = generations.join(format!(".{name}.tmp"));
    let _ = fs::remove_dir_all(&staging);
    carry_forward(state, &staging, x.history, x.publication.revision)?;
    for (path, bytes) in &files {
        atomic_write(&staging.join(path), bytes)?;
    }
    sync_dir(&staging);
    let target = generations.join(&name);
    let _ = fs::remove_dir_all(&target);
    fs::rename(&staging, &target)?;
    sync_dir(&generations);
    point_site_at(state, &name)?;
    if let Err(e) = prune_generations(state) {
        eprintln!("export: could not prune old generations: {e}");
    }
    write_airing(state, x.publication, x.now)
}

/// Rewrite only the currently-airing status, e.g. when it turns stale.
pub fn write_airing(state: &Path, publication: &Publication, now: i64) -> Result<ExportOutcome> {
    let value = safety::inert(airing(publication, now));
    if let Err(why) = validate(&value) {
        return Ok(ExportOutcome::Withheld(format!(
            "{EXPORT_AIRING_PATH}: {why}"
        )));
    }
    atomic_write(&state.join(EXPORT_AIRING_PATH), &json_bytes(&value)?)?;
    Ok(ExportOutcome::Written)
}
