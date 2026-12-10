//! Publication revisions arriving in quick succession while playout runs in
//! real time must not disturb the media timeline (04 "Retraction": swap the
//! rundown atomically). A new encoder epoch is what makes the transmitter
//! reconnect, so `media_epoch` staying 1 means the stream was never cut.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn revisions_in_quick_succession_never_restart_the_encoder() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("revisions");
    let _ = std::fs::remove_dir_all(&dir);
    let state = dir.join("state");
    std::fs::create_dir_all(state.join("publication")).unwrap();
    let fixture = repo_root().join("crates/renderer/tests/fixtures/publication.json");
    let mut publication: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture).unwrap()).unwrap();
    let current = state.join("publication/current.json");
    std::fs::write(&current, serde_json::to_vec(&publication).unwrap()).unwrap();
    let start = publication["created_unix"].as_u64().unwrap() + 60;

    // 90 s leaves room for the last revision's compile in this debug build
    // (4-10 s a block, slower on a loaded test run; a release build takes
    // under a quarter of a second).
    let log = std::fs::File::create(dir.join("playout.log")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_station-playout"))
        .arg("--config")
        .arg(repo_root())
        .arg("--state")
        .arg(&state)
        .args(["--encoder", "x264", "--duration-seconds", "90"])
        .args(["--start-unix", &start.to_string()])
        .arg("--output-file")
        .arg(dir.join("out.flv"))
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();

    // Wait until playout reports LIVE (self-test and the probe encode take
    // longer on a loaded machine), then publish six revisions, each a
    // second or two after the last: every one is compiled into the block on
    // air while frames keep going out.
    let deadline = std::time::Instant::now() + Duration::from_secs(90);
    while !std::fs::read_to_string(dir.join("playout.log"))
        .unwrap_or_default()
        .contains("life cycle: LIVE")
    {
        assert!(
            std::time::Instant::now() < deadline,
            "playout never went live"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(2));
    let first = publication["revision"].as_u64().unwrap();
    for n in 1..=6 {
        publication["revision"] = (first + n).into();
        let headline = format!("Synthetic revision {n}");
        publication["views"]["bulletins"][0]["headline"] = headline.into();
        std::fs::write(&current, serde_json::to_vec(&publication).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(1_500));
    }
    let status = child.wait().unwrap();
    let text = std::fs::read_to_string(dir.join("playout.log")).unwrap();
    assert!(status.success(), "{text}");
    let stats: serde_json::Value = serde_json::from_str(
        text.lines()
            .rev()
            .find(|l| l.starts_with('{'))
            .expect("a stats line"),
    )
    .unwrap();
    let s = &stats["stats"];
    assert!(
        s["revision_compiled"].as_u64().unwrap() > first,
        "no revision was compiled: {text}"
    );
    assert_eq!(s["media_epoch"], 1, "{text}");
    assert_eq!(s["timeline_epochs"], 0, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
