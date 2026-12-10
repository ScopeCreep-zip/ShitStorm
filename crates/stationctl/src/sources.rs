//! Acquisition and queue metrics for `stationctl status` (07 "Health and
//! failure behavior": source age, failures, queue depth). Everything here is
//! read-only; an absent or unreadable file is reported as such, never as zero.

use std::path::Path;

/// Seconds since the Unix epoch for the broker's `YYYY-MM-DDTHH:MM:SSZ`
/// timestamps (`crates/acquisition/src/timeutil.rs`). Anything else is `None`.
pub fn parse_utc(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let num = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        if part.bytes().all(|c| c.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // Days from 1970-01-01 in the proleptic Gregorian calendar (H. Hinnant's
    // days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

fn age(now: i64, value: &serde_json::Value) -> String {
    match value.as_str() {
        None => "never".into(),
        Some(text) => match parse_utc(text) {
            Some(t) => format!("{} s ago", now - t),
            None => format!("unparseable time `{text}`"),
        },
    }
}

/// One line per source in `acquisition/cursors.json`.
pub fn source_lines(state: &Path, now: i64) -> Vec<String> {
    let path = state.join("acquisition/cursors.json");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return vec!["no cursor file (broker has not run)".into()];
        }
        Err(e) => return vec![format!("cannot read {}: {e}", path.display())],
    };
    let file: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => return vec![format!("cannot parse {}: {e}", path.display())],
    };
    let Some(sources) = file["sources"].as_object() else {
        return vec![format!("{} has no `sources` object", path.display())];
    };
    if sources.is_empty() {
        return vec!["no source polled yet".into()];
    }
    sources
        .iter()
        .map(|(id, c)| {
            let failure = c["last_failure"]
                .as_str()
                .map_or_else(String::new, |f| format!(" (last: {f})"));
            let backoff = match c["backoff_until"].as_str() {
                None => String::new(),
                Some(until) => match parse_utc(until) {
                    Some(t) if t > now => format!(", backing off {} s more", t - now),
                    Some(_) => String::new(),
                    None => format!(", unparseable backoff `{until}`"),
                },
            };
            format!(
                "{id}: last success {}, {} consecutive failures{failure}{backoff}",
                age(now, &c["last_success_at"]),
                c["consecutive_failures"]
                    .as_u64()
                    .map_or_else(|| "unknown".into(), |n| n.to_string())
            )
        })
        .collect()
}

/// Entries in `dir` whose names end in one of `suffixes` (in-progress `.tmp`
/// names never match). `None` when the directory cannot be read.
fn count(dir: &Path, suffixes: &[&str]) -> Option<usize> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut n = 0;
    for entry in entries {
        let name = entry.ok()?.file_name();
        let name = name.to_string_lossy();
        if suffixes.iter().any(|s| name.ends_with(s)) {
            n += 1;
        }
    }
    Some(n)
}

/// Sum of `count` over every per-source subdirectory of `dir`.
fn count_per_source(dir: &Path, suffixes: &[&str]) -> Option<usize> {
    let mut total = 0;
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            total += count(&path, suffixes)?;
        }
    }
    Some(total)
}

fn shown(n: Option<usize>) -> String {
    n.map_or_else(|| "unknown".into(), |n| n.to_string())
}

/// One line of queue depths. A directory that cannot be read is `unknown`.
pub fn queue_line(state: &Path) -> String {
    let spool = state.join("spool");
    format!(
        "raw {} (checks {}), observations {}, rejected {}, quarantined {}, speech requests {}",
        shown(count_per_source(&spool.join("raw"), &[".receipt.json"])),
        shown(count_per_source(&spool.join("raw"), &[".check.json"])),
        shown(count(&spool.join("observations"), &[".jsonl"])),
        shown(count(&spool.join("rejected"), &[".jsonl"]).and_then(|top| {
            count_per_source(&spool.join("rejected"), &[".body"]).map(|s| top + s)
        })),
        shown(count_per_source(&spool.join("quarantine"), &[".body"])),
        shown(count(&state.join("speech/requests"), &[".json"])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("stationctl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_broker_timestamps_only() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2026-12-09T19:00:00Z"), Some(1_796_842_800));
        assert_eq!(parse_utc("2026-12-09 19:00:00Z"), None);
        assert_eq!(parse_utc("2026-13-09T19:00:00Z"), None);
        assert_eq!(parse_utc("2026-12-09T19:00:00+01:00"), None);
    }

    #[test]
    fn cursor_lines_show_age_failures_and_backoff() {
        let state = temp("cursors");
        assert_eq!(
            source_lines(&state, 0),
            ["no cursor file (broker has not run)"]
        );
        std::fs::create_dir_all(state.join("acquisition")).unwrap();
        std::fs::write(state.join("acquisition/cursors.json"), "{not json").unwrap();
        assert!(source_lines(&state, 0)[0].starts_with("cannot parse"));
        std::fs::write(
            state.join("acquisition/cursors.json"),
            r#"{"version":1,"sources":{
                "kev":{"last_success_at":"2026-12-09T18:00:00Z","consecutive_failures":0},
                "epss":{"last_success_at":null,"consecutive_failures":3,
                        "last_failure":"tls","backoff_until":"2026-12-09T19:10:00Z"}}}"#,
        )
        .unwrap();
        let now = parse_utc("2026-12-09T19:00:00Z").unwrap();
        assert_eq!(
            source_lines(&state, now),
            [
                "epss: last success never, 3 consecutive failures (last: tls), backing off 600 s more",
                "kev: last success 3600 s ago, 0 consecutive failures",
            ]
        );
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn queue_depths_count_entries_and_report_missing_dirs_as_unknown() {
        let state = temp("queues");
        assert_eq!(
            queue_line(&state),
            "raw unknown (checks unknown), observations unknown, rejected unknown, quarantined unknown, speech requests unknown"
        );
        let raw = state.join("spool/raw/kev");
        std::fs::create_dir_all(&raw).unwrap();
        for name in [
            "a.receipt.json",
            "a.body",
            "b.receipt.json.tmp",
            "c.check.json",
        ] {
            std::fs::write(raw.join(name), "").unwrap();
        }
        std::fs::create_dir_all(state.join("spool/observations")).unwrap();
        std::fs::write(state.join("spool/observations/r.jsonl"), "").unwrap();
        std::fs::create_dir_all(state.join("spool/rejected/kev")).unwrap();
        std::fs::write(state.join("spool/rejected/kev/x.body"), "").unwrap();
        std::fs::write(state.join("spool/rejected/y.jsonl"), "").unwrap();
        std::fs::create_dir_all(state.join("spool/quarantine")).unwrap();
        std::fs::create_dir_all(state.join("speech/requests")).unwrap();
        assert_eq!(
            queue_line(&state),
            "raw 1 (checks 1), observations 1, rejected 2, quarantined 0, speech requests 0"
        );
        let _ = std::fs::remove_dir_all(&state);
    }
}
