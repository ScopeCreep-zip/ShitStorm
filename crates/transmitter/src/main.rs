//! `station-transmitter`: the stream key holder. Listens on the transmit
//! socket for FLV from playout and publishes it to the allow-listed ingest
//! over RTMP inside TLS. See `docs/08-runtime-layout.md`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use station_transmitter::config::TransmissionConfig;
use station_transmitter::health::HealthHandle;
use station_transmitter::key::{KeyError, StreamKey, key_path};
use station_transmitter::rtmp::RtmpDialer;
use station_transmitter::server::{Server, bind_socket};
use station_transmitter::tls;
use station_transmitter::uplink::{Uplink, UplinkConfig};

const USAGE: &str = "\
station-transmitter: publish the playout stream to the ingest

USAGE: station-transmitter [options]

  --config <dir>            directory holding config/ and production/ (default .)
  --state <dir>             state directory (default ./state)
  --socket <path>           socket to listen on (default <state>/run/transmit.sock)
  --socket-mode <octal>     mode of the socket: 600 (default) or 660 when playout runs as
                            another user and is admitted by group or ACL; see --peer-uid
  --health-file <path>      health file (default <state>/run/transmitter-health.json)
  --ingest <id>             ingest entry from config/transmission.json (default: its default_ingest)
  --stream-key-file <path>  file holding the stream key, mode 0600 or stricter
                            (default: $CREDENTIALS_DIRECTORY/stream-key)
  --dry-run                 accept and validate the stream, send nothing
  --bandwidth-test          publish with ?bandwidthtest=true (not shown live; for ingest tests)
  --peer-uid <uid>          also accept socket connections from this user id (repeatable)
  --allow-insecure-local    permit a plain rtmp:// ingest on a loopback address (tests only)
  --help

The stream key is only ever read from a file. It cannot be given as an
argument or an environment variable. With no key file this program runs in
dry-run mode.
";

/// Holds only the key file's path, never the key; `Debug` is still written
/// by hand so a future field cannot leak through a derive.
struct Args {
    config: PathBuf,
    state: PathBuf,
    socket: Option<PathBuf>,
    socket_mode: u32,
    health_file: Option<PathBuf>,
    ingest: Option<String>,
    stream_key_file: Option<PathBuf>,
    dry_run: bool,
    bandwidth_test: bool,
    peer_uids: Vec<u32>,
    allow_insecure_local: bool,
}

impl std::fmt::Debug for Args {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Args")
            .field("config", &self.config)
            .field("state", &self.state)
            .field("socket", &self.socket)
            .field("ingest", &self.ingest)
            .field(
                "stream_key_file",
                &self.stream_key_file.as_ref().map(|_| "<set>"),
            )
            .field("dry_run", &self.dry_run)
            .finish_non_exhaustive()
    }
}

fn parse_args(argv: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut args = Args {
        config: PathBuf::from("."),
        state: PathBuf::from("./state"),
        socket: None,
        socket_mode: 0o600,
        health_file: None,
        ingest: None,
        stream_key_file: None,
        dry_run: false,
        bandwidth_test: false,
        peer_uids: Vec::new(),
        allow_insecure_local: false,
    };
    let mut argv = argv;
    while let Some(flag) = argv.next() {
        let mut value = |name: &str| argv.next().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--help" | "-h" => return Ok(None),
            "--config" => args.config = value("--config")?.into(),
            "--state" => args.state = value("--state")?.into(),
            "--socket" => args.socket = Some(value("--socket")?.into()),
            "--socket-mode" => {
                let text = value("--socket-mode")?;
                args.socket_mode = match u32::from_str_radix(&text, 8) {
                    // Owner must keep access; "others" never get any.
                    Ok(mode) if mode & !0o660 == 0 && mode & 0o600 == 0o600 => mode,
                    _ => return Err(format!("--socket-mode `{text}` must be 600, 640 or 660")),
                };
            }
            "--health-file" => args.health_file = Some(value("--health-file")?.into()),
            "--ingest" => args.ingest = Some(value("--ingest")?),
            "--stream-key-file" => args.stream_key_file = Some(value("--stream-key-file")?.into()),
            "--dry-run" => args.dry_run = true,
            "--bandwidth-test" => args.bandwidth_test = true,
            "--peer-uid" => {
                let text = value("--peer-uid")?;
                args.peer_uids.push(
                    text.parse()
                        .map_err(|_| format!("bad --peer-uid `{text}`"))?,
                );
            }
            "--allow-insecure-local" => args.allow_insecure_local = true,
            "--stream-key" | "--key" => {
                // Do not echo whatever followed: it may be the key.
                return Err("the stream key cannot be passed on the command line; use --stream-key-file <path>".into());
            }
            other if other.starts_with("--stream-key=") || other.starts_with("--key=") => {
                return Err("the stream key cannot be passed on the command line; use --stream-key-file <path>".into());
            }
            other if other.starts_with("--") => return Err(format!("unknown option `{other}`")),
            // A stray positional could be a pasted key or URL: never echo it.
            _ => return Err("unexpected positional argument (not shown)".into()),
        }
    }
    Ok(Some(args))
}

static SIGNALLED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_signal: libc::c_int) {
    SIGNALLED.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(
            libc::SIGTERM,
            on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGINT,
            on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t,
        );
    }
}

/// Hours after which an ingest session is replaced regardless, from the
/// transmission profile's platform limit less a ten-minute margin.
fn session_limit(config_root: &Path) -> Option<Duration> {
    let path = config_root.join("production/transmission-profile.json");
    let hours = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|text| {
            serde_json::from_str::<serde_json::Value>(&text).map_err(|e| e.to_string())
        })
        .and_then(|profile| {
            profile
                .get("session_limit_hours")
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| "no unsigned `session_limit_hours`".to_string())
        });
    match hours {
        Ok(hours) => Some(Duration::from_secs((hours * 3600).saturating_sub(600))),
        Err(e) => {
            eprintln!(
                "station-transmitter: cannot read the session limit from {}: {e}; sessions are not rotated on a timer",
                path.display()
            );
            None
        }
    }
}

enum Mode {
    DryRun,
    Live(Arc<StreamKey>),
}

fn decide_mode(args: &Args) -> Result<Mode, String> {
    if args.dry_run {
        eprintln!(
            "station-transmitter: ==== DRY RUN (--dry-run): NOTHING WILL BE TRANSMITTED ===="
        );
        return Ok(Mode::DryRun);
    }
    let credentials = std::env::var_os("CREDENTIALS_DIRECTORY").map(PathBuf::from);
    let Some(path) = key_path(args.stream_key_file.as_deref(), credentials.as_deref()) else {
        eprintln!(
            "station-transmitter: ==== DRY RUN: NO STREAM KEY CONFIGURED; NOTHING WILL BE TRANSMITTED ====\n\
             station-transmitter: (give --stream-key-file <path> or run with a `stream-key` service credential)"
        );
        return Ok(Mode::DryRun);
    };
    match StreamKey::load(&path) {
        Ok(key) => Ok(Mode::Live(Arc::new(key))),
        // A credentials directory without the file means "not provisioned
        // yet": dry-run. An explicitly named file that is missing is an error.
        Err(KeyError::Missing(_)) if args.stream_key_file.is_none() => {
            eprintln!(
                "station-transmitter: ==== DRY RUN: NO STREAM KEY AT {}; NOTHING WILL BE TRANSMITTED ====",
                path.display()
            );
            Ok(Mode::DryRun)
        }
        // Anything else (wrong permissions, malformed) must not be papered
        // over by quietly running without a key.
        Err(err) => Err(err.to_string()),
    }
}

fn run(args: &Args) -> Result<ExitCode, String> {
    let stop_flag = args.state.join("control").join("stop");
    if stop_flag.exists() {
        eprintln!(
            "station-transmitter: {} is present; not starting. Remove it to allow transmission.",
            stop_flag.display()
        );
        return Ok(ExitCode::SUCCESS);
    }

    let mode = decide_mode(args)?;
    let health = HealthHandle::new(if matches!(mode, Mode::Live(_)) {
        "live"
    } else {
        "dry-run"
    });

    let uplink: Option<Box<dyn Fn() -> Uplink + Send>> = match &mode {
        Mode::DryRun => {
            health.update(|h| h.state = "dry-run");
            None
        }
        Mode::Live(key) => {
            let config = TransmissionConfig::load(&args.config).map_err(|e| e.to_string())?;
            let endpoint = config
                .resolve(args.ingest.as_deref(), args.allow_insecure_local)
                .map_err(|e| e.to_string())?;
            if !endpoint.tls {
                eprintln!(
                    "station-transmitter: ==== INSECURE TEST MODE: plain RTMP to loopback {}:{} ====",
                    endpoint.host, endpoint.port
                );
            }
            eprintln!(
                "station-transmitter: ingest `{}` = {} (key sha256:{}…{})",
                endpoint.id,
                endpoint.tc_url(),
                key.fingerprint(),
                if args.bandwidth_test {
                    ", bandwidth test"
                } else {
                    ""
                }
            );
            health.update(|h| {
                h.ingest_id = Some(endpoint.id.clone());
                h.ingest_host = Some(endpoint.host.clone());
                h.tls = endpoint.tls;
                h.key_fingerprint = Some(key.fingerprint().to_string());
            });
            let mut dialer = RtmpDialer::new(
                endpoint,
                Arc::clone(key),
                tls::client_config(tls::public_roots()),
            );
            dialer.bandwidth_test = args.bandwidth_test;
            let dialer = Arc::new(dialer);
            let uplink_config = UplinkConfig {
                max_session: session_limit(&args.config),
                ..UplinkConfig::default()
            };
            let uplink_health = health.clone();
            Some(Box::new(move || {
                Uplink::start(dialer.clone(), uplink_config.clone(), uplink_health.clone())
            }))
        }
    };

    // Bind before any thread is started (see bind_socket).
    let socket_path = args
        .socket
        .clone()
        .unwrap_or_else(|| args.state.join("run").join("transmit.sock"));
    let listener = bind_socket(&socket_path, args.socket_mode).map_err(|e| e.to_string())?;
    install_signal_handlers();

    let stop = Arc::new(AtomicBool::new(false));
    let stopped_by_flag = Arc::new(AtomicBool::new(false));

    // Health file and stop flag, once a second.
    let health_path = args
        .health_file
        .clone()
        .unwrap_or_else(|| args.state.join("run").join("transmitter-health.json"));
    let watcher = {
        let (stop, by_flag, health, health_path, stop_flag) = (
            Arc::clone(&stop),
            Arc::clone(&stopped_by_flag),
            health.clone(),
            health_path.clone(),
            stop_flag.clone(),
        );
        thread::Builder::new()
            .name("health".into())
            .spawn(move || {
                let mut step = 0u32;
                loop {
                    if SIGNALLED.load(Ordering::Relaxed) {
                        stop.store(true, Ordering::Relaxed);
                    }
                    if step.is_multiple_of(10) {
                        if stop_flag.exists() {
                            by_flag.store(true, Ordering::Relaxed);
                            stop.store(true, Ordering::Relaxed);
                        }
                        if let Err(err) = health.write(&health_path) {
                            eprintln!(
                                "station-transmitter: cannot write {}: {err}",
                                health_path.display()
                            );
                        }
                    }
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    step = step.wrapping_add(1);
                    thread::sleep(Duration::from_millis(100));
                }
            })
            .map_err(|e| e.to_string())?
    };

    let mut allowed_uids = args.peer_uids.clone();
    // SAFETY: geteuid has no preconditions and cannot fail.
    allowed_uids.push(unsafe { libc::geteuid() });
    let server = Server {
        health: health.clone(),
        stop: Arc::clone(&stop),
        uplink,
        allowed_uids,
        max_tag_bytes: station_flv::DEFAULT_MAX_TAG_DATA,
        first_session_wait: Duration::from_millis(1500),
    };
    eprintln!(
        "station-transmitter: listening on {}",
        socket_path.display()
    );
    let served = server.serve(&listener);

    stop.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    drop(listener);
    let _ = std::fs::remove_file(&socket_path);
    health.update(|h| {
        h.state = "stopped";
        h.connected = false;
        h.playout_connected = false;
    });
    let _ = health.write(&health_path);

    served.map_err(|e| format!("socket error: {e}"))?;
    if stopped_by_flag.load(Ordering::Relaxed) {
        eprintln!(
            "station-transmitter: stop flag set by the operator; disconnected and staying stopped"
        );
    } else {
        eprintln!("station-transmitter: stopped on signal");
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("station-transmitter: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("station-transmitter: fatal: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(list: &[&str]) -> Result<Option<Args>, String> {
        parse_args(list.iter().map(std::string::ToString::to_string))
    }

    #[test]
    fn the_key_cannot_be_given_as_an_argument_and_is_never_echoed() {
        for attempt in [
            &["--stream-key", "live_123_SECRETSECRET"][..],
            &["--stream-key=live_123_SECRETSECRET"],
            &["--key", "live_123_SECRETSECRET"],
            &["--key=live_123_SECRETSECRET"],
            &["live_123_SECRETSECRET"],
            &["rtmps://ingest.example/app/live_123_SECRETSECRET"],
        ] {
            let message = parse(attempt).unwrap_err();
            assert!(!message.contains("SECRET"), "{message}");
        }
    }

    #[test]
    fn flags_parse() {
        let args = parse(&[
            "--state",
            "/var/lib/station",
            "--ingest",
            "twitch-global",
            "--stream-key-file",
            "/run/k",
            "--bandwidth-test",
            "--peer-uid",
            "991",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(args.state, PathBuf::from("/var/lib/station"));
        assert_eq!(args.ingest.as_deref(), Some("twitch-global"));
        assert_eq!(args.stream_key_file, Some(PathBuf::from("/run/k")));
        assert!(args.bandwidth_test && !args.dry_run && !args.allow_insecure_local);
        assert_eq!(args.peer_uids, [991]);
        assert_eq!(
            (
                args.socket_mode,
                args.socket.clone(),
                args.health_file.clone()
            ),
            (0o600, None, None)
        );

        let args = parse(&[
            "--socket",
            "/run/s.sock",
            "--socket-mode",
            "660",
            "--health-file",
            "/run/h.json",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(args.socket, Some(PathBuf::from("/run/s.sock")));
        assert_eq!(args.socket_mode, 0o660);
        assert_eq!(args.health_file, Some(PathBuf::from("/run/h.json")));
        // Never world-accessible, never without owner access.
        for bad in ["666", "606", "777", "060", "abc", "1600"] {
            assert!(parse(&["--socket-mode", bad]).is_err(), "{bad}");
        }
        assert!(parse(&["--url", "rtmp://x"]).is_err());
        assert!(parse(&["--help"]).unwrap().is_none());
    }
}
