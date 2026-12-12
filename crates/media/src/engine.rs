//! The clock thread.
//!
//! For every tick n the engine needs frame n and its 1600 stereo samples by
//! the deadline `start + n * 1e9 / fps` on the monotonic clock. Sources run on
//! their own threads and are asked for a tick slightly ahead of time; at the
//! deadline the engine takes whatever is ready:
//!
//! * the fresh frame, if it arrived;
//! * otherwise the last good frame again, for up to `slate_after_misses`
//!   consecutive ticks;
//! * after that the technical-difficulty slate, until a frame arrives on
//!   time again; and if none has arrived for `with_source_deadline` ticks the
//!   run ends with [`EngineError::SourceDead`] so the service manager can
//!   restart the station.
//!
//! Audio that is not ready is replaced by silence so the sample timeline never
//! bends. The result is offered to the encoder queue and never waited for.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use station_contracts::media::{AUDIO_CHANNELS, AudioSource, FrameSource};
use station_playout::Timebase;

use crate::clock::MasterClock;
use crate::controls::Controls;
use crate::encoder::{FrameQueue, MediaFrame};
use crate::slate::Slate;
use crate::stats::{self, Counters};

/// Ticks of sound mixed ahead of air (267 ms at 30 fps): rides out mixer stalls.
const AUDIO_AHEAD: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pacing {
    /// Deadlines on the monotonic clock; late work is replaced, full queues drop.
    RealTime,
    /// As fast as the sources and encoder allow; nothing is replaced or
    /// dropped. For offline files and deterministic tests.
    Fast,
}

pub struct EngineConfig {
    pub timebase: Timebase,
    /// Programme frame of the first tick.
    pub start_frame: u64,
    pub pacing: Pacing,
    /// Stop after this many ticks.
    pub duration_frames: Option<u64>,
    /// Consecutive missed ticks tolerated before the slate goes on air.
    pub slate_after_misses: u64,
    /// Time between `run` being called and the deadline of tick 0. Gives the
    /// first frame time to render and lets the caller align to a UTC frame edge.
    pub start_delay: Duration,
    /// If the clock thread itself is this many frames late, skip ticks rather
    /// than emit a burst.
    pub max_ticks_behind: u64,
    /// Bytes per picture (`FRAME_BYTES` in production; tests use small ones).
    pub frame_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    DurationReached,
    StopFlag,
    Signal,
}

#[derive(Debug)]
pub enum EngineError {
    /// The encoder supervisor gave up; the message says why.
    EncoderFatal(String),
    /// No fresh frame from the frame source for this many ticks.
    SourceDead(u64),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::EncoderFatal(message) => write!(f, "{message}"),
            EngineError::SourceDead(ticks) => {
                write!(
                    f,
                    "no frame from the frame source for {ticks} consecutive ticks"
                )
            }
        }
    }
}

impl std::error::Error for EngineError {}

pub struct Engine {
    config: EngineConfig,
    frames: Box<dyn FrameSource + Send>,
    audio: Box<dyn AudioSource + Send>,
    slate: Slate,
    queue: FrameQueue,
    counters: Arc<Counters>,
    controls: Arc<Controls>,
    shutdown: Arc<AtomicBool>,
    fatal: Box<dyn Fn() -> Option<String> + Send>,
    source_deadline: Option<u64>,
}

enum Event {
    Frame {
        tick: u64,
        buf: Vec<u8>,
        micros: u64,
        /// The frame opens a programme block.
        opens_block: bool,
    },
    Audio {
        tick: u64,
        buf: Vec<f32>,
    },
}

struct RenderRequest {
    tick: u64,
    frame: u64,
    buf: Vec<u8>,
}

struct AudioRequest {
    tick: u64,
    first_sample: u64,
    buf: Vec<f32>,
}

/// Recycles picture buffers. A buffer is free again once the encoder queue,
/// the engine's "last good" slot and everyone else has let go of it.
struct FramePool {
    frame_bytes: usize,
    issued: Vec<Arc<Vec<u8>>>,
}

impl FramePool {
    fn take(&mut self) -> Vec<u8> {
        if let Some(index) = self
            .issued
            .iter()
            .position(|arc| Arc::strong_count(arc) == 1)
        {
            let arc = self.issued.swap_remove(index);
            if let Ok(buf) = Arc::try_unwrap(arc) {
                return buf;
            }
        }
        vec![0; self.frame_bytes]
    }

    fn share(&mut self, buf: Vec<u8>) -> Arc<Vec<u8>> {
        let arc = Arc::new(buf);
        // Bounded: if this many are in flight something is holding on to
        // them, and letting the allocator have the rest is the lesser evil.
        if self.issued.len() < 16 {
            self.issued.push(Arc::clone(&arc));
        }
        arc
    }
}

impl Engine {
    pub fn new(
        config: EngineConfig,
        frames: Box<dyn FrameSource + Send>,
        audio: Box<dyn AudioSource + Send>,
        slate: impl Into<Slate>,
        queue: FrameQueue,
        counters: Arc<Counters>,
        controls: Arc<Controls>,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        let slate = slate.into();
        assert_eq!(
            slate.len(),
            config.frame_bytes,
            "slate must be one full frame"
        );
        Self {
            config,
            frames,
            audio,
            slate,
            queue,
            counters,
            controls,
            shutdown,
            fatal: Box::new(|| None),
            source_deadline: None,
        }
    }

    /// End the run with [`EngineError::SourceDead`] after `ticks`
    /// consecutive ticks without a fresh frame.
    pub fn with_source_deadline(mut self, ticks: u64) -> Self {
        self.source_deadline = Some(ticks.max(1));
        self
    }

    /// Polled every tick; a `Some` ends the run with [`EngineError::EncoderFatal`].
    pub fn with_fatal_check(mut self, fatal: impl Fn() -> Option<String> + Send + 'static) -> Self {
        self.fatal = Box::new(fatal);
        self
    }

    /// Run until told to stop. Returns the queue so the caller can close it
    /// and let the encoder flush.
    pub fn run(self) -> (FrameQueue, Result<StopReason, EngineError>) {
        let Engine {
            config,
            mut frames,
            mut audio,
            mut slate,
            queue,
            counters,
            controls,
            shutdown,
            fatal,
            source_deadline,
        } = self;
        let fast = config.pacing == Pacing::Fast;
        let fps = u64::from(config.timebase.fps);
        let samples_per_tick = usize::try_from(config.timebase.samples_per_frame())
            .expect("samples per video frame must fit in memory")
            * AUDIO_CHANNELS;
        let clock = MasterClock::new(config.timebase, config.start_frame);

        let (event_tx, event_rx) = mpsc::channel::<Event>();
        let (render_tx, render_rx) = mpsc::channel::<RenderRequest>();
        let (audio_tx, audio_rx) = mpsc::channel::<AudioRequest>();

        let render_events = event_tx.clone();
        let render_thread = thread::Builder::new()
            .name("frame-source".into())
            .spawn(move || render_worker(&mut *frames, render_rx, &render_events))
            .expect("spawn frame source thread");
        let audio_thread = thread::Builder::new()
            .name("audio-source".into())
            .spawn(move || audio_worker(&mut *audio, audio_rx, &event_tx))
            .expect("spawn audio source thread");

        let sources = SourceChannels {
            render: render_tx,
            audio: audio_tx,
            events: event_rx,
            samples_per_tick,
        };
        let mut pool = FramePool {
            frame_bytes: config.frame_bytes,
            issued: Vec::new(),
        };
        let mut state = State::new(config.duration_frames);
        let mut misses: u64 = 0;
        let mut tick: u64 = 0;
        let start = Instant::now() + config.start_delay;

        let result = loop {
            let limits = (config.duration_frames, source_deadline);
            if let Some(stop) = stop_reason(&*fatal, &controls, &shutdown, limits, tick, misses) {
                break stop;
            }

            // If this thread was held up (suspend, swap storm), do not replay
            // the missed ticks as a burst: skip them. Media time simply does
            // not contain them.
            if !fast {
                let now = Instant::now();
                let due = start + clock.deadline(tick);
                if now > due {
                    let elapsed_frames = (now - due).as_nanos() * u128::from(fps) / 1_000_000_000;
                    let behind = u64::try_from(elapsed_frames % (u128::from(u64::MAX) + 1))
                        .expect("reduced to a 64-bit tick count");
                    if behind > config.max_ticks_behind {
                        stats::add(&counters.ticks_skipped, behind);
                        tick += behind;
                    }
                }
            }

            let frame = clock.absolute_frame(tick);

            let due = (!fast).then(|| start + clock.deadline(tick));
            state.wait_for_sources(tick, due, &clock, &mut pool, &sources, &counters);

            if state.render_failed && stats::get(&counters.source_failed) == 0 {
                stats::set(&counters.source_failed, 1);
                eprintln!(
                    "station-playout: frame source thread has died; continuity slate until restart"
                );
            }

            let unix = frame / fps;
            let (video, opens_block) = state.picture(
                tick,
                frame,
                &counters,
                || slate.frame(unix.cast_signed()),
                &mut misses,
                config.slate_after_misses,
            );
            let mut samples = state.audio_or_silence(tick, &counters, samples_per_tick);
            if controls.mute() {
                samples.fill(0.0);
            }

            let media = MediaFrame::new(tick, video, samples, opens_block);
            let sent = if fast {
                queue.send_blocking(media)
            } else {
                queue.offer(media)
            };
            if sent {
                stats::inc(&counters.frames_sent);
            } else {
                stats::inc(&counters.frames_dropped);
            }

            stats::inc(&counters.ticks);
            tick += 1;
        };

        // Sources may be stuck inside a render; do not wait for them.
        drop(sources);
        drop(render_thread);
        drop(audio_thread);
        (queue, result)
    }
}

/// Why the run ends at this tick, if it does.
fn stop_reason(
    fatal: &dyn Fn() -> Option<String>,
    controls: &Controls,
    shutdown: &AtomicBool,
    (duration, source_deadline): (Option<u64>, Option<u64>),
    tick: u64,
    misses: u64,
) -> Option<Result<StopReason, EngineError>> {
    if let Some(message) = fatal() {
        return Some(Err(EngineError::EncoderFatal(message)));
    }
    if controls.stop() {
        return Some(Ok(StopReason::StopFlag));
    }
    if shutdown.load(Ordering::Relaxed) {
        return Some(Ok(StopReason::Signal));
    }
    if duration.is_some_and(|limit| tick >= limit) {
        return Some(Ok(StopReason::DurationReached));
    }
    if source_deadline.is_some_and(|limit| misses >= limit) {
        eprintln!(
            "station-playout: no frame from the frame source for {misses} consecutive ticks; \
             exiting so the station is restarted"
        );
        return Some(Err(EngineError::SourceDead(misses)));
    }
    None
}

struct SourceChannels {
    render: Sender<RenderRequest>,
    audio: Sender<AudioRequest>,
    events: Receiver<Event>,
    samples_per_tick: usize,
}

struct State {
    /// Finished frames for the current tick or the next one.
    /// Finished frames by tick, with whether each opens a programme block.
    ready: VecDeque<(u64, Arc<Vec<u8>>, bool)>,
    render_pending: bool,
    next_render_tick: u64,
    render_failed: bool,
    /// Mixed sound up to `AUDIO_AHEAD` ticks ahead.
    audio_ready: VecDeque<(u64, Vec<f32>)>,
    audio_pending: bool,
    next_audio_tick: u64,
    audio_failed: bool,
    last_good: Option<Arc<Vec<u8>>>,
    /// No work is started for ticks at or beyond the end of the run.
    stop_at: Option<u64>,
}

impl State {
    fn new(stop_at: Option<u64>) -> Self {
        Self {
            ready: VecDeque::new(),
            render_pending: false,
            next_render_tick: 0,
            render_failed: false,
            audio_ready: VecDeque::new(),
            audio_pending: false,
            next_audio_tick: 0,
            audio_failed: false,
            last_good: None,
            stop_at,
        }
    }

    fn wait_for_sources(
        &mut self,
        tick: u64,
        due: Option<Instant>,
        clock: &MasterClock,
        pool: &mut FramePool,
        sources: &SourceChannels,
        counters: &Counters,
    ) {
        self.pump(tick, tick, clock, pool, sources);

        // Wait for the deadline (or, in fast mode, for the work itself).
        let Some(due) = due else {
            while !(self.has_frame(tick) || self.render_failed)
                || !(self.has_audio(tick) || self.audio_failed)
            {
                if let Ok(event) = sources.events.recv() {
                    self.accept(event, tick, counters, pool);
                } else {
                    self.render_failed = true;
                    self.audio_failed = true;
                }
                self.pump(tick, tick, clock, pool, sources);
            }
            return;
        };
        loop {
            let now = Instant::now();
            if now >= due {
                break;
            }
            match sources.events.recv_timeout(due - now) {
                Ok(event) => {
                    self.accept(event, tick, counters, pool);
                    // Mid-period: whatever is asked for at this point is for the
                    // tick after this one, so it has a full period.
                    self.pump(tick, tick + 1, clock, pool, sources);
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    self.render_failed = true;
                    self.audio_failed = true;
                    thread::sleep(due.saturating_duration_since(Instant::now()));
                    break;
                }
            }
        }
        // Anything that arrived in the same instant still counts.
        while let Ok(event) = sources.events.try_recv() {
            self.accept(event, tick, counters, pool);
        }
    }

    /// The picture for `tick`, and whether it is a fresh frame that opens
    /// a programme block.
    fn picture(
        &mut self,
        tick: u64,
        frame: u64,
        counters: &Counters,
        slate: impl FnOnce() -> Arc<Vec<u8>>,
        misses: &mut u64,
        slate_after_misses: u64,
    ) -> (Arc<Vec<u8>>, bool) {
        if let Some((fresh, opens_block)) = self.take_frame(tick, counters) {
            *misses = 0;
            stats::set(&counters.on_slate, 0);
            self.last_good = Some(Arc::clone(&fresh));
            return (fresh, opens_block);
        }
        *misses += 1;
        if let Some(last) = &self.last_good
            && *misses <= slate_after_misses
        {
            stats::inc(&counters.frames_repeated);
            return (Arc::clone(last), false);
        }
        if stats::get(&counters.on_slate) == 0 {
            stats::set(&counters.on_slate, 1);
            eprintln!(
                "station-playout: no frame for {misses} consecutive ticks at programme frame {frame}; \
                 continuity slate on air"
            );
        }
        stats::inc(&counters.slate_frames);
        (slate(), false)
    }

    fn audio_or_silence(
        &mut self,
        tick: u64,
        counters: &Counters,
        samples_per_tick: usize,
    ) -> Vec<f32> {
        self.take_audio(tick).unwrap_or_else(|| {
            stats::inc(&counters.audio_underruns);
            vec![0.0; samples_per_tick]
        })
    }

    fn has_frame(&self, tick: u64) -> bool {
        self.ready.iter().any(|(t, ..)| *t == tick)
    }

    fn has_audio(&self, tick: u64) -> bool {
        self.audio_ready.iter().any(|(t, _)| *t == tick)
    }

    /// Hand idle sources their next job. `tick` is the tick being assembled;
    /// `floor` is the earliest tick still worth starting on.
    fn pump(
        &mut self,
        tick: u64,
        floor: u64,
        clock: &MasterClock,
        pool: &mut FramePool,
        sources: &SourceChannels,
    ) {
        if !self.render_pending && !self.render_failed && self.ready.len() < 2 {
            let target = self.next_render_tick.max(floor);
            // At most one tick ahead: a frame rendered early is still the
            // right frame, but there is no point queueing a second of them.
            if target <= tick + 1 && self.stop_at.is_none_or(|end| target < end) {
                let request = RenderRequest {
                    tick: target,
                    frame: clock.absolute_frame(target),
                    buf: pool.take(),
                };
                if sources.render.send(request).is_ok() {
                    self.render_pending = true;
                    self.next_render_tick = target + 1;
                } else {
                    self.render_failed = true;
                }
            }
        }
        if !self.audio_pending && !self.audio_failed {
            let room = self.audio_ready.len() < AUDIO_AHEAD;
            let target = self.next_audio_tick.max(floor);
            if room
                && target <= tick + AUDIO_AHEAD as u64
                && self.stop_at.is_none_or(|e| target < e)
            {
                let request = AudioRequest {
                    tick: target,
                    first_sample: clock.first_sample(target),
                    buf: vec![0.0; sources.samples_per_tick],
                };
                if sources.audio.send(request).is_ok() {
                    self.audio_pending = true;
                    self.next_audio_tick = target + 1;
                } else {
                    self.audio_failed = true;
                }
            }
        }
    }

    fn accept(&mut self, event: Event, tick: u64, counters: &Counters, pool: &mut FramePool) {
        match event {
            Event::Frame {
                tick: frame_tick,
                buf,
                micros,
                opens_block,
            } => {
                self.render_pending = false;
                stats::inc(&counters.frames_rendered);
                stats::set(&counters.render_us_last, micros);
                counters.render_us_max.fetch_max(micros, Ordering::Relaxed);
                let shared = pool.share(buf);
                if frame_tick >= tick {
                    self.ready.push_back((frame_tick, shared, opens_block));
                } else {
                    // Too late for its own tick, but newer than whatever is
                    // being repeated.
                    stats::inc(&counters.frames_late);
                    self.last_good = Some(shared);
                }
            }
            Event::Audio {
                tick: audio_tick,
                buf,
            } => {
                self.audio_pending = false;
                if audio_tick >= tick {
                    self.audio_ready.push_back((audio_tick, buf));
                }
            }
        }
    }

    /// The fresh frame for `tick`, if it made it.
    fn take_frame(&mut self, tick: u64, counters: &Counters) -> Option<(Arc<Vec<u8>>, bool)> {
        while let Some((frame_tick, ..)) = self.ready.front() {
            if *frame_tick >= tick {
                break;
            }
            // Only reachable after skipped ticks.
            let (_, stale, _) = self.ready.pop_front().expect("front exists");
            stats::inc(&counters.frames_late);
            self.last_good = Some(stale);
        }
        match self.ready.front() {
            Some((frame_tick, ..)) if *frame_tick == tick => self
                .ready
                .pop_front()
                .map(|(_, frame, opens_block)| (frame, opens_block)),
            _ => None,
        }
    }

    fn take_audio(&mut self, tick: u64) -> Option<Vec<f32>> {
        while self.audio_ready.front().is_some_and(|(t, _)| *t < tick) {
            self.audio_ready.pop_front();
        }
        let due = self.audio_ready.front().is_some_and(|(t, _)| *t == tick);
        due.then(|| self.audio_ready.pop_front().map(|(_, buf)| buf))
            .flatten()
    }
}

fn render_worker(
    source: &mut dyn FrameSource,
    requests: Receiver<RenderRequest>,
    events: &Sender<Event>,
) {
    for mut request in requests {
        let began = Instant::now();
        let opens_block = source.render(request.frame, &mut request.buf);
        let micros = u64::try_from(began.elapsed().as_micros()).unwrap_or(u64::MAX);
        let event = Event::Frame {
            tick: request.tick,
            buf: request.buf,
            micros,
            opens_block,
        };
        if events.send(event).is_err() {
            break;
        }
    }
}

fn audio_worker(
    source: &mut dyn AudioSource,
    requests: Receiver<AudioRequest>,
    events: &Sender<Event>,
) {
    for mut request in requests {
        source.fill(request.first_sample, &mut request.buf);
        let event = Event::Audio {
            tick: request.tick,
            buf: request.buf,
        };
        if events.send(event).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
