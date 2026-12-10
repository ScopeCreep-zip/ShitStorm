//! `station-parser`: turn spooled raw bodies into observations. No network.
//!
//! The runner also isolates a source whose input keeps failing: every
//! receipt it rejects, and every parser crash it causes, counts against the
//! source; an accepted receipt clears the count. After
//! `QUARANTINE_AFTER` consecutive failures the source's spooled files move to
//! `spool/quarantine/<source>/` and new ones follow them there, so one bad
//! feed cannot stall or crash-loop the rest. The quarantine lifts by itself
//! after `QUARANTINE_SECONDS`; `stationctl status` lists it meanwhile.

use std::collections::BTreeMap;
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use station_parsers::spool::Spool;
use station_parsers::{Limits, retention};

const USAGE: &str = "usage: station-parser [--config <dir>] [--state <dir>] <run|once>

  once   process everything waiting in <state>/spool/raw, then exit
  run    keep processing until <state>/control/stop exists

  --config <dir>  directory holding config/ (default .)
  --state <dir>   state directory (default ./state)";

/// Consecutive rejections or crashes before a source is quarantined.
const QUARANTINE_AFTER: u32 = 3;
const QUARANTINE_SECONDS: i64 = 24 * 3600;
/// Quarantined files kept per source, newest first.
const QUARANTINE_KEEP: usize = 20;
const RECEIPT_SUFFIX: &str = ".receipt.json";

/// One quarantined source, as `state/parsers/quarantine.json` records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Quarantined {
    since_unix: i64,
    until_unix: i64,
    failures: u32,
    reason: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Ledger {
    /// Consecutive failures per source.
    failures: BTreeMap<String, u32>,
    quarantined: BTreeMap<String, Quarantined>,
}

struct Paths {
    raw: PathBuf,
    rejected: PathBuf,
    quarantine: PathBuf,
    failures: PathBuf,
    quarantined: PathBuf,
    in_flight: PathBuf,
}

impl Paths {
    fn new(state: &Path) -> Self {
        let dir = state.join("parsers");
        Self {
            raw: state.join("spool/raw"),
            rejected: state.join("spool/rejected"),
            quarantine: state.join("spool/quarantine"),
            failures: dir.join("source-failures.json"),
            quarantined: dir.join("quarantine.json"),
            in_flight: dir.join("in-flight"),
        }
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs().cast_signed())
}

/// A missing file is the empty default; an unreadable one is an error with
/// its cause, never silently replaced.
fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> Result<T, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("not valid JSON: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("cannot read: {e}")),
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| serde_json::to_vec_pretty(value).map_err(std::io::Error::other))
        .and_then(|bytes| {
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, path))
        });
    if let Err(err) = written {
        eprintln!("station-parser: cannot write {}: {err}", path.display());
    }
}

/// Receipts waiting in `raw`, in the order the spool processes them.
fn pending(raw: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(sources) = fs::read_dir(raw) else {
        return out;
    };
    let mut sources: Vec<String> = sources
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect();
    sources.sort();
    for source in sources {
        let Ok(entries) = fs::read_dir(raw.join(&source)) else {
            continue;
        };
        let mut stems: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(RECEIPT_SUFFIX)
                    .map(str::to_string)
            })
            .collect();
        stems.sort();
        out.extend(stems.into_iter().map(|stem| (source.clone(), stem)));
    }
    out
}

/// The value read, or, for an unusable file, the empty default after moving
/// the file aside and logging why; `unknown` records that it happened.
fn salvage<T: Default>(path: &Path, result: Result<T, String>, unknown: &mut bool) -> T {
    match result {
        Ok(value) => value,
        Err(cause) => {
            *unknown = true;
            let mut kept = path.as_os_str().to_owned();
            kept.push(".corrupt");
            let moved = fs::rename(path, &kept).map_or_else(
                |e| format!("could not be moved aside: {e}"),
                |()| format!("is kept as {}", Path::new(&kept).display()),
            );
            eprintln!(
                "station-parser: failure ledger {} is unusable ({cause}); it {moved}; \
                 sources with waiting files are treated as one failure from quarantine",
                path.display()
            );
            T::default()
        }
    }
}

impl Ledger {
    /// Load the failure ledger. If either file is unreadable the crash
    /// history is unknown, not clean: the file is kept as `<name>.corrupt`,
    /// the cause is logged, and every source with waiting files starts one
    /// failure short of quarantine instead of at zero.
    fn load(paths: &Paths) -> Self {
        let mut unknown = false;
        let failures = salvage(&paths.failures, read_json(&paths.failures), &mut unknown);
        let quarantined = salvage(
            &paths.quarantined,
            read_json(&paths.quarantined),
            &mut unknown,
        );
        let mut ledger = Ledger {
            failures,
            quarantined,
        };
        if unknown {
            for (source, _) in pending(&paths.raw) {
                let count = ledger.failures.entry(source).or_insert(0);
                *count = (*count).max(QUARANTINE_AFTER - 1);
            }
        }
        ledger
    }

    fn save(&self, paths: &Paths) {
        write_json(&paths.failures, &self.failures);
        write_json(&paths.quarantined, &self.quarantined);
    }

    /// Count a failure; quarantine the source once it reaches the limit.
    fn failed(&mut self, paths: &Paths, source: &str, why: &str, now: i64) {
        let count = self.failures.entry(source.to_string()).or_insert(0);
        *count += 1;
        if *count >= QUARANTINE_AFTER && !self.quarantined.contains_key(source) {
            let failures = *count;
            eprintln!(
                "station-parser: quarantined source={source} after {failures} consecutive failures \
                 (last: {why}); its spool files move to {} for {} h",
                paths.quarantine.join(source).display(),
                QUARANTINE_SECONDS / 3600
            );
            self.quarantined.insert(
                source.to_string(),
                Quarantined {
                    since_unix: now,
                    until_unix: now + QUARANTINE_SECONDS,
                    failures,
                    reason: why.to_string(),
                },
            );
        }
    }

    /// Lift expired quarantines, then move every quarantined source's
    /// waiting files out of the parser's way.
    fn enforce(&mut self, paths: &Paths, now: i64) {
        self.quarantined.retain(|source, q| {
            let keep = now < q.until_unix;
            if !keep {
                eprintln!(
                    "station-parser: quarantine of source={source} lifted after {} h",
                    QUARANTINE_SECONDS / 3600
                );
            }
            keep
        });
        for source in self.quarantined.keys() {
            self.failures.remove(source);
            if let Err(err) = isolate(&paths.raw.join(source), &paths.quarantine.join(source)) {
                eprintln!("station-parser: cannot quarantine files of source={source}: {err}");
            }
        }
    }

    /// Account for one pass: each receipt that was waiting either left as
    /// accepted (clears the count) or was rejected (counts).
    fn settle(&mut self, paths: &Paths, before: &[(String, String)], now: i64) {
        let still: Vec<(String, String)> = pending(&paths.raw);
        for item in before {
            if still.contains(item) {
                continue;
            }
            let (source, stem) = item;
            let reason = paths
                .rejected
                .join(source)
                .join(format!("{stem}.reason.txt"));
            if reason.is_file() {
                let why = fs::read_to_string(&reason).unwrap_or_default();
                let code = why.lines().next().unwrap_or("rejected").to_string();
                self.failed(paths, source, &code, now);
            } else {
                self.failures.remove(source);
            }
        }
    }

    /// A pass died: the first receipt still waiting is the one it died on.
    fn crashed(&mut self, paths: &Paths, now: i64) {
        if let Some((source, stem)) = pending(&paths.raw).into_iter().next() {
            eprintln!("station-parser: parser crashed on source={source} receipt={stem}");
            self.failed(paths, &source, "parser crash", now);
        }
    }
}

/// Move a source's spooled files into its quarantine folder, keeping the
/// newest `QUARANTINE_KEEP` receipts there.
fn isolate(from: &Path, to: &Path) -> std::io::Result<()> {
    let Ok(entries) = fs::read_dir(from) else {
        return Ok(());
    };
    let files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(to)?;
    for file in files {
        if let Some(name) = file.file_name() {
            fs::rename(&file, to.join(name))?;
        }
    }
    let mut stems: Vec<String> = fs::read_dir(to)?
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(RECEIPT_SUFFIX)
                .map(str::to_string)
        })
        .collect();
    stems.sort();
    let excess = stems.len().saturating_sub(QUARANTINE_KEEP);
    for stem in &stems[..excess] {
        for entry in fs::read_dir(to)?.flatten() {
            if entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(&format!("{stem}.")))
            {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}

/// One supervised pass of the spool.
fn pass(
    spool: &Spool,
    limits: &Limits,
    paths: &Paths,
) -> Result<station_parsers::spool::Summary, String> {
    let now = now_unix();
    let mut ledger = Ledger::load(paths);
    if paths.in_flight.exists() {
        // The previous process died inside a pass (abort, OOM kill).
        ledger.crashed(paths, now);
    }
    ledger.enforce(paths, now);
    ledger.save(paths);
    let before = pending(&paths.raw);
    write_json(&paths.in_flight, &now);
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| spool.process_once(limits)));
    let result = match outcome {
        Ok(Ok(summary)) => Ok(summary),
        Ok(Err(err)) => Err(format!("spool error: {err}")),
        Err(_) => {
            ledger.settle(paths, &before, now);
            ledger.crashed(paths, now);
            Err("parser crashed".into())
        }
    };
    if result.is_ok() {
        ledger.settle(paths, &before, now);
    }
    ledger.enforce(paths, now);
    ledger.save(paths);
    let _ = fs::remove_file(&paths.in_flight);
    result
}

fn main() -> ExitCode {
    let mut config = PathBuf::from(".");
    let mut state = PathBuf::from("./state");
    let mut command: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" | "--state" => {
                let Some(value) = args.next() else {
                    eprintln!("{arg} needs a directory\n{USAGE}");
                    return ExitCode::from(2);
                };
                if arg == "--config" {
                    config = value.into();
                } else {
                    state = value.into();
                }
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "run" | "once" if command.is_none() => command = Some(arg),
            _ => {
                eprintln!("unexpected argument\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(command) = command else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let limits = match Limits::from_profile(&config) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("station-parser: {e}");
            return ExitCode::from(2);
        }
    };
    let raw_spool_max = match retention::raw_spool_max(&config) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("station-parser: {e}");
            return ExitCode::from(2);
        }
    };
    let spool = Spool::new(&state);
    let paths = Paths::new(&state);
    let stop = state.join("control/stop");
    loop {
        for dir in [&paths.rejected, &paths.quarantine] {
            match retention::prune_aged(dir, raw_spool_max, SystemTime::now()) {
                Ok(removed) if !removed.is_empty() => eprintln!(
                    "station-parser: removed {} spool files older than {} h from {}",
                    removed.len(),
                    raw_spool_max.as_secs() / 3600,
                    dir.display()
                ),
                Ok(_) => {}
                Err(e) => eprintln!("station-parser: retention of {}: {e}", dir.display()),
            }
        }
        match pass(&spool, &limits, &paths) {
            Ok(s) if command == "once" => {
                println!(
                    "accepted {} rejected {} observations {}",
                    s.accepted, s.rejected, s.observations
                );
                return ExitCode::SUCCESS;
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("station-parser: {e}");
                if command == "once" {
                    return ExitCode::FAILURE;
                }
            }
        }
        if stop.exists() {
            return ExitCode::SUCCESS;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("parser-q-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn spool_file(paths: &Paths, source: &str, stem: &str) {
        let d = paths.raw.join(source);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{stem}{RECEIPT_SUFFIX}")), "{}").unwrap();
        fs::write(d.join(format!("{stem}.body")), "x").unwrap();
    }

    /// Stand-in for a spool pass: rejects `bad`'s receipts, accepts others.
    fn fake_pass(paths: &Paths) {
        for (source, stem) in pending(&paths.raw) {
            let raw = paths.raw.join(&source);
            if source == "bad" {
                let r = paths.rejected.join(&source);
                fs::create_dir_all(&r).unwrap();
                fs::write(
                    r.join(format!("{stem}.reason.txt")),
                    "malformed_body\ndetail",
                )
                .unwrap();
            }
            fs::remove_file(raw.join(format!("{stem}{RECEIPT_SUFFIX}"))).unwrap();
            fs::remove_file(raw.join(format!("{stem}.body"))).unwrap();
        }
    }

    #[test]
    fn consecutive_rejections_quarantine_a_source_and_success_resets_the_count() {
        let state = dir("reject");
        let paths = Paths::new(&state);
        let mut ledger = Ledger::default();
        for round in 0..3 {
            spool_file(&paths, "bad", &format!("r{round}"));
            spool_file(&paths, "good", &format!("r{round}"));
            let before = pending(&paths.raw);
            fake_pass(&paths);
            ledger.settle(&paths, &before, 1_000);
        }
        assert!(ledger.quarantined.contains_key("bad"));
        assert_eq!(ledger.quarantined["bad"].reason, "malformed_body");
        assert!(!ledger.quarantined.contains_key("good"));
        assert_eq!(ledger.failures.get("good"), None);
        // New files of the quarantined source are moved aside, not parsed.
        spool_file(&paths, "bad", "r9");
        ledger.enforce(&paths, 2_000);
        assert!(pending(&paths.raw).is_empty());
        assert!(paths.quarantine.join("bad/r9.receipt.json").is_file());
        ledger.save(&paths);
        let saved: BTreeMap<String, Quarantined> = read_json(&paths.quarantined).unwrap();
        assert_eq!(saved["bad"].failures, 3);
        // It lifts by itself.
        ledger.enforce(&paths, 1_000 + QUARANTINE_SECONDS);
        assert!(ledger.quarantined.is_empty());
        // An accepted receipt clears a running count.
        ledger.failed(&paths, "flaky", "x", 1);
        ledger.failed(&paths, "flaky", "x", 1);
        spool_file(&paths, "flaky", "ok");
        let before = pending(&paths.raw);
        fake_pass(&paths);
        ledger.settle(&paths, &before, 1);
        assert_eq!(ledger.failures.get("flaky"), None);
        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn a_crash_is_charged_to_the_receipt_it_died_on() {
        let state = dir("crash");
        let paths = Paths::new(&state);
        let mut ledger = Ledger::default();
        for _ in 0..3 {
            spool_file(&paths, "a-fine", "1");
            spool_file(&paths, "z-crashy", "1");
            // The pass accepted a-fine, then died on z-crashy.
            let before = pending(&paths.raw);
            fs::remove_dir_all(paths.raw.join("a-fine")).unwrap();
            ledger.settle(&paths, &before, 5);
            ledger.crashed(&paths, 5);
        }
        assert!(ledger.quarantined.contains_key("z-crashy"));
        assert_eq!(ledger.quarantined["z-crashy"].reason, "parser crash");
        assert!(!ledger.quarantined.contains_key("a-fine"));
        ledger.enforce(&paths, 6);
        assert!(paths.quarantine.join("z-crashy/1.body").is_file());
        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn an_unreadable_ledger_is_kept_and_its_sources_stay_on_watch() {
        let state = dir("corrupt");
        let paths = Paths::new(&state);
        fs::create_dir_all(paths.failures.parent().unwrap()).unwrap();
        fs::write(&paths.failures, "{not json").unwrap();
        spool_file(&paths, "waiting", "1");
        let mut ledger = Ledger::load(&paths);
        assert_eq!(
            ledger.failures.get("waiting"),
            Some(&(QUARANTINE_AFTER - 1))
        );
        let mut kept = paths.failures.as_os_str().to_owned();
        kept.push(".corrupt");
        assert_eq!(fs::read_to_string(&kept).unwrap(), "{not json");
        // One more failure quarantines it; the history was not reset.
        ledger.failed(&paths, "waiting", "malformed_body", 1);
        assert!(ledger.quarantined.contains_key("waiting"));
        // A readable ledger is loaded as is.
        ledger.save(&paths);
        let again = Ledger::load(&paths);
        assert!(again.quarantined.contains_key("waiting"));
        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn quarantine_keeps_only_the_newest_receipts() {
        let state = dir("keep");
        let paths = Paths::new(&state);
        for i in 0..25 {
            spool_file(&paths, "bad", &format!("{i:03}"));
        }
        isolate(&paths.raw.join("bad"), &paths.quarantine.join("bad")).unwrap();
        let kept = fs::read_dir(paths.quarantine.join("bad")).unwrap().count();
        assert_eq!(kept, 2 * QUARANTINE_KEEP);
        assert!(paths.quarantine.join("bad/024.body").is_file());
        assert!(!paths.quarantine.join("bad/000.body").exists());
        let _ = fs::remove_dir_all(&state);
    }
}
