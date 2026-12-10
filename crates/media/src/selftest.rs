//! Start-up life cycle: BOOT, SELF_TEST, OFFLINE_READY, LIVE (then the
//! continuity states DEGRADED, RECOVERY and STOPPED, see `continuity`).
//!
//! Nothing reaches the transmitter until the self-test has passed: the
//! asset manifests match the files on disk, one frame renders as a real
//! picture, and an FFmpeg probe encode works. Only then are the sinks
//! created (OFFLINE_READY) and the engine started (LIVE). A failed
//! self-test ends the process non-zero; the service manager retries.

use std::path::Path;
use std::sync::atomic::Ordering;

use station_audio::library::sha256_hex;
use station_contracts::media::FrameSource;

use crate::stats::Counters;

/// Hash-pinned asset manifests, relative to the configuration root.
pub const ASSET_MANIFESTS: [&str; 3] = [
    "assets/manifest.json",
    "assets/fonts/manifest.json",
    "assets/maps/manifest.json",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Boot = 0,
    SelfTest = 1,
    OfflineReady = 2,
    Live = 3,
    Degraded = 4,
    Recovery = 5,
    Stopped = 6,
}

impl Phase {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Phase::Boot => "boot",
            Phase::SelfTest => "self_test",
            Phase::OfflineReady => "offline_ready",
            Phase::Live => "live",
            Phase::Degraded => "degraded",
            Phase::Recovery => "recovery",
            Phase::Stopped => "stopped",
        }
    }

    /// The phase a `lifecycle` counter value stands for.
    #[must_use]
    pub fn from_counter(value: u64) -> Self {
        match value {
            0 => Phase::Boot,
            1 => Phase::SelfTest,
            2 => Phase::OfflineReady,
            3 => Phase::Live,
            4 => Phase::Degraded,
            5 => Phase::Recovery,
            _ => Phase::Stopped,
        }
    }
}

/// Record and log a phase change.
pub fn enter(counters: &Counters, phase: Phase) {
    counters.lifecycle.store(phase as u64, Ordering::Relaxed);
    eprintln!(
        "station-playout: life cycle: {}",
        phase.name().to_uppercase()
    );
}

/// Check every entry of every asset manifest against its file. Returns the
/// number of files verified, or every problem found.
pub fn verify_assets(root: &Path) -> Result<usize, String> {
    let mut problems = Vec::new();
    let mut verified = 0;
    for manifest in ASSET_MANIFESTS {
        let path = root.join(manifest);
        let entries: Vec<serde_json::Value> = match std::fs::read(&path)
            .map_err(|err| err.to_string())
            .and_then(|b| serde_json::from_slice(&b).map_err(|err| err.to_string()))
        {
            Ok(entries) => entries,
            Err(err) => {
                problems.push(format!("{manifest}: {err}"));
                continue;
            }
        };
        for entry in &entries {
            let (Some(file), Some(want)) = (
                entry.get("path").and_then(serde_json::Value::as_str),
                entry.get("sha256").and_then(serde_json::Value::as_str),
            ) else {
                problems.push(format!("{manifest}: an entry has no path or sha256"));
                continue;
            };
            match std::fs::read(root.join(file)) {
                Ok(bytes) if sha256_hex(&bytes).eq_ignore_ascii_case(want) => verified += 1,
                Ok(_) => problems.push(format!("{file}: sha256 does not match {manifest}")),
                Err(err) => problems.push(format!("{file}: {err}")),
            }
        }
    }
    if problems.is_empty() {
        Ok(verified)
    } else {
        Err(problems.join("; "))
    }
}

/// Render one frame and check it is a picture: fully opaque and not a
/// single flat colour.
pub fn test_render(
    source: &mut dyn FrameSource,
    block_index: u64,
    frame_in_block: u64,
    frame_bytes: usize,
) -> Result<(), String> {
    let mut frame = vec![0u8; frame_bytes];
    source.render(block_index, frame_in_block, &mut frame);
    let mut pixels = frame.as_chunks::<4>().0.iter();
    let first = pixels.next().ok_or("the test frame is empty")?;
    if frame.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
        return Err("the test frame is not opaque".into());
    }
    if pixels.all(|p| p == first) {
        return Err("the test frame is a single flat colour".into());
    }
    Ok(())
}

/// The whole self-test, in order. `probe` is the FFmpeg probe encode.
pub fn run(
    root: &Path,
    source: &mut dyn FrameSource,
    position: (u64, u64),
    frame_bytes: usize,
    probe: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let assets = verify_assets(root).map_err(|err| format!("asset check failed: {err}"))?;
    test_render(source, position.0, position.1, frame_bytes)
        .map_err(|err| format!("test render failed: {err}"))?;
    probe().map_err(|err| format!("ffmpeg probe encode failed: {err}"))?;
    eprintln!(
        "station-playout: self-test passed: {assets} assets verified, test render and probe encode good"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat(u8);

    impl FrameSource for Flat {
        fn render(&mut self, _: u64, frame: u64, out: &mut [u8]) {
            out.fill(self.0);
            if frame > 0 {
                out[0] = 0;
            }
        }
    }

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_shipped_assets_verify_and_a_tampered_tree_does_not() {
        assert!(verify_assets(&root()).unwrap() > 0);
        let dir = std::env::temp_dir().join(format!("selftest-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets/fonts")).unwrap();
        std::fs::create_dir_all(dir.join("assets/maps")).unwrap();
        std::fs::write(dir.join("a.bin"), b"changed").unwrap();
        let entry = |p: &str| {
            format!(
                r#"[{{"path":"{p}","sha256":"{}"}}]"#,
                sha256_hex(b"original")
            )
        };
        std::fs::write(dir.join("assets/manifest.json"), entry("a.bin")).unwrap();
        std::fs::write(dir.join("assets/fonts/manifest.json"), "[]").unwrap();
        let err = verify_assets(&dir).unwrap_err();
        assert!(err.contains("a.bin: sha256 does not match"), "{err}");
        assert!(err.contains("assets/maps/manifest.json"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_test_render_must_be_an_opaque_picture() {
        assert!(test_render(&mut Flat(255), 0, 1, 64).is_ok());
        assert!(
            test_render(&mut Flat(255), 0, 0, 64)
                .unwrap_err()
                .contains("flat")
        );
        assert!(
            test_render(&mut Flat(7), 0, 1, 64)
                .unwrap_err()
                .contains("opaque")
        );
    }

    #[test]
    fn each_stage_must_pass_before_the_next_runs() {
        let mut probed = false;
        let failed = run(
            Path::new("/nonexistent"),
            &mut Flat(255),
            (0, 1),
            64,
            || {
                probed = true;
                Ok(())
            },
        );
        assert!(failed.unwrap_err().starts_with("asset check failed"));
        assert!(!probed, "no probe after a failed asset check");
        let failed = run(&root(), &mut Flat(255), (0, 1), 64, || {
            Err("no encoder".into())
        });
        assert!(failed.unwrap_err().contains("no encoder"));
        assert!(run(&root(), &mut Flat(255), (0, 1), 64, || Ok(())).is_ok());
        assert_eq!(
            Phase::from_counter(Phase::OfflineReady as u64),
            Phase::OfflineReady
        );
    }
}
