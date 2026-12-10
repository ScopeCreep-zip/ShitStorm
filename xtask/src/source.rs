//! Walking the workspace: members, their manifests and Rust sources.

use std::fs;
use std::path::{Path, PathBuf};

/// One workspace member.
pub struct Member {
    pub name: String,
    pub dir: PathBuf,
    pub manifest: toml::Table,
}

/// Every package in the workspace (members plus path dependencies that live
/// inside the repository, such as `crates/transmitter/flv`).
pub fn members(root: &Path) -> Result<Vec<Member>, String> {
    let mut out = Vec::new();
    for manifest in manifests(root) {
        let text =
            fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
        let table: toml::Table = text
            .parse()
            .map_err(|e| format!("{}: {e}", manifest.display()))?;
        let Some(name) = table
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(|n| n.as_str())
        else {
            continue;
        };
        out.push(Member {
            name: name.to_string(),
            dir: manifest.parent().unwrap_or(root).to_path_buf(),
            manifest: table.clone(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn manifests(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for top in ["crates", "xtask"] {
        walk(&root.join(top), &mut |p| {
            if p.file_name().is_some_and(|n| n == "Cargo.toml") {
                out.push(p.to_path_buf());
            }
        });
    }
    out
}

/// Visit every file under `dir`, skipping build output and hidden folders.
pub fn walk(dir: &Path, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "target" || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(&path, visit);
        } else {
            visit(&path);
        }
    }
}

/// Every Rust file under `crates/` and `xtask/`.
pub fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for top in ["crates", "xtask"] {
        walk(&root.join(top), &mut |p| {
            if p.extension().is_some_and(|e| e == "rs") {
                out.push(p.to_path_buf());
            }
        });
    }
    out
}

/// Repository-relative display path.
pub fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// True for integration tests, benches and examples (not shipped code).
pub fn is_test_path(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(
            c.as_os_str().to_str(),
            Some("tests" | "benches" | "examples")
        )
    })
}

/// The member a file belongs to: the deepest member directory containing it.
pub fn owner<'a>(members: &'a [Member], path: &Path) -> Option<&'a Member> {
    members
        .iter()
        .filter(|m| path.starts_with(&m.dir))
        .max_by_key(|m| m.dir.components().count())
}
