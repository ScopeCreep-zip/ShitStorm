//! Static inputs of the public site that are not publications: the station
//! name, the methodology page and the asset and music credits. Read from the
//! configuration directory at start-up; nothing here comes from a feed.

use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};
use station_contracts::locator::public_locator;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::rules;

pub const STATION_PATH: &str = "config/station.json";
pub const ASSET_MANIFESTS: &[&str] = &[
    "assets/manifest.json",
    "assets/fonts/manifest.json",
    "assets/maps/manifest.json",
];
pub const MUSIC_CATALOG_PATH: &str = "production/music/catalog.json";

/// One credited asset or track, as its manifest states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetCredit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub author: Option<String>,
    pub license: String,
    /// The upstream source page, as a public locator.
    pub source: Option<String>,
    /// The attribution text the licence asks for, when the manifest has one.
    pub credit_text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteInputs {
    pub station_name: String,
    pub credits: Vec<AssetCredit>,
}

#[derive(Deserialize)]
struct Station {
    name: String,
}

#[derive(Deserialize)]
struct AssetEntry {
    id: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    family: Option<String>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    author: Option<String>,
    license: String,
    #[serde(default)]
    source: Option<String>,
}

#[derive(Deserialize)]
struct MusicCatalog {
    tracks: Vec<Track>,
}

#[derive(Deserialize)]
struct Track {
    id: String,
    title: String,
    artist: String,
    declared_license: String,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    credit_text: Option<String>,
}

fn read<T: for<'de> Deserialize<'de>>(root: &Path, rel: &str) -> Result<T> {
    let path = root.join(rel);
    let text = fs::read_to_string(&path).map_err(|e| Error::Invalid(format!("{rel}: {e}")))?;
    serde_json::from_str(&text).map_err(|e| Error::Invalid(format!("{rel}: {e}")))
}

impl SiteInputs {
    /// Read from the directory that holds `config/`, `assets/` and
    /// `production/`. A missing or malformed manifest is an error: the
    /// credits page must list every credit obligation, never a subset.
    pub fn load(root: &Path) -> Result<Self> {
        let station: Station = read(root, STATION_PATH)?;
        let mut credits = Vec::new();
        for rel in ASSET_MANIFESTS {
            let entries: Vec<AssetEntry> = read(root, rel)?;
            for e in entries {
                let title = match (&e.family, &e.style) {
                    (Some(f), Some(s)) => format!("{f} {s}"),
                    (Some(f), None) => f.clone(),
                    _ => e.id.clone(),
                };
                credits.push(AssetCredit {
                    kind: e.category.unwrap_or_else(|| "artwork".into()),
                    id: e.id,
                    title,
                    author: e.author,
                    license: e.license,
                    source: e.source.as_deref().and_then(public_locator),
                    credit_text: None,
                });
            }
        }
        let catalog: MusicCatalog = read(root, MUSIC_CATALOG_PATH)?;
        for t in catalog.tracks {
            credits.push(AssetCredit {
                id: t.id,
                kind: "music".into(),
                title: t.title,
                author: Some(t.artist),
                license: t.declared_license,
                source: t.source_url.as_deref().and_then(public_locator),
                credit_text: t.credit_text,
            });
        }
        Ok(SiteInputs {
            station_name: station.name,
            credits,
        })
    }

    pub fn credits_value(&self) -> Value {
        let credits: Vec<Value> = self
            .credits
            .iter()
            .map(|c| {
                json!({"id": c.id, "kind": c.kind, "title": c.title, "author": c.author,
                       "license": c.license, "source": c.source, "credit_text": c.credit_text})
            })
            .collect();
        json!({ "credits": credits })
    }
}

/// The methodology page: fixed text summarising the published rules
/// (design 02 "Resolver contract", "Publication, rendering and narration";
/// 03 "Independent outputs", "Evidence and decision rules"), with the
/// versions in force.
pub fn methodology(cfg: &Config, station: &str) -> Value {
    let sections = [
        (
            "What this ledger is",
            format!(
                "Every report {station} airs is listed here with its claims, the sources credited for each claim, the evidence identifiers behind it, and any correction. Attribution to a source never implies that the source endorses {station}'s assessment."
            ),
        ),
        (
            "Five independent outputs",
            "Each audience scope has separate current conditions, threat outlook, action urgency and strategic significance; media attention is measured apart and is never an input to them. There is no global threat index. Missing, stale or contested evidence makes an output unknown, never safe.".to_string(),
        ),
        (
            "Evidence and sources",
            "Claims rest on registered sources only. Evidence is rejected when its source is unknown, its revision is superseded or withdrawn, it was not yet known at the assessment time, it is outside its validity interval, or it does not concern the claim's subject. Eligible evidence is ranked by claim-specific authority, firsthand proximity, evidence time and identifier. Syndicated copies count as one origin; unknown independence is not corroboration.".to_string(),
        ),
        (
            "Credits",
            format!(
                "At most {} credits are shown on air per item; every further eligible source is listed here. Disagreeing sources are never merged: the contested value is withheld and each source's value is shown with its attribution.",
                cfg.provenance.max_display_credits
            ),
        ),
        (
            "What the indicators mean",
            "A Known Exploited Vulnerabilities catalog entry documents known exploitation, not when it began. CVSS is the named issuer's technical severity. EPSS is FIRST's estimated probability of exploitation in the next 30 days. Provider-reported incident severity is the provider's own rating, not ours. Derived severe labels are disabled until calibration.".to_string(),
        ),
        (
            "Corrections",
            "When an aired statement no longer holds, a correction is issued that names the report and revision that carried it. Corrections are append-only; history is not rewritten.".to_string(),
        ),
    ];
    json!({
        "methodology_version": cfg.policy_version(),
        "provenance_policy_version": cfg.provenance.version,
        "impact_policy_version": cfg.impact.version,
        "ruleset_version": rules::RULESET_VERSION,
        "sections": sections.iter().map(|(h, t)| json!({"heading": h, "text": t})).collect::<Vec<_>>(),
    })
}
