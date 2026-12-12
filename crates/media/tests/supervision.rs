//! Supervision of the real `ffmpeg` child, exercised through the binary:
//! encoder crash and restart, restart budget, signals, and the start-up
//! encoder probe.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use station_media::ffmpeg::{self, FfmpegConfig, VideoEncoder};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn tool(name: &str) -> PathBuf {
    ffmpeg::resolve_executable(None, name)
        .unwrap_or_else(|err| panic!("{err}. These tests need FFmpeg installed."))
}

fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sup-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn spawn_playout(dir: &Path, args: &[&str]) -> Child {
    let log = std::fs::File::create(dir.join("playout.log")).unwrap();
    Command::new(env!("CARGO_BIN_EXE_station-playout"))
        .arg("--config")
        .arg(repo_root())
        .arg("--state")
        .arg(dir.join("state"))
        .args(["--source", "test", "--encoder", "x264"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(log)
        .spawn()
        .expect("spawn station-playout")
}

fn wait(child: &mut Child, limit: Duration) -> std::process::ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("station-playout did not exit within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn log(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("playout.log")).unwrap()
}

fn final_stats(dir: &Path) -> serde_json::Value {
    let text = log(dir);
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .expect("a stats line on stderr");
    serde_json::from_str(line).unwrap()
}

fn video_frames(file: &Path) -> u64 {
    let out = Command::new(tool("ffprobe"))
        .args(["-v", "error", "-count_packets", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
        .arg(file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches(',')
        .parse()
        .unwrap()
}

fn child_ffmpeg_pids(parent: u32) -> Vec<i32> {
    let out = Command::new("pgrep")
        .args(["-P", &parent.to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

fn profile() -> station_contracts::TransmissionProfile {
    let text =
        std::fs::read_to_string(repo_root().join(station_contracts::TRANSMISSION_PATH)).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn probe_encode_accepts_x264_here_and_rejects_an_encoder_that_cannot_work() {
    let ffmpeg_path = tool("ffmpeg");
    let x264 = FfmpegConfig::from_profile(&ffmpeg_path, VideoEncoder::X264, &profile()).unwrap();
    ffmpeg::probe(&x264).expect("x264 probe encode");

    // VA-API pointed at a device that does not exist must fail the probe (on
    // every platform), which is what makes `--encoder auto` fall back.
    let mut vaapi =
        FfmpegConfig::from_profile(&ffmpeg_path, VideoEncoder::Vaapi, &profile()).unwrap();
    vaapi.vaapi_device = PathBuf::from("/nonexistent/renderD128");
    let err = ffmpeg::probe(&vaapi).expect_err("probe must fail without a device");
    println!("vaapi probe on this machine fails as expected: {err}");
}

#[test]
fn killed_encoder_is_restarted_with_a_new_epoch() {
    let dir = workdir("kill");
    let out = dir.join("out.flv");
    let mut child = spawn_playout(
        &dir,
        &[
            "--duration-seconds",
            "8",
            "--output-file",
            out.to_str().unwrap(),
        ],
    );
    // Kill once the first encoder has written more than a second of video
    // (4.5 Mb/s), not after a fixed sleep: a loaded runner starts it later.
    let started = Instant::now();
    while std::fs::metadata(&out).map_or(0, |m| m.len()) < 1_000_000 {
        assert!(
            started.elapsed() < Duration::from_millis(4500),
            "{}",
            log(&dir)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let pids = child_ffmpeg_pids(child.id());
    assert_eq!(pids.len(), 1, "one ffmpeg child expected, found {pids:?}");
    // SAFETY: signalling a process we just looked up as our grandchild.
    unsafe {
        libc::kill(pids[0], libc::SIGKILL);
    }
    let status = wait(&mut child, Duration::from_secs(30));
    assert!(status.success(), "{}", log(&dir));

    let stats = final_stats(&dir);
    let s = &stats["stats"];
    assert_eq!(s["encoder_restarts"], 1);
    assert_eq!(s["media_epoch"], 2);
    assert_eq!(s["ticks"], 240, "the clock never stopped");
    assert_eq!(s["planned_rotations"], 0);
    let text = log(&dir);
    assert!(
        text.contains("encoder write failed") && text.contains("restarting in 500 ms"),
        "{text}"
    );

    // Each epoch is a file of its own; both are valid and start on a keyframe.
    let second = dir.join("out.epoch2.flv");
    let (first_frames, second_frames) = (video_frames(&out), video_frames(&second));
    assert!(first_frames >= 30, "{first_frames}");
    assert!(second_frames >= 90, "{second_frames}");
    // Frames lost: those inside the dead encoder, plus the 0.5 s backoff.
    let lost = 240 - i64::try_from(first_frames + second_frames).unwrap();
    assert!(
        (0..=60).contains(&lost),
        "{lost} frames lost across the restart"
    );
    println!(
        "encoder kill: epoch 1 kept {first_frames} frames, epoch 2 has {second_frames}; {lost} of 240 lost across the \
         restart (discarded while down: {}, dropped at the queue: {})",
        s["frames_discarded_encoder_down"], s["frames_dropped"]
    );
}

#[test]
fn an_encoder_that_cannot_work_fails_the_self_test_before_any_output() {
    // The restart budget itself is covered by the supervisor's unit tests;
    // a broken encoder never gets that far, because the probe encode is part
    // of the self-test that holds back the sink.
    let dir = workdir("budget");
    // `false` starts and exits at once: every write to it fails.
    let broken = ["/usr/bin/false", "/bin/false"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .expect("false(1)");
    let out = dir.join("out.flv");
    let mut child = spawn_playout(
        &dir,
        &["--ffmpeg", broken, "--output-file", out.to_str().unwrap()],
    );
    let status = wait(&mut child, Duration::from_secs(30));
    assert_eq!(status.code(), Some(1), "{}", log(&dir));
    let text = log(&dir);
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {text}"))
    };
    assert!(at("life cycle: BOOT") < at("life cycle: SELF_TEST"));
    assert!(text.contains("fatal: ffmpeg probe encode failed"), "{text}");
    assert!(
        !text.contains("OFFLINE_READY") && !text.contains("life cycle: LIVE"),
        "{text}"
    );
    assert!(!out.exists(), "no output before the self-test passes");
    let health: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("state/playout/health.json")).unwrap())
            .unwrap();
    assert_eq!(health["lifecycle"], "self_test");
}

#[test]
fn sigterm_finishes_the_stream_and_exits_cleanly() {
    let dir = workdir("sigterm");
    let out = dir.join("out.flv");
    let mut child = spawn_playout(&dir, &["--output-file", out.to_str().unwrap()]);
    std::thread::sleep(Duration::from_millis(2500));
    // SAFETY: signalling our own child.
    unsafe {
        libc::kill(i32::try_from(child.id()).unwrap(), libc::SIGTERM);
    }
    let asked = Instant::now();
    let status = wait(&mut child, Duration::from_secs(20));
    assert!(status.success(), "{}", log(&dir));
    assert!(log(&dir).contains("stopped cleanly: termination signal"));
    let stats = final_stats(&dir);
    assert_eq!(stats["state"], "stopped");
    // Everything handed to the encoder before the signal is in the file.
    let frames = video_frames(&out);
    assert_eq!(frames, stats["stats"]["frames_sent"].as_u64().unwrap());
    assert!(frames >= 30);
    assert!(
        child_ffmpeg_pids(child.id()).is_empty(),
        "no encoder left behind"
    );
    // The health file says the same.
    let health: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("state/playout/health.json")).unwrap())
            .unwrap();
    assert_eq!(health["state"], "stopped");
    assert_eq!(
        health["stats"]["frames_sent"],
        stats["stats"]["frames_sent"]
    );
    println!(
        "sigterm: exited {:.2} s after the signal with all {frames} frames flushed",
        asked.elapsed().as_secs_f64()
    );
}
