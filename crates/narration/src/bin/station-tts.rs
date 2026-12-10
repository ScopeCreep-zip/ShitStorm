//! `station-tts`: the offline speech-synthesis worker.
//!
//! Serves `state/speech/requests/` into `state/speech/cache/` by running the
//! configured engine as a child process. Uses no network. With no voice
//! configured it synthesizes nothing and simply drains the queue.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use station_narration::tts::{Outcome, Worker};

fn main() -> ExitCode {
    let mut config = PathBuf::from(".");
    let mut state = PathBuf::from("./state");
    let mut once = false;
    let mut engine: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" => match args.next() {
                Some(v) => config = PathBuf::from(v),
                None => return usage(),
            },
            "--state" => match args.next() {
                Some(v) => state = PathBuf::from(v),
                None => return usage(),
            },
            "--once" => once = true,
            "--engine" => match args.next() {
                Some(v) => engine = Some(PathBuf::from(v)),
                None => return usage(),
            },
            _ => return usage(),
        }
    }
    let worker = match Worker::open_with_program(&config, &state, engine.as_deref()) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("station-tts: configuration error: {e}");
            return ExitCode::from(2);
        }
    };
    match worker.disabled() {
        Some(reason) => eprintln!(
            "station-tts: synthesis disabled: {reason}; the station stays silent with captions"
        ),
        None => eprintln!(
            "station-tts: synthesis enabled for engine {}",
            worker.config().engine_id
        ),
    }
    loop {
        // Request text is never logged: only keys and outcomes.
        for (key, outcome) in worker.run_once() {
            match outcome {
                Outcome::Synthesized { samples } => {
                    eprintln!("station-tts: {key}: synthesized {samples} samples");
                }
                Outcome::AlreadyCached => {}
                other => eprintln!("station-tts: {key}: {other:?}"),
            }
        }
        if once {
            return ExitCode::SUCCESS;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: station-tts [--config <dir>] [--state <dir>] [--engine <piper-tts executable>] [--once]"
    );
    ExitCode::from(2)
}
