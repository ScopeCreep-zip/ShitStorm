//! Asset loading: the manifest is the only source of file paths, and every
//! file's SHA-256 is checked before its bytes are used. Anything that fails
//! is skipped with a warning and the page falls back to text.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path};

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const MANIFEST_PATH: &str = "assets/manifest.json";
/// Fonts are listed separately so the design's 20-entry raster manifest
/// stays exactly as specified.
pub const FONT_MANIFEST_PATH: &str = "assets/fonts/manifest.json";
pub const PRODUCTS_PATH: &str = "production/products.json";
/// The strikes the lettering is drawn from (`crate::text`): three Spleen
/// strikes and the station's condensed strike derived from Spleen 16x32
/// (`assets/fonts/build-condensed.py`).
pub const FONT_IDS: [&str; 4] = [
    "font.spleen.6x12",
    "font.spleen.12x24",
    "font.spleen.16x32",
    "font.station.condensed.15x26",
];
/// Map geometry has its own manifest, again so `assets/manifest.json`
/// keeps the design's 20 entries.
pub const MAP_MANIFEST_PATH: &str = "assets/maps/manifest.json";
/// The station's own sky icons (`sky.<class>.<px>`), built by
/// `assets/sky/build-sky-icons.py`, listed apart for the same reason.
pub const SKY_MANIFEST_PATH: &str = "assets/sky/manifest.json";
pub const WORLD_MAP_ID: &str = "map.world.admin0.110m";

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    id: String,
    path: String,
    sha256: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    products: Vec<CatalogProduct>,
}

#[derive(Debug, Deserialize)]
struct CatalogProduct {
    id: String,
    development_icon: String,
}

/// A decoded sprite, premultiplied RGBA.
pub struct Icon {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct Assets {
    pub icons: HashMap<String, Icon>,
    /// Product ID to icon ID, from the product catalog.
    pub product_icons: HashMap<String, String>,
    /// Parsed font strikes; empty when none loaded.
    pub fonts: Vec<crate::bdf::Strike>,
    /// World country outlines for the radar and regional maps.
    pub world_map: Option<crate::map::WorldMap>,
    pub warnings: Vec<String>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

/// Manifest paths are relative, stay under `assets/` and never traverse.
fn safe_relative(path: &str) -> bool {
    let path = Path::new(path);
    path.starts_with("assets") && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn verified_bytes(root: &Path, entry: &ManifestEntry) -> Result<Vec<u8>, String> {
    if !safe_relative(&entry.path) {
        return Err(format!("asset `{}` has an unsafe path", entry.id));
    }
    let full = root.join(&entry.path);
    let meta = fs::symlink_metadata(&full).map_err(|e| format!("asset `{}`: {e}", entry.id))?;
    if !meta.is_file() {
        return Err(format!("asset `{}` is not a regular file", entry.id));
    }
    let bytes = fs::read(&full).map_err(|e| format!("asset `{}`: {e}", entry.id))?;
    if !sha256_hex(&bytes).eq_ignore_ascii_case(&entry.sha256) {
        return Err(format!(
            "asset `{}` does not match its manifest hash",
            entry.id
        ));
    }
    Ok(bytes)
}

/// Load everything the renderer can use. Never fails: problems become
/// warnings and missing assets.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the manifest fallback recognizes the literal lowercase .png suffix"
)]
pub fn load(root: &Path) -> Assets {
    let mut assets = Assets::default();

    match fs::read_to_string(root.join(PRODUCTS_PATH))
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<CatalogFile>(&text).map_err(|e| e.to_string()))
    {
        Ok(catalog) => {
            assets.product_icons = catalog
                .products
                .into_iter()
                .map(|p| (p.id, p.development_icon))
                .collect();
        }
        Err(err) => assets.warnings.push(format!("{PRODUCTS_PATH}: {err}")),
    }

    let mut manifest: Vec<ManifestEntry> = Vec::new();
    for path in [MANIFEST_PATH, FONT_MANIFEST_PATH, SKY_MANIFEST_PATH] {
        match fs::read_to_string(root.join(path))
            .map_err(|e| e.to_string())
            .and_then(|text| {
                serde_json::from_str::<Vec<ManifestEntry>>(&text).map_err(|e| e.to_string())
            }) {
            Ok(entries) => manifest.extend(entries),
            Err(err) => assets.warnings.push(format!("{path}: {err}")),
        }
    }

    for entry in &manifest {
        let is_font = FONT_IDS.contains(&entry.id.as_str());
        let is_icon = !is_font && (entry.id.starts_with("mosaic.") || entry.path.ends_with(".png"));
        if !is_font && !is_icon {
            continue;
        }
        let bytes = match verified_bytes(root, entry) {
            Ok(bytes) => bytes,
            Err(err) => {
                assets.warnings.push(err);
                continue;
            }
        };
        if is_font {
            match crate::bdf::parse(&bytes) {
                Ok(strike) => assets.fonts.push(strike),
                Err(err) => assets.warnings.push(format!("asset `{}`: {err}", entry.id)),
            }
            continue;
        }
        match tiny_skia::Pixmap::decode_png(&bytes) {
            Ok(pixmap) => {
                let declared = (
                    entry.width.unwrap_or(pixmap.width()),
                    entry.height.unwrap_or(pixmap.height()),
                );
                if declared != (pixmap.width(), pixmap.height())
                    || pixmap.width() > 256
                    || pixmap.height() > 256
                {
                    assets
                        .warnings
                        .push(format!("asset `{}` has unexpected dimensions", entry.id));
                    continue;
                }
                assets.icons.insert(
                    entry.id.clone(),
                    Icon {
                        width: pixmap.width() as usize,
                        height: pixmap.height() as usize,
                        rgba: pixmap.data().to_vec(),
                    },
                );
            }
            Err(err) => assets.warnings.push(format!("asset `{}`: {err}", entry.id)),
        }
    }
    // A partial set would change which strike serves a size, so the face is
    // used only whole.
    if assets.fonts.len() != FONT_IDS.len() {
        assets.warnings.push(format!(
            "{} of the font strikes {FONT_IDS:?} loaded; using the built-in bitmap face",
            assets.fonts.len()
        ));
        assets.fonts.clear();
    }
    match load_world_map(root) {
        Ok(map) => assets.world_map = Some(map),
        Err(err) => assets
            .warnings
            .push(format!("{err}; maps fall back to text tables")),
    }
    assets
}

/// The world map, through its own manifest, hash-checked, then validated.
fn load_world_map(root: &Path) -> Result<crate::map::WorldMap, String> {
    let text = fs::read_to_string(root.join(MAP_MANIFEST_PATH))
        .map_err(|e| format!("{MAP_MANIFEST_PATH}: {e}"))?;
    let entries: Vec<ManifestEntry> =
        serde_json::from_str(&text).map_err(|e| format!("{MAP_MANIFEST_PATH}: {e}"))?;
    let entry = entries
        .iter()
        .find(|e| e.id == WORLD_MAP_ID)
        .ok_or_else(|| format!("{MAP_MANIFEST_PATH}: no `{WORLD_MAP_ID}` entry"))?;
    let bytes = verified_bytes(root, entry)?;
    crate::map::WorldMap::parse(&bytes).map_err(|e| format!("asset `{WORLD_MAP_ID}`: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_must_stay_under_assets() {
        assert!(safe_relative("assets/mosaic/world1.png"));
        assert!(!safe_relative("/etc/passwd"));
        assert!(!safe_relative("assets/../config/station.json"));
        assert!(!safe_relative("config/station.json"));
        assert!(!safe_relative("./assets/x.png"));
    }

    #[test]
    fn hash_is_lowercase_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
