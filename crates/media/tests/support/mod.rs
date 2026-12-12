//! Running a child process with a time limit, for the end-to-end tests.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Run `command` with stderr captured. A run that has not exited by `limit`
/// is killed and the test fails with the log so far, which shows where it
/// stopped, instead of holding the test job until its runner is cancelled.
pub fn run_bounded(command: &mut Command, limit: Duration) -> (ExitStatus, String) {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the child process");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    // Not joined: a grandchild that inherited stderr can hold it open.
    let reader = std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n @ 1..) = stderr.read(&mut chunk) {
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    let text = |log: &Mutex<Vec<u8>>| String::from_utf8_lossy(&log.lock().unwrap()).into_owned();
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().expect("poll the child process") {
            let settle = Instant::now() + Duration::from_secs(10);
            while !reader.is_finished() && Instant::now() < settle {
                std::thread::sleep(Duration::from_millis(10));
            }
            return (status, text(&log));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "did not exit within {limit:?}; its log so far:\n{}",
                text(&log)
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
