//! Clock-thread behaviour against scripted sources and the fake encoder.

use super::*;
use crate::encoder::testing::{FakeFactory, Recorder, wait_for};
use crate::encoder::{Supervisor, SupervisorConfig, spawn};
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;

mod audio_lead;

const FRAME_BYTES: usize = 8;
const SLATE: u8 = 0xEE;

/// Marks every frame with `frame_in_block + 1` (never the slate value) and
/// sleeps for as long as the shared script says.
struct ScriptedSource {
    delay_ms: Arc<AtomicU64>,
    rendered: Arc<Mutex<Vec<(u64, u64)>>>,
}

impl FrameSource for ScriptedSource {
    fn render(&mut self, block_index: u64, frame_in_block: u64, out: &mut [u8]) {
        let delay = self.delay_ms.load(Ordering::Relaxed);
        if delay > 0 {
            thread::sleep(Duration::from_millis(delay));
        }
        self.rendered
            .lock()
            .unwrap()
            .push((block_index, frame_in_block));
        out.fill((frame_in_block % 200) as u8 + 1);
    }
}

/// Writes the absolute frame number (first_sample / samples-per-frame) + 1.
/// `stalls` fills, one at a time, are held off for `STALL_MS` first.
struct IndexAudio {
    samples_per_frame: u64,
    delay_ms: Arc<AtomicU64>,
    stalls: Arc<AtomicU64>,
}

/// Five periods at the rigs' 20 fps.
const STALL_MS: u64 = 250;

impl AudioSource for IndexAudio {
    fn fill(&mut self, first_sample: u64, out: &mut [f32]) {
        let delay = self.delay_ms.load(Ordering::Relaxed);
        if delay > 0 {
            thread::sleep(Duration::from_millis(delay));
        }
        let stall = self
            .stalls
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
        if stall.is_ok() {
            thread::sleep(Duration::from_millis(STALL_MS));
        }
        assert_eq!(first_sample % self.samples_per_frame, 0);
        #[expect(
            clippy::cast_precision_loss,
            reason = "The fixture encodes the frame index as an f32 amplitude for test runs below 2 to the 24th frame"
        )]
        let frame = (first_sample / self.samples_per_frame) as f32;
        out.fill(frame + 1.0);
    }
}

struct Rig {
    recorder: Arc<Recorder>,
    counters: Arc<Counters>,
    controls: Arc<Controls>,
    shutdown: Arc<AtomicBool>,
    video_delay: Arc<AtomicU64>,
    audio_delay: Arc<AtomicU64>,
    audio_stalls: Arc<AtomicU64>,
    rendered: Arc<Mutex<Vec<(u64, u64)>>>,
    supervisor: Option<Supervisor>,
    engine: Option<Engine>,
}

/// 20 fps (50 ms periods) keeps real-time tests quick yet leaves wide
/// margins on a busy machine.
const FPS: u32 = 20;
const TB: Timebase = Timebase {
    fps: FPS,
    sample_rate: 48_000,
};

fn rig(pacing: Pacing, start: Position, frames_per_block: u64, duration: Option<u64>) -> Rig {
    let recorder = Arc::new(Recorder::default());
    let counters = Arc::new(Counters::default());
    let controls = Arc::new(Controls::new());
    let shutdown = Arc::new(AtomicBool::new(false));
    let video_delay = Arc::new(AtomicU64::new(0));
    let audio_delay = Arc::new(AtomicU64::new(0));
    let audio_stalls = Arc::new(AtomicU64::new(0));
    let rendered = Arc::new(Mutex::new(Vec::new()));
    let (queue, supervisor) = spawn(
        Box::new(FakeFactory(Arc::clone(&recorder))),
        SupervisorConfig {
            stall_timeout: None,
            ..SupervisorConfig::default()
        },
        Arc::clone(&counters),
    );
    let config = EngineConfig {
        timebase: TB,
        frames_per_block,
        start,
        pacing,
        duration_frames: duration,
        slate_after_misses: 6,
        start_delay: Duration::from_millis(100),
        max_ticks_behind: 1_000_000,
        frame_bytes: FRAME_BYTES,
    };
    let engine = Engine::new(
        config,
        Box::new(ScriptedSource {
            delay_ms: Arc::clone(&video_delay),
            rendered: Arc::clone(&rendered),
        }),
        Box::new(IndexAudio {
            samples_per_frame: TB.samples_per_frame(),
            delay_ms: Arc::clone(&audio_delay),
            stalls: Arc::clone(&audio_stalls),
        }),
        Arc::new(vec![SLATE; FRAME_BYTES]),
        queue,
        Arc::clone(&counters),
        Arc::clone(&controls),
        Arc::clone(&shutdown),
    );
    Rig {
        recorder,
        counters,
        controls,
        shutdown,
        video_delay,
        audio_delay,
        audio_stalls,
        rendered,
        supervisor: Some(supervisor),
        engine: Some(engine),
    }
}

impl Rig {
    fn run(&mut self) -> Result<StopReason, EngineError> {
        let (queue, result) = self.engine.take().unwrap().run();
        self.supervisor
            .take()
            .unwrap()
            .finish(queue, Duration::from_secs(5))
            .unwrap();
        result
    }

    fn start(&mut self) -> thread::JoinHandle<(FrameQueue, Result<StopReason, EngineError>)> {
        let engine = self.engine.take().unwrap();
        thread::spawn(move || engine.run())
    }

    fn join(
        &mut self,
        handle: thread::JoinHandle<(FrameQueue, Result<StopReason, EngineError>)>,
    ) -> Result<StopReason, EngineError> {
        let (queue, result) = handle.join().unwrap();
        self.supervisor
            .take()
            .unwrap()
            .finish(queue, Duration::from_secs(5))
            .unwrap();
        result
    }

    fn pictures(&self) -> Vec<u8> {
        self.recorder
            .frames
            .lock()
            .unwrap()
            .iter()
            .map(|f| f.1)
            .collect()
    }

    fn sounds(&self) -> Vec<f32> {
        self.recorder
            .frames
            .lock()
            .unwrap()
            .iter()
            .map(|f| f.2)
            .collect()
    }
}

#[test]
fn fast_mode_is_lossless_and_rolls_over_the_block() {
    // Start three frames before the end of block 7; blocks are 50 frames.
    let start = Position {
        block_index: 7,
        frame_in_block: 47,
    };
    let mut rig = rig(Pacing::Fast, start, 50, Some(120));
    assert_eq!(rig.run().unwrap(), StopReason::DurationReached);

    let stats = rig.counters.snapshot();
    assert_eq!(stats.ticks, 120);
    assert_eq!(stats.frames_sent, 120);
    assert_eq!(stats.frames_rendered, 120);
    assert_eq!(
        (
            stats.frames_late,
            stats.frames_repeated,
            stats.slate_frames,
            stats.frames_dropped,
            stats.audio_underruns
        ),
        (0, 0, 0, 0, 0)
    );
    // Last tick is 119: absolute frame 7*50+47+119 = 516 -> block 10 frame 16.
    assert_eq!((stats.block_index, stats.frame_in_block), (10, 16));

    // The source was asked for exactly the expected positions, in order.
    let rendered = rig.rendered.lock().unwrap().clone();
    assert_eq!(&rendered[..5], &[(7, 47), (7, 48), (7, 49), (8, 0), (8, 1)]);
    assert_eq!(rendered.len(), 120);
    assert_eq!(*rendered.last().unwrap(), (10, 16));

    // Every picture reached the encoder once, in order, with its own audio:
    // 1600 * 30 / 20 = 2400 samples per frame at the test rate.
    let pictures = rig.pictures();
    let expected: Vec<u8> = rendered.iter().map(|(_, f)| (*f % 200) as u8 + 1).collect();
    assert_eq!(pictures, expected);
    let sounds = rig.sounds();
    for (i, value) in sounds.iter().enumerate() {
        let expected = 7.0 * 50.0 + 47.0 + f32::from(u16::try_from(i).unwrap()) + 1.0;
        assert_eq!(value.to_bits(), expected.to_bits());
    }
}

#[test]
fn late_frames_are_repeated_then_the_slate_takes_over_and_recovery_is_clean() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, None);
    let handle = rig.start();

    // Healthy for a while.
    wait_for("healthy start", || {
        stats::get(&rig.counters.frames_sent) >= 10
    });
    let before = rig.counters.snapshot();
    assert_eq!((before.frames_repeated, before.slate_frames), (0, 0));

    // The source now takes 1.2 s per frame: 24 periods, far beyond the
    // six-tick allowance.
    rig.video_delay.store(1200, Ordering::Relaxed);
    wait_for("slate on air", || stats::get(&rig.counters.on_slate) == 1);
    let during = rig.counters.snapshot();
    assert_eq!(
        during.frames_repeated, 6,
        "exactly the allowance is repeated before the slate"
    );
    wait_for("slate frames", || {
        stats::get(&rig.counters.slate_frames) >= 5
    });

    // The source recovers.
    rig.video_delay.store(0, Ordering::Relaxed);
    wait_for("back to programme", || {
        stats::get(&rig.counters.on_slate) == 0
    });
    let recovered_at = stats::get(&rig.counters.ticks);
    wait_for("programme continues", || {
        stats::get(&rig.counters.ticks) >= recovered_at + 10
    });
    rig.shutdown.store(true, Ordering::Relaxed);
    assert_eq!(rig.join(handle).unwrap(), StopReason::Signal);

    let stats = rig.counters.snapshot();
    let pictures = rig.pictures();
    assert_eq!(pictures.len() as u64, stats.frames_sent);
    assert_eq!(stats.frames_dropped, 0);
    assert_eq!(
        stats.ticks, stats.frames_sent,
        "the clock kept ticking throughout"
    );

    // Shape of the output: fresh frames, six repeats of one picture, a run
    // of slate, then fresh frames again whose numbers match their ticks.
    let first_slate = pictures
        .iter()
        .position(|p| *p == SLATE)
        .expect("slate was sent");
    let last_slate = pictures.iter().rposition(|p| *p == SLATE).unwrap();
    let slate_run = &pictures[first_slate..=last_slate];
    // At most one stale frame may interleave, when the slow render lands.
    let non_slate = slate_run.iter().filter(|p| **p != SLATE).count();
    assert_eq!(
        non_slate, 0,
        "nothing but slate between the first and last slate frame"
    );
    assert_eq!(slate_run.len() as u64, stats.slate_frames);
    let repeats = &pictures[first_slate - 6..first_slate];
    assert!(
        repeats.iter().all(|p| *p == repeats[0]),
        "six identical repeats precede the slate: {repeats:?}"
    );
    assert_eq!(
        pictures[first_slate - 7],
        repeats[0],
        "the repeated picture is the last fresh one"
    );
    for (tick, picture) in pictures.iter().enumerate().skip(last_slate + 1) {
        assert_eq!(
            *picture,
            u8::try_from(tick % 200).unwrap() + 1,
            "after recovery tick {tick} shows its own frame"
        );
    }
    assert!(pictures.len() > last_slate + 5);
    assert!(stats.frames_late >= 1, "the slow frames were counted late");
    // Audio never stopped and never slipped: sample blocks are consecutive.
    assert_eq!(stats.audio_underruns, 0);
    for (tick, value) in rig.sounds().iter().enumerate() {
        let expected = f32::from(u16::try_from(tick).unwrap()) + 1.0;
        assert_eq!(value.to_bits(), expected.to_bits());
    }
}

#[test]
fn late_audio_becomes_silence_without_shifting_the_timeline() {
    let start = Position {
        block_index: 3,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, None);
    let handle = rig.start();
    wait_for("healthy start", || {
        stats::get(&rig.counters.frames_sent) >= 6
    });
    rig.audio_delay.store(260, Ordering::Relaxed);
    wait_for("underruns", || {
        stats::get(&rig.counters.audio_underruns) >= 8
    });
    rig.audio_delay.store(0, Ordering::Relaxed);
    let resumed = stats::get(&rig.counters.ticks);
    wait_for("audio back", || {
        stats::get(&rig.counters.ticks) >= resumed + 12
    });
    rig.shutdown.store(true, Ordering::Relaxed);
    rig.join(handle).unwrap();

    let stats = rig.counters.snapshot();
    let sounds = rig.sounds();
    let silent = sounds.iter().filter(|v| **v == 0.0).count() as u64;
    assert_eq!(silent, stats.audio_underruns);
    // Every non-silent block carries the index of the tick it was sent on:
    // late audio is discarded, never played late.
    for (tick, value) in sounds.iter().enumerate() {
        let expected = 300_000.0 + f32::from(u16::try_from(tick).unwrap()) + 1.0;
        assert!(
            *value == 0.0 || value.to_bits() == expected.to_bits(),
            "tick {tick}: {value}"
        );
    }
    assert_ne!(
        sounds.last().unwrap().abs().to_bits(),
        0.0f32.to_bits(),
        "audio recovered"
    );
    // Pictures were unaffected.
    assert_eq!((stats.frames_repeated, stats.slate_frames), (0, 0));
}

#[test]
fn stalled_encoder_never_blocks_the_clock() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, Some(40));
    rig.recorder.stall(true);
    let began = Instant::now();
    let handle = rig.start();
    let (queue, result) = handle.join().unwrap();
    let elapsed = began.elapsed();
    assert_eq!(result.unwrap(), StopReason::DurationReached);
    // 40 ticks at 20 fps is 2 s (+0.1 s start delay); a blocked clock
    // would never get here.
    assert!(
        elapsed >= Duration::from_millis(1900) && elapsed < Duration::from_millis(4000),
        "{elapsed:?}"
    );

    let stats = rig.counters.snapshot();
    assert_eq!(stats.ticks, 40);
    // One frame is stuck inside the encoder, three wait in the queue.
    assert_eq!(stats.frames_sent, 4);
    assert_eq!(stats.frames_dropped, 36);
    assert_eq!(stats.frames_sent + stats.frames_dropped, stats.ticks);

    rig.recorder.stall(false);
    rig.supervisor
        .take()
        .unwrap()
        .finish(queue, Duration::from_secs(5))
        .unwrap();
    assert_eq!(rig.pictures(), [1, 2, 3, 4]);
}

#[test]
fn mute_and_stop_controls() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, None);
    let handle = rig.start();
    wait_for("running", || stats::get(&rig.counters.frames_sent) >= 5);
    rig.controls.set_mute(true);
    let muted_from = stats::get(&rig.counters.ticks) + 1;
    wait_for("muted frames", || {
        stats::get(&rig.counters.ticks) >= muted_from + 5
    });
    rig.controls.set_mute(false);
    let unmuted_from = stats::get(&rig.counters.ticks) + 1;
    wait_for("unmuted frames", || {
        stats::get(&rig.counters.ticks) >= unmuted_from + 5
    });
    rig.controls.set_stop(true);
    assert_eq!(rig.join(handle).unwrap(), StopReason::StopFlag);

    let muted_from = usize::try_from(muted_from).unwrap();
    let unmuted_from = usize::try_from(unmuted_from).unwrap();
    let sounds = rig.sounds();
    assert!(sounds[..5].iter().all(|v| *v != 0.0));
    assert!(sounds[muted_from..muted_from + 5].iter().all(|v| *v == 0.0));
    assert!(
        sounds[unmuted_from..unmuted_from + 5]
            .iter()
            .all(|v| *v != 0.0)
    );
    assert_eq!(
        stats::get(&rig.counters.audio_underruns),
        0,
        "muting is not an underrun"
    );
}

#[test]
fn encoder_fatal_stops_the_engine_with_an_error() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let rig = rig(Pacing::RealTime, start, 100_000, None);
    let flag = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&flag);
    let engine = rig.engine.unwrap().with_fatal_check(move || {
        seen.load(Ordering::Relaxed)
            .then(|| "restart budget exhausted".to_string())
    });
    let handle = thread::spawn(move || engine.run());
    wait_for("running", || stats::get(&rig.counters.frames_sent) >= 3);
    flag.store(true, Ordering::Relaxed);
    let (queue, result) = handle.join().unwrap();
    assert!(matches!(result, Err(EngineError::EncoderFatal(m)) if m.contains("budget")));
    rig.supervisor
        .unwrap()
        .finish(queue, Duration::from_secs(5))
        .unwrap();
}

#[test]
fn utc_step_is_absorbed_at_a_block_boundary() {
    // Ten-frame blocks; the locator claims UTC is 40 frames ahead.
    let start = Position {
        block_index: 100,
        frame_in_block: 5,
    };
    let rig = rig(Pacing::RealTime, start, 10, Some(12));
    let engine = rig.engine.unwrap().with_locator(Box::new(|| Position {
        block_index: 105,
        frame_in_block: 3,
    }));
    let (queue, result) = engine.run();
    assert_eq!(result.unwrap(), StopReason::DurationReached);
    rig.supervisor
        .unwrap()
        .finish(queue, Duration::from_secs(5))
        .unwrap();

    let stats = rig.counters.snapshot();
    assert_eq!(stats.clock_resyncs, 1);
    assert_eq!(stats.ticks, 12, "media time is unaffected by the re-anchor");
    // Ticks 0..=4 are frames 5..=9 of block 100. Tick 5 would have been
    // block 101 frame 0; it becomes block 105 frame 4 (locator + 1).
    let pictures: Vec<u8> = rig
        .recorder
        .frames
        .lock()
        .unwrap()
        .iter()
        .map(|f| f.1)
        .collect();
    assert_eq!(&pictures[..5], &[6, 7, 8, 9, 10]);
    assert_eq!(pictures[5], 5, "frame_in_block 4 is marked 5");
    assert_eq!(&pictures[6..], &[6, 7, 8, 9, 10, 1]);
    assert_eq!((stats.block_index, stats.frame_in_block), (106, 0));
    // The second boundary found the clock six frames (300 ms) ahead: within tolerance.
    assert_eq!(stats.clock_offset_ms, -300);
}

#[test]
fn a_frame_source_silent_past_the_deadline_ends_the_run() {
    let start = Position {
        block_index: 0,
        frame_in_block: 0,
    };
    let mut rig = rig(Pacing::RealTime, start, 100_000, Some(400));
    rig.engine = rig.engine.take().map(|e| e.with_source_deadline(12));
    // Every frame takes 2 s: nothing fresh ever arrives on time.
    rig.video_delay.store(2_000, Ordering::Relaxed);
    let outcome = rig.run();
    assert!(
        matches!(outcome, Err(EngineError::SourceDead(12))),
        "{outcome:?}"
    );
    let stats = rig.counters.snapshot();
    assert_eq!(stats.ticks, 12, "stopped at the deadline, not the duration");
    assert!(stats.slate_frames > 0, "the slate was on air meanwhile");
}
