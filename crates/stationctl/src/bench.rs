//! `stationctl bench`: hardware acceptance for rendering (07 "Hardware
//! acceptance"). Runs `station-render bench` and fails when its p99 frame
//! time exceeds `budgets.render_p99_ms_target` in the runtime profile.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::status::read_json;

/// The renderer's p99 in milliseconds from its `bench` report. Refuses a
/// debug build: its timings are not acceptance evidence.
pub fn parse_p99(output: &str) -> Result<f64, String> {
    if output
        .lines()
        .any(|l| l.trim_start().starts_with("profile: debug"))
    {
        return Err(
            "station-render is a debug build; its timings are not acceptance evidence".into(),
        );
    }
    let line = output
        .lines()
        .find(|l| l.trim_start().starts_with("mean "))
        .ok_or("station-render bench printed no timing line")?;
    let mut words = line.split_whitespace();
    while let Some(word) = words.next() {
        if word == "p99" {
            let value = words.next().ok_or("p99 has no value")?;
            return value
                .parse()
                .map_err(|_| format!("p99 value `{value}` is not a number"));
        }
    }
    Err(format!("no p99 in `{line}`"))
}

/// `budgets.render_p99_ms_target` from `<root>/config/runtime-profile.json`.
pub fn p99_target(root: &Path) -> Result<f64, String> {
    let path = root.join("config/runtime-profile.json");
    let profile = read_json(&path).ok_or_else(|| format!("cannot read {}", path.display()))?;
    profile["budgets"]["render_p99_ms_target"]
        .as_f64()
        .ok_or_else(|| format!("{} has no budgets.render_p99_ms_target", path.display()))
}

/// Pass or fail one measurement against the target.
pub fn verdict(p99: f64, target: f64) -> Result<String, String> {
    let line = format!("render p99 {p99:.3} ms, target {target} ms");
    if p99 > target {
        Err(format!("{line}: ABOVE TARGET"))
    } else {
        Ok(format!("{line}: ok"))
    }
}

fn default_render() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate stationctl: {e}"))?;
    Ok(exe.with_file_name("station-render"))
}

pub fn run(root: &Path, render: Option<&Path>, frames: Option<u64>) -> Result<(), String> {
    let target = p99_target(root)?;
    let render = match render {
        Some(path) => path.to_path_buf(),
        None => default_render()?,
    };
    let mut command = Command::new(&render);
    command.arg("--config").arg(root).arg("bench");
    if let Some(frames) = frames {
        command.arg("--frames").arg(frames.to_string());
    }
    let output = command
        .output()
        .map_err(|e| format!("cannot run {}: {e}", render.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    print!("{stdout}");
    if !output.status.success() {
        return Err(format!(
            "{} bench failed ({}): {}",
            render.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let line = verdict(parse_p99(&stdout)?, target)?;
    println!("{line}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "profile: release\n\
        frames: 600 of block 3 (12 scenes, 4 static pages rendered)\n\
        mean 4.100 ms  p50 3.900 ms  p99 9.250 ms  p99.9 12.000 ms  max 13.000 ms (frame 7)\n\
        frames over 33.3 ms: 0\n";

    #[test]
    fn parses_p99_from_the_bench_report() {
        assert!((parse_p99(REPORT).unwrap() - 9.25).abs() < f64::EPSILON);
    }

    #[test]
    fn refuses_reports_without_p99_or_from_debug_builds() {
        assert!(parse_p99("profile: release\nframes: 1\n").is_err());
        assert!(parse_p99("mean 1.0 ms  p50 1.0 ms  max 2.0 ms\n").is_err());
        let debug = REPORT.replace(
            "profile: release",
            "profile: debug (timings not representative)",
        );
        assert!(parse_p99(&debug).unwrap_err().contains("debug build"));
    }

    #[test]
    fn verdict_fails_above_the_target() {
        assert!(verdict(24.9, 25.0).is_ok());
        assert!(verdict(25.0, 25.0).is_ok());
        assert!(verdict(25.1, 25.0).unwrap_err().contains("ABOVE TARGET"));
    }

    #[test]
    fn reads_the_shipped_target() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!((p99_target(&root).unwrap() - 25.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_failing_renderer_fails_the_bench() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let err = run(&root, Some(Path::new("/nonexistent/station-render")), None).unwrap_err();
        assert!(err.contains("cannot run"));
    }
}
