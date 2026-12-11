//! `station-playout`: render, mix, encode and hand the stream to the
//! transmitter. This process has no network access and never sees the stream
//! key; see `docs/08-runtime-layout.md`.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use station_contracts::Design;
use station_contracts::media::{
    AudioSource, FRAME_BYTES, FRAME_HEIGHT, FRAME_WIDTH, FrameSource, Silence,
};
use station_media::clock::Position;
use station_media::controls::{Controls, STOP_FLAG};
use station_media::encoder::{self, SupervisorConfig};
use station_media::engine::{Engine, EngineConfig, EngineError, Pacing, StopReason};
use station_media::ffmpeg::{self, FfmpegConfig, FfmpegFactory, VideoEncoder};
use station_media::housekeeping::{self, HousekeepingConfig};
use station_media::output::{output_sinks, remux_to_mp4};
use station_media::selftest::{self, Phase};
use station_media::slate::{self, Slate};
use station_media::station;
use station_media::stats::Counters;
use station_media::testsrc::{TestPattern, TestTone};
use station_playout::Timebase;

mod args;
use args::{Args, AudioChoice, EncoderChoice, USAGE, parse_args};

/// The frame and audio sources the engine drives.
type Sources = (Box<dyn FrameSource + Send>, Box<dyn AudioSource + Send>);

/// The one place that decides what goes on air: the station (published
/// programme) or the test pattern. `controls` carries the operator flags a
/// source may consult (`force_fallback`).
fn build_sources(
    args: &Args,
    design: &Design,
    controls: &Arc<Controls>,
    counters: &Arc<Counters>,
) -> Result<Sources, String> {
    if args.source == "station" {
        let start = match args.start_unix {
            Some(t) => t,
            None => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        };
        let first_block = station_playout::block_index_at(design, start);
        let (frames, audio) = station::build(
            &args.config,
            &args.state,
            design,
            controls,
            counters,
            first_block,
        )?;
        return Ok((Box::new(frames), Box::new(audio)));
    }
    let tx = &design.transmission;
    let frames = TestPattern::new(
        FRAME_WIDTH as usize,
        FRAME_HEIGHT as usize,
        design.flavor.fps,
    )
    .with_controls(Arc::clone(controls));
    let audio: Box<dyn AudioSource + Send> = match args.audio {
        AudioChoice::Silence => Box::new(Silence),
        AudioChoice::Tone => Box::new(TestTone::new(tx.sample_rate, false)),
        AudioChoice::Click => Box::new(TestTone::new(tx.sample_rate, true)),
    };
    Ok((Box::new(frames), audio))
}

/// The picture shown when the frame source cannot deliver.
fn build_slate(args: &Args) -> Result<Slate, String> {
    match &args.slate_rgba {
        None => {
            let name = slate::station_name(&args.config)?;
            Ok(Slate::labelled(
                FRAME_WIDTH as usize,
                FRAME_HEIGHT as usize,
                &name,
            ))
        }
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
            if bytes.len() != FRAME_BYTES {
                return Err(format!(
                    "{} is {} bytes; a slate is exactly {FRAME_BYTES} bytes of RGBA",
                    path.display(),
                    bytes.len()
                ));
            }
            Ok(Slate::fixed(Arc::new(bytes)))
        }
    }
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

fn choose_encoder(args: &Args, base: &FfmpegConfig) -> Result<FfmpegConfig, String> {
    let with = |encoder: VideoEncoder| FfmpegConfig {
        encoder,
        ..base.clone()
    };
    match args.encoder {
        EncoderChoice::X264 => Ok(with(VideoEncoder::X264)),
        EncoderChoice::Vaapi => {
            let config = with(VideoEncoder::Vaapi);
            ffmpeg::probe(&config).map_err(|err| {
                format!("--encoder vaapi was requested but the probe encode failed: {err}")
            })?;
            Ok(config)
        }
        EncoderChoice::Auto => {
            let config = with(VideoEncoder::Vaapi);
            if !config.vaapi_device.exists() {
                eprintln!(
                    "station-playout: encoder auto: no VA-API device at {}; using x264",
                    config.vaapi_device.display()
                );
                return Ok(with(VideoEncoder::X264));
            }
            match ffmpeg::probe(&config) {
                Ok(()) => {
                    eprintln!(
                        "station-playout: encoder auto: VA-API probe encode succeeded; using h264_vaapi"
                    );
                    Ok(config)
                }
                Err(err) => {
                    eprintln!(
                        "station-playout: encoder auto: VA-API probe encode failed ({err}); using x264"
                    );
                    Ok(with(VideoEncoder::X264))
                }
            }
        }
    }
}

fn start_position(args: &Args, design: &Design, fps: u64) -> Result<(Position, Duration), String> {
    // Real time: start on a frame edge of UTC a little in the future, so the
    // first frame has time to render and frame n of a block is on air at its
    // nominal time. With --start-unix the programme position is exactly the
    // one asked for, and the lead only delays the first deadline.
    let lead = if args.fast {
        Duration::ZERO
    } else {
        Duration::from_millis(300)
    };
    let (programme_time, start_delay) = if let Some(t) = args.start_unix {
        (Duration::from_secs(t), lead)
    } else {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "system clock is before 1970".to_string())?;
        let frames = ((now + lead).as_nanos() * u128::from(fps)).div_ceil(1_000_000_000);
        let nanos = (frames * 1_000_000_000).div_ceil(u128::from(fps));
        let edge = Duration::new(
            u64::try_from(nanos / 1_000_000_000)
                .map_err(|_| "programme start time is out of range")?,
            (nanos % 1_000_000_000) as u32,
        );
        (edge, edge.saturating_sub(now))
    };
    let located = station_playout::locate(
        design,
        programme_time.as_secs(),
        programme_time.subsec_nanos(),
    );
    let start = Position {
        block_index: located.block_index,
        frame_in_block: located.frame_in_block,
    };
    Ok((start, start_delay))
}

/// How the encoder supervisor treats this run.
fn supervisor_config(
    args: &Args,
    tx: &station_contracts::TransmissionProfile,
    fps: u64,
) -> SupervisorConfig {
    let mut config = SupervisorConfig {
        rotation_frames: Some(
            args.rotation_seconds
                .unwrap_or(u64::from(tx.planned_session_rotation_hours) * 3600)
                * fps,
        ),
        // A fast run may legitimately block on a slow consumer.
        stall_timeout: (!args.fast).then_some(Duration::from_secs(10)),
        ..SupervisorConfig::default()
    };
    if args.fast {
        // A restart drops and re-times frames: an offline file is the whole
        // programme or the run fails.
        config.restart_budget = 0;
    }
    config
}

fn configure_encoder(
    args: &Args,
    ffmpeg_path: &Path,
    tx: &station_contracts::TransmissionProfile,
) -> Result<FfmpegConfig, String> {
    let mut base = FfmpegConfig::from_profile(ffmpeg_path, VideoEncoder::X264, tx)?;
    base.offline = args.fast;
    if let Some(device) = &args.vaapi_device {
        base.vaapi_device.clone_from(device);
    }
    if let Some(preset) = &args.x264_preset {
        base.x264_preset.clone_from(preset);
    }
    if let Some(tune) = &args.x264_tune {
        base.x264_tune = (tune != "none").then(|| tune.clone());
    }
    choose_encoder(args, &base)
}

fn run(args: &Args) -> Result<ExitCode, String> {
    let design =
        Design::load(&args.config).map_err(|err| format!("cannot load design contracts: {err}"))?;
    design.validate().map_err(|problems| {
        format!("design contracts are inconsistent: {}", problems.join("; "))
    })?;
    let tx = &design.transmission;
    if tx.width != FRAME_WIDTH || tx.height != FRAME_HEIGHT {
        return Err(format!(
            "transmission profile is {}x{} but frames are {FRAME_WIDTH}x{FRAME_HEIGHT}",
            tx.width, tx.height
        ));
    }
    let timebase = Timebase::of(&design);
    let fps = u64::from(timebase.fps);
    let frames_per_block = u64::from(design.flavor.block_seconds) * fps;

    let control_dir = args.state.join("control");
    let controls = Arc::new(Controls::new());
    controls.poll_dir(&control_dir);
    if controls.stop() {
        eprintln!(
            "station-playout: {} is present; not starting. Remove it to allow playout.",
            control_dir.join(STOP_FLAG).display()
        );
        return Ok(ExitCode::SUCCESS);
    }

    let counters = Arc::new(Counters::default());
    selftest::enter(&counters, Phase::Boot);
    let ffmpeg_path = ffmpeg::resolve_executable(args.ffmpeg.as_deref(), "ffmpeg")?;
    let encoder_config = configure_encoder(args, &ffmpeg_path, tx)?;
    let encoder_name = encoder_config.encoder.name().to_string();
    let to_transmitter = args.output_file.is_none();
    let housekeeping_config = HousekeepingConfig {
        control_dir,
        health_path: args.state.join("playout").join("health.json"),
        encoder: encoder_name.clone(),
        pacing: if args.fast { "fast" } else { "realtime" },
        expects_transmitter: to_transmitter,
        poll_interval: Duration::from_secs(1),
        log_interval: Duration::from_secs(60),
    };
    let phase = |phase: Phase| {
        selftest::enter(&counters, phase);
        let report = housekeeping::report(&housekeeping_config, &counters, &controls, false);
        housekeeping::write_health(&housekeeping_config, &report);
    };

    install_signal_handlers();
    let (mut frame_source, audio_source) = build_sources(args, &design, &controls, &counters)?;
    let slate = build_slate(args)?;
    let (start, start_delay) = start_position(args, &design, fps)?;

    // Nothing is connected to the transmitter until this passes.
    phase(Phase::SelfTest);
    selftest::run(
        &args.config,
        &mut *frame_source,
        (start.block_index, start.frame_in_block),
        FRAME_BYTES,
        || ffmpeg::probe(&encoder_config),
    )?;
    phase(Phase::OfflineReady);

    let socket = args
        .socket
        .clone()
        .unwrap_or_else(|| args.state.join("run").join("transmit.sock"));
    let (sinks, remux) = output_sinks(
        args.output_file.as_deref(),
        &socket,
        args.fast,
        &counters,
        tx.gop_frames,
    )?;

    let factory = FfmpegFactory::new(encoder_config, Arc::clone(&sinks));
    let (queue, supervisor) = encoder::spawn(
        Box::new(factory),
        supervisor_config(args, tx, fps),
        Arc::clone(&counters),
    );

    let engine_config = EngineConfig {
        timebase,
        frames_per_block,
        start,
        pacing: if args.fast {
            Pacing::Fast
        } else {
            Pacing::RealTime
        },
        duration_frames: args.duration_seconds.map(|s| s * fps),
        slate_after_misses: fps,
        start_delay,
        max_ticks_behind: fps / 2,
        frame_bytes: FRAME_BYTES,
    };

    let monitor = supervisor.monitor();
    phase(Phase::Live);
    let housekeeping = housekeeping::spawn(
        housekeeping_config,
        Arc::clone(&counters),
        Arc::clone(&controls),
        monitor.clone(),
    );

    eprintln!(
        "station-playout: starting at block {} frame {} ({}, {} encoder, {})",
        start.block_index,
        start.frame_in_block,
        if args.fast { "fast" } else { "real time" },
        encoder_name,
        if to_transmitter {
            "to transmitter socket"
        } else {
            "to file"
        },
    );

    // Bridge the signal flag (a static) to the engine's shutdown flag.
    let shutdown = Arc::new(AtomicBool::new(false));
    let bridge = Arc::clone(&shutdown);
    let fatal_monitor = monitor.clone();
    let mut engine = Engine::new(
        engine_config,
        frame_source,
        audio_source,
        slate,
        queue,
        Arc::clone(&counters),
        Arc::clone(&controls),
        shutdown,
    )
    .with_fatal_check(move || {
        if SIGNALLED.load(Ordering::Relaxed) {
            bridge.store(true, Ordering::Relaxed);
        }
        fatal_monitor.fatal()
    });
    if !args.fast {
        engine = engine.with_source_deadline(args.renderer_timeout_seconds * fps);
    }
    if !args.fast && args.start_unix.is_none() {
        engine = engine.with_locator(utc_locator(design.clone()));
    }

    let (queue, outcome) = engine.run();

    // Let the encoder flush what it was given, then close the sinks.
    let finish = supervisor.finish(queue, Duration::from_secs(20));
    sinks.lock().unwrap().close();
    housekeeping.finish();

    if let Some((flv, mp4)) = &remux {
        remux_to_mp4(&ffmpeg_path, flv, mp4)?;
        let _ = std::fs::remove_file(flv);
    }

    exit_status(outcome, finish)
}

/// Where the programme is according to UTC, for re-anchoring.
fn utc_locator(design: Design) -> station_media::engine::Locator {
    Box::new(move || {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let p = station_playout::locate(&design, now.as_secs(), now.subsec_nanos());
        Position {
            block_index: p.block_index,
            frame_in_block: p.frame_in_block,
        }
    })
}

fn exit_status(
    outcome: Result<StopReason, EngineError>,
    finish: Result<(), String>,
) -> Result<ExitCode, String> {
    match outcome {
        Ok(reason) => {
            let why = match reason {
                StopReason::DurationReached => "requested duration reached",
                StopReason::StopFlag => "stop flag set by the operator",
                StopReason::Signal => "termination signal",
            };
            eprintln!("station-playout: stopped cleanly: {why}");
            finish.map_err(|err| format!("encoder ended badly during shutdown: {err}"))?;
            Ok(ExitCode::SUCCESS)
        }
        Err(EngineError::EncoderFatal(message)) => Err(format!("encoder failure: {message}")),
        Err(err @ EngineError::SourceDead(_)) => Err(format!("renderer failure: {err}")),
    }
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("station-playout: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("station-playout: fatal: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn parse(list: &[&str]) -> Result<Option<Args>, String> {
        parse_args(list.iter().map(std::string::ToString::to_string))
    }

    #[test]
    fn defaults_and_flags() {
        let args = parse(&[]).unwrap().unwrap();
        assert_eq!(args.state, PathBuf::from("./state"));
        assert_eq!(args.encoder, EncoderChoice::Auto);
        assert!(!args.fast && args.start_unix.is_none() && args.output_file.is_none());
        assert_eq!(args.renderer_timeout_seconds, 30);
        let timeout = parse(&["--renderer-timeout-seconds", "5"])
            .unwrap()
            .unwrap();
        assert_eq!(timeout.renderer_timeout_seconds, 5);
        assert!(parse(&["--renderer-timeout-seconds", "0"]).is_err());

        let args = parse(&[
            "--source",
            "test",
            "--fast",
            "--duration-seconds",
            "20",
            "--encoder",
            "x264",
            "--output-file",
            "/tmp/x.flv",
            "--audio",
            "silence",
        ])
        .unwrap()
        .unwrap();
        assert!(args.fast);
        assert_eq!(args.duration_seconds, Some(20));
        assert_eq!(
            args.start_unix,
            Some(0),
            "a fast run defaults to a fixed start"
        );
        assert_eq!(args.encoder, EncoderChoice::X264);
        assert_eq!(args.audio, AudioChoice::Silence);

        assert_eq!(
            parse(&["--fast", "--start-unix", "1700000000"])
                .unwrap()
                .unwrap()
                .start_unix,
            Some(1_700_000_000)
        );
        assert!(parse(&["--help"]).unwrap().is_none());
    }

    #[test]
    fn bad_arguments_are_rejected() {
        assert!(parse(&["--source", "camera"]).is_err());
        assert!(parse(&["--encoder", "nvenc"]).is_err());
        assert!(parse(&["--duration-seconds", "soon"]).is_err());
        assert!(parse(&["--state"]).is_err());
        // There is no way to hand this process a destination or a key.
        for forbidden in ["--stream-key", "--url", "--ingest", "--rtmp"] {
            assert!(parse(&[forbidden, "x"]).is_err(), "{forbidden}");
        }
    }
}
