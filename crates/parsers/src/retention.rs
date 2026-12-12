//! Age-based retention of the parser's forensic copies: rejected and
//! quarantined spool files older than `budgets.retention_days.raw_spool_max`
//! in `config/runtime-profile.json` (02 "Retention"). Bodies still waiting in
//! `spool/raw` are evidence not yet read and are never removed here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Deserialize;

#[derive(Deserialize)]
struct Profile {
    budgets: Budgets,
}

#[derive(Deserialize)]
struct Budgets {
    retention_days: RetentionDays,
}

#[derive(Deserialize)]
struct RetentionDays {
    raw_spool_max: u64,
}

/// `raw_spool_max` as a duration.
pub fn raw_spool_max(config_dir: &Path) -> Result<Duration, String> {
    let path = config_dir.join("config/runtime-profile.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let profile: Profile =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let days = profile.budgets.retention_days.raw_spool_max;
    if days == 0 {
        return Err(format!(
            "{}: raw_spool_max must be at least one day",
            path.display()
        ));
    }
    Ok(Duration::from_secs(days.saturating_mul(86_400)))
}

/// Remove files in `<dir>/<source>/` last modified more than `max_age`
/// before `now`. Returns what was removed; a directory that does not exist
/// is empty.
pub fn prune_aged(dir: &Path, max_age: Duration, now: SystemTime) -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    let sources = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(removed),
        Err(e) => return Err(e),
    };
    for source in sources {
        let source = source?;
        if !source.file_type()?.is_dir() {
            continue;
        }
        for file in fs::read_dir(source.path())? {
            let file = file?;
            let meta = file.metadata()?;
            let age = now.duration_since(meta.modified()?).unwrap_or_default();
            if meta.is_file() && age > max_age {
                fs::remove_file(file.path())?;
                removed.push(file.path());
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_older_than_the_limit_are_removed() {
        let dir = std::env::temp_dir().join(format!("parser-retention-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("kev")).unwrap();
        fs::write(dir.join("kev/old.body"), "x").unwrap();
        fs::write(dir.join("kev/new.body"), "x").unwrap();
        fs::write(dir.join("loose.jsonl"), "x").unwrap();
        let day = Duration::from_hours(24);
        let old = SystemTime::now() - 2 * day;
        fs::File::options()
            .write(true)
            .open(dir.join("kev/old.body"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let removed = prune_aged(&dir, day, SystemTime::now()).unwrap();
        assert_eq!(removed, [dir.join("kev/old.body")]);
        assert!(dir.join("kev/new.body").exists());
        assert!(dir.join("loose.jsonl").exists(), "not the parser's file");
        assert_eq!(
            prune_aged(&dir.join("absent"), day, SystemTime::now()).unwrap(),
            Vec::<std::path::PathBuf>::new()
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(raw_spool_max(&root).unwrap(), day);
        fs::remove_dir_all(&dir).unwrap();
    }
}
