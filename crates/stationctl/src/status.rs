//! `stationctl status`: publication, sources, queues, playout, disk,
//! transmitter and control flags, read from `--state` (07 "Health and failure
//! behavior": local structured metrics). Missing data reads as unknown.

use std::path::Path;

use crate::sources;

pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// One line per source the parser runner has quarantined
/// (`<state>/parsers/quarantine.json`), soonest release first.
pub fn quarantine_lines(state: &Path, now: i64) -> Vec<String> {
    let Some(serde_json::Value::Object(sources)) =
        read_json(&state.join("parsers/quarantine.json"))
    else {
        return Vec::new();
    };
    let mut rows: Vec<(i64, String)> = sources
        .iter()
        .map(|(source, q)| {
            let until = q["until_unix"].as_i64().unwrap_or(0);
            let line = format!(
                "QUARANTINED {source}: {} consecutive failures (last: {}), releases in {} min",
                q["failures"],
                q["reason"].as_str().unwrap_or("?"),
                (until - now).max(0) / 60
            );
            (until, line)
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, line)| line).collect()
}

fn age(now: i64, v: &serde_json::Value, key: &str) -> String {
    match v[key].as_i64() {
        Some(t) => format!("{} s ago", now - t),
        None => "unknown".into(),
    }
}

/// The publication line. A publication without `valid_until_unix` has
/// unknown validity; it is not reported as expired.
pub fn publication_line(state: &Path, now: i64) -> String {
    let Some(p) = read_json(&state.join("publication/current.json")) else {
        return "none (playout is on fallbacks)".into();
    };
    let validity = match p["valid_until_unix"].as_i64() {
        Some(valid) if now < valid => "current".to_string(),
        Some(_) => "EXPIRED (playout is on fallbacks)".to_string(),
        None => "validity unknown (no valid_until_unix)".to_string(),
    };
    let airing = read_json(&state.join("export/airing.json")).map_or_else(String::new, |a| {
        format!(
            "; export airing status {}",
            a["status"].as_str().unwrap_or("unknown")
        )
    });
    format!(
        "revision {}, lag {} (created), {validity}{airing}",
        p["revision"],
        age(now, &p, "created_unix")
    )
}

/// `missed_frame_fraction_max` from `<root>/config/runtime-profile.json`.
pub fn missed_frame_target(root: &Path) -> Result<f64, String> {
    let path = root.join("config/runtime-profile.json");
    let profile = read_json(&path).ok_or_else(|| format!("cannot read {}", path.display()))?;
    profile["budgets"]["missed_frame_fraction_max"]
        .as_f64()
        .ok_or_else(|| {
            format!(
                "{} has no budgets.missed_frame_fraction_max",
                path.display()
            )
        })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "frame counters stay far below 2^52 (a year at 30 fps is about 9.5e8 frames)"
)]
fn late_fraction(late: u64, rendered: u64) -> f64 {
    late as f64 / rendered as f64
}

/// Rendered and late frames against the profile's missed-frame budget.
/// Playout's health file carries counters, not render-time percentiles.
pub fn render_line(health: &serde_json::Value, target: &Result<f64, String>) -> String {
    let s = &health["stats"];
    let (Some(rendered), Some(late)) = (s["frames_rendered"].as_u64(), s["frames_late"].as_u64())
    else {
        return "frame counters unknown".into();
    };
    let budget = match target {
        Ok(max) => format!("budget {max}"),
        Err(e) => format!("budget unknown ({e})"),
    };
    if rendered == 0 {
        return format!("rendered 0, late {late}, late fraction unknown, {budget}");
    }
    let fraction = late_fraction(late, rendered);
    let verdict = match target {
        Ok(max) if fraction > *max => ", OVER BUDGET",
        _ => "",
    };
    format!("rendered {rendered}, late {late}, late fraction {fraction:.5}, {budget}{verdict}")
}

/// Used percentage and free bytes of the filesystem holding `state`.
pub fn disk_line(state: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(state.as_os_str().as_bytes()) else {
        return "unknown (state path contains NUL)".into();
    };
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is a valid NUL-terminated string and `stat` points to
    // writable memory of the right type; statvfs initialises it on success.
    let rc = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return format!("unknown ({})", std::io::Error::last_os_error());
    }
    // SAFETY: statvfs returned 0, so it filled the structure.
    let stat = unsafe { stat.assume_init() };
    let frsize = u128::from(stat.f_frsize);
    let total = u128::from(stat.f_blocks) * frsize;
    let free = u128::from(stat.f_bfree) * frsize;
    let avail = u128::from(stat.f_bavail) * frsize;
    let used = total - free;
    // Same measure as df and station-disk-watermark: used / (used + available).
    if used + avail == 0 {
        return "unknown (filesystem reports no capacity)".into();
    }
    format!(
        "{}.{}% used, {avail} bytes available",
        used * 100 / (used + avail),
        used * 1000 / (used + avail) % 10
    )
}

/// Why playout is degraded or recovering; "clean" when nothing is wrong.
fn continuity_line(health: &serde_json::Value) -> String {
    let Some(reasons) = health["continuity_reasons"].as_array() else {
        return "unknown (not reported)".to_string();
    };
    let reasons: Vec<&str> = reasons
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    if reasons.is_empty() {
        "clean".to_string()
    } else {
        reasons.join(", ")
    }
}

/// The live programme meter; a reading not yet available shows as "-".
fn loudness_line(meter: &serde_json::Value) -> String {
    let field = |name: &str| {
        meter[name]
            .as_f64()
            .map_or_else(|| "-".to_string(), |v| format!("{v:.1}"))
    };
    format!(
        "short-term {} integrated {} LUFS (target {}), true peak {} dBTP, trim {} dB",
        field("short_term_lufs"),
        field("integrated_lufs"),
        field("target_lufs"),
        field("true_peak_dbtp"),
        field("programme_trim_db")
    )
}

pub fn print(state: &Path, root: &Path, now: u64) {
    let now = now.cast_signed();
    println!("publication  {}", publication_line(state, now));
    for line in sources::source_lines(state, now) {
        println!("sources      {line}");
    }
    println!("queues       {}", sources::queue_line(state));
    match read_json(&state.join("playout/health.json")) {
        Some(h) => {
            let s = &h["stats"];
            println!(
                "playout      {} [{}] ({}), updated {}, block {} frame {}, late {} repeated {} dropped {} restarts {}",
                h["state"].as_str().unwrap_or("?"),
                h["lifecycle"].as_str().unwrap_or("?"),
                h["encoder"].as_str().unwrap_or("?"),
                age(now, &h, "updated_unix"),
                s["block_index"],
                s["frame_in_block"],
                s["frames_late"],
                s["frames_repeated"],
                s["frames_dropped"],
                s["encoder_restarts"]
            );
            println!(
                "render       {}",
                render_line(&h, &missed_frame_target(root))
            );
            println!("continuity   {}", continuity_line(&h));
            println!("loudness     {}", loudness_line(&h["loudness"]));
        }
        None => println!("playout      no health file"),
    }
    let quarantined = quarantine_lines(state, now);
    if quarantined.is_empty() {
        println!("parsers      no source quarantined");
    }
    for line in quarantined {
        println!("parsers      {line}");
    }
    println!("disk         {}", disk_line(state));
    match read_json(&state.join("run/transmitter-health.json")) {
        Some(h) => println!("transmitter  {h}"),
        None => println!("transmitter  no health file"),
    }
    let flags: Vec<&str> = ["stop", "mute", "force-fallback", "pause-publication"]
        .into_iter()
        .filter(|flag| state.join("control").join(flag).exists())
        .collect();
    println!(
        "controls     {}",
        if flags.is_empty() {
            "none set".into()
        } else {
            flags.join(", ")
        }
    );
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
    fn status_lists_quarantined_sources() {
        let state = temp("q");
        std::fs::create_dir_all(state.join("parsers")).unwrap();
        assert_eq!(quarantine_lines(&state, 0), Vec::<String>::new());
        std::fs::write(
            state.join("parsers/quarantine.json"),
            r#"{"feed-b":{"since_unix":0,"until_unix":7200,"failures":3,"reason":"parser crash"},
                "feed-a":{"since_unix":0,"until_unix":3600,"failures":4,"reason":"malformed_body"}}"#,
        )
        .unwrap();
        let lines = quarantine_lines(&state, 600);
        assert_eq!(
            lines,
            [
                "QUARANTINED feed-a: 4 consecutive failures (last: malformed_body), releases in 50 min",
                "QUARANTINED feed-b: 3 consecutive failures (last: parser crash), releases in 110 min",
            ]
        );
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn publication_validity_is_unknown_without_valid_until() {
        let state = temp("pub");
        assert_eq!(
            publication_line(&state, 100),
            "none (playout is on fallbacks)"
        );
        std::fs::create_dir_all(state.join("publication")).unwrap();
        let current = state.join("publication/current.json");
        std::fs::write(&current, r#"{"revision":4,"created_unix":40}"#).unwrap();
        assert_eq!(
            publication_line(&state, 100),
            "revision 4, lag 60 s ago (created), validity unknown (no valid_until_unix)"
        );
        std::fs::write(
            &current,
            r#"{"revision":4,"created_unix":40,"valid_until_unix":90}"#,
        )
        .unwrap();
        std::fs::create_dir_all(state.join("export")).unwrap();
        std::fs::write(state.join("export/airing.json"), r#"{"status":"stale"}"#).unwrap();
        assert_eq!(
            publication_line(&state, 100),
            "revision 4, lag 60 s ago (created), EXPIRED (playout is on fallbacks); export airing status stale"
        );
        let _ = std::fs::remove_dir_all(&state);
    }

    #[test]
    fn render_line_compares_late_fraction_with_budget() {
        let health = serde_json::json!({"stats":{"frames_rendered":10000,"frames_late":20}});
        assert_eq!(
            render_line(&health, &Ok(0.001)),
            "rendered 10000, late 20, late fraction 0.00200, budget 0.001, OVER BUDGET"
        );
        assert_eq!(
            render_line(&health, &Err("cannot read x".into())),
            "rendered 10000, late 20, late fraction 0.00200, budget unknown (cannot read x)"
        );
        assert_eq!(
            render_line(&serde_json::json!({}), &Ok(0.001)),
            "frame counters unknown"
        );
    }

    #[test]
    fn continuity_and_loudness_lines_read_playout_health() {
        let health = serde_json::json!({
            "lifecycle": "degraded",
            "continuity_reasons": ["slate", "encoder_down"],
            "loudness": {"short_term_lufs": -18.04, "integrated_lufs": null,
                         "target_lufs": -18.0, "true_peak_dbtp": -2.3, "programme_trim_db": 0.5},
        });
        assert_eq!(continuity_line(&health), "slate, encoder_down");
        assert_eq!(
            continuity_line(&serde_json::json!({"continuity_reasons": []})),
            "clean"
        );
        assert_eq!(
            continuity_line(&serde_json::json!({})),
            "unknown (not reported)"
        );
        assert_eq!(
            loudness_line(&health["loudness"]),
            "short-term -18.0 integrated - LUFS (target -18.0), true peak -2.3 dBTP, trim 0.5 dB"
        );
    }

    #[test]
    fn missed_frame_target_reads_the_shipped_profile() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!((missed_frame_target(&root).unwrap() - 0.001).abs() < f64::EPSILON);
        assert!(missed_frame_target(Path::new("/nonexistent")).is_err());
    }

    #[test]
    fn disk_line_reports_usage_or_the_error() {
        assert!(disk_line(&std::env::temp_dir()).contains("% used"));
        assert!(disk_line(Path::new("/nonexistent/stationctl")).starts_with("unknown ("));
    }
}
