//! Shared plumbing for the integration tests: locating tools, building the
//! sibling `station-playout` binary, and running a fake ingest.
//!
//! Nothing here touches a network beyond 127.0.0.1.
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A key that exists only in these tests. Distinctive so its absence from
/// logs can be asserted.
pub const TEST_KEY: &str = "live_000000_LOOPBACKTESTKEYdoNotUse";

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

pub fn tool(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("`{name}` not found on PATH; these tests need FFmpeg installed"))
}

pub fn transmitter_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_station-transmitter"))
}

/// `station-playout` lives in the sibling crate. Build it into the same
/// target directory (a no-op when it is fresh) and return its path.
pub fn playout_bin() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let ours = transmitter_bin();
        let profile_dir = ours.parent().unwrap();
        let target_dir = profile_dir.parent().unwrap();
        let mut build = Command::new(env!("CARGO"));
        build
            .current_dir(repo_root())
            .args([
                "build",
                "--quiet",
                "-p",
                "station-media",
                "--bin",
                "station-playout",
                "--target-dir",
            ])
            .arg(target_dir);
        if profile_dir.file_name().is_some_and(|n| n == "release") {
            build.arg("--release");
        }
        let status = build.status().expect("run cargo build for station-playout");
        assert!(status.success(), "building station-playout failed");
        let bin = profile_dir.join("station-playout");
        assert!(bin.is_file(), "{} was not built", bin.display());
        bin
    })
    .clone()
}

/// A fresh working directory under the target tmp dir.
pub fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tx-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("state")).unwrap();
    dir
}

/// A loopback port no other test in this binary has been given, chosen below
/// the ephemeral ranges (Linux 32768+, macOS 49152+). An ephemeral port can
/// be the local end of another test's outgoing connection, which makes the
/// listening probe report a fake ingest that never bound.
pub fn free_port() -> u16 {
    static NEXT: Mutex<Option<u16>> = Mutex::new(None);
    let mut next = NEXT.lock().unwrap();
    // Spread concurrent test binaries apart by process id.
    let mut port = next.unwrap_or(20_000 + u16::try_from(std::process::id() % 1_000).unwrap() * 10);
    loop {
        port = if port >= 32_000 { 20_000 } else { port + 1 };
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            *next = Some(port);
            return port;
        }
    }
}

fn port_is_listening(port: u16) -> bool {
    // Binding fails while someone else listens. Connecting instead would use
    // up the fake ingest's single accept.
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

pub fn wait_for(what: &str, limit: Duration, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + limit;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Kills the child when dropped so a failed assertion leaves nothing behind.
pub struct Proc {
    pub child: Child,
    pub log: PathBuf,
}

impl Proc {
    pub fn spawn(mut command: Command, log: &Path) -> Self {
        let file = std::fs::File::create(log).unwrap();
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(file)
            .spawn()
            .expect("spawn");
        Self {
            child,
            log: log.to_path_buf(),
        }
    }

    pub fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    pub fn signal(&self, signal: libc::c_int) {
        // SAFETY: sending a signal to a child process we own and have not reaped.
        unsafe {
            libc::kill(libc::pid_t::try_from(self.child.id()).unwrap(), signal);
        }
    }

    /// Wait for exit; panics if it takes longer than `limit`.
    pub fn wait(&mut self, limit: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "process did not exit in time; log:\n{}",
                self.log_text()
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `ffmpeg -listen 1` as a stand-in ingest: plain RTMP on loopback, accepts
/// one publisher, copies what it receives into `output`.
pub fn fake_ingest(port: u16, publish_name: &str, output: &Path, log: &Path) -> Proc {
    let mut command = Command::new(tool("ffmpeg"));
    command
        .args(["-nostdin", "-v", "error", "-f", "flv", "-listen", "1", "-i"])
        .arg(format!("rtmp://127.0.0.1:{port}/app/{publish_name}"))
        .args(["-c", "copy", "-f", "flv", "-y"])
        .arg(output);
    let mut proc = Proc::spawn(command, log);
    // `-listen 1` closes its listening socket once it accepts, and a
    // reconnecting transmitter can be accepted before the first probe runs.
    // ffmpeg creates the output only after accepting, so either sign is ready.
    wait_for("fake ingest to listen", Duration::from_secs(30), || {
        if let Some(status) = proc.child.try_wait().unwrap() {
            panic!("fake ingest exited ({status}); log:\n{}", proc.log_text());
        }
        port_is_listening(port) || output.exists()
    });
    proc
}

/// A config directory whose allow-list has one entry, `local`, pointing at
/// the given loopback port.
pub fn local_config(dir: &Path, scheme: &str, port: u16) -> PathBuf {
    let config = dir.join("cfg");
    std::fs::create_dir_all(config.join("config")).unwrap();
    std::fs::create_dir_all(config.join("production")).unwrap();
    std::fs::copy(
        repo_root().join("production/transmission-profile.json"),
        config.join("production/transmission-profile.json"),
    )
    .unwrap();
    std::fs::write(
        config.join("config/transmission.json"),
        format!(
            r#"{{"version":1,"default_ingest":"local","ingests":[{{"id":"local","url":"{scheme}://127.0.0.1:{port}/app"}}]}}"#
        ),
    )
    .unwrap();
    config
}

pub fn write_key(dir: &Path, mode: u32) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("stream-key");
    std::fs::write(&path, format!("{TEST_KEY}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    path
}

pub fn transmitter(dir: &Path, args: &[&str]) -> Proc {
    let mut command = Command::new(transmitter_bin());
    command
        .arg("--state")
        .arg(dir.join("state"))
        .args(args)
        .env_remove("CREDENTIALS_DIRECTORY");
    Proc::spawn(command, &dir.join("transmitter.log"))
}

pub fn wait_for_socket(dir: &Path, proc: &mut Proc) {
    let socket = dir.join("state/run/transmit.sock");
    wait_for("transmitter socket", Duration::from_secs(10), || {
        if let Some(status) = proc.child.try_wait().unwrap() {
            panic!("transmitter exited early ({status}):\n{}", proc.log_text());
        }
        socket.exists()
    });
}

pub fn playout(dir: &Path, args: &[&str]) -> Proc {
    let mut command = Command::new(playout_bin());
    command
        .arg("--config")
        .arg(repo_root())
        .arg("--state")
        .arg(dir.join("state"))
        .args(["--source", "test", "--encoder", "x264"])
        .args(args);
    Proc::spawn(command, &dir.join("playout.log"))
}

pub fn health(dir: &Path) -> serde_json::Value {
    let path = dir.join("state/run/transmitter-health.json");
    serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
    )
    .unwrap()
}

pub struct Packet {
    pub video: bool,
    pub dts: f64,
    pub pts: f64,
    pub key: bool,
}

pub fn ffprobe_json(file: &Path, args: &[&str]) -> serde_json::Value {
    let out = Command::new(tool("ffprobe"))
        .args(["-v", "error", "-of", "json"])
        .args(args)
        .arg(file)
        .output()
        .expect("run ffprobe");
    assert!(
        out.status.success(),
        "ffprobe {}: {}",
        file.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

pub fn packets(file: &Path) -> Vec<Packet> {
    let json = ffprobe_json(
        file,
        &["-show_entries", "packet=codec_type,pts_time,dts_time,flags"],
    );
    json["packets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| Packet {
            video: p["codec_type"] == "video",
            dts: p["dts_time"].as_str().unwrap().parse().unwrap(),
            pts: p["pts_time"].as_str().unwrap().parse().unwrap(),
            key: p["flags"].as_str().unwrap().starts_with('K'),
        })
        .collect()
}

/// Decode the whole file and return anything `FFmpeg` complained about.
pub fn decode_errors(file: &Path) -> String {
    let out = Command::new(tool("ffmpeg"))
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-f", "null", "-"])
        .output()
        .expect("run ffmpeg");
    assert!(out.status.success(), "decode of {} failed", file.display());
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Assert the usual properties of a received stream and return
/// (video packets, audio packets, video duration in seconds).
pub fn check_received(file: &Path) -> (usize, usize, f64) {
    let json = ffprobe_json(file, &["-show_streams"]);
    let streams = json["streams"].as_array().unwrap();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("video stream");
    let audio = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .expect("audio stream");
    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["profile"], "High");
    assert_eq!(
        (video["width"].as_u64(), video["height"].as_u64()),
        (Some(1920), Some(1080))
    );
    assert_eq!(video["pix_fmt"], "yuv420p");
    assert_eq!(video["r_frame_rate"], "30/1");
    assert_eq!(audio["codec_name"], "aac");
    assert_eq!(audio["sample_rate"], "48000");
    assert_eq!(audio["channels"], 2);

    let all = packets(file);
    let video: Vec<&Packet> = all.iter().filter(|p| p.video).collect();
    let audio: Vec<&Packet> = all.iter().filter(|p| !p.video).collect();
    assert!(video[0].key, "the received stream starts on a keyframe");
    assert!(
        video[0].dts < 0.1,
        "timestamps are rebased to the session start, got {}",
        video[0].dts
    );
    for pair in video.windows(2) {
        assert!(
            pair[1].dts > pair[0].dts,
            "video timestamps increase: {} then {}",
            pair[0].dts,
            pair[1].dts
        );
    }
    for pair in audio.windows(2) {
        assert!(
            pair[1].dts > pair[0].dts,
            "audio timestamps increase: {} then {}",
            pair[0].dts,
            pair[1].dts
        );
    }
    let duration = video.last().unwrap().dts - video[0].dts + 1.0 / 30.0;
    (video.len(), audio.len(), duration)
}
