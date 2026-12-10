//! The encoder seam and its supervisor.
//!
//! The clock thread never talks to an encoder. It offers frames to a bounded
//! queue; a supervisor thread drains the queue into whatever [`Encoder`] is
//! currently alive, restarts it within a budget when it fails, and rotates it
//! on schedule. If the encoder stalls the queue fills and the clock thread
//! drops frames instead of waiting.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::stats::{self, Counters};

/// One frame period of media: a picture and exactly the samples that go with it.
#[derive(Debug, Clone)]
pub struct MediaFrame {
    pub tick: u64,
    /// Tightly packed RGBA, shared so repeats and the slate cost no copy.
    pub video: Arc<Vec<u8>>,
    /// Interleaved stereo f32.
    pub audio: Vec<f32>,
    /// First frame of a programme block: a safe place to rotate the session.
    pub block_boundary: bool,
    /// Ticks just before this one that the clock thread could not queue
    /// (encoder behind). They are no clock step: the supervisor fills them
    /// outside the gap bound.
    pub queue_dropped: u64,
}

impl MediaFrame {
    #[must_use]
    pub fn new(tick: u64, video: Arc<Vec<u8>>, audio: Vec<f32>, block_boundary: bool) -> Self {
        Self {
            tick,
            video,
            audio,
            block_boundary,
            queue_dropped: 0,
        }
    }
}

/// Stops a stuck encoder from another thread.
pub type AbortHandle = Arc<dyn Fn() + Send + Sync>;

/// A running encoder. Its timeline is the clock's: `tick` is the master
/// clock's frame index, and within one epoch every write carries the tick
/// after the previous one (the supervisor fills or re-epochs any gap), so
/// the n-th write is frame n of the epoch and its audio is samples
/// `n * len .. (n + 1) * len`.
pub trait Encoder: Send {
    /// Deliver one frame and its audio. May block while the encoder is busy;
    /// an error means this encoder is finished and must be replaced.
    fn write(&mut self, tick: u64, video: &[u8], audio: &[f32]) -> io::Result<()>;

    /// Flush everything written so far and wait for the encoder to end.
    fn finish(self: Box<Self>) -> io::Result<()>;

    /// A handle that makes a blocked `write` fail promptly.
    fn abort_handle(&self) -> AbortHandle;
}

/// Starts encoders; called again for every restart with the next epoch.
pub trait EncoderFactory: Send {
    fn start(&mut self, epoch: u64) -> io::Result<Box<dyn Encoder>>;
}

#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    /// Frames that may wait for the encoder before the clock starts dropping.
    pub queue_frames: usize,
    /// More than this many failures inside `restart_window` is fatal.
    pub restart_budget: u32,
    pub restart_window: Duration,
    pub backoff_initial: Duration,
    pub backoff_max: Duration,
    /// An encoder that survives this long clears the backoff.
    pub healthy_after: Duration,
    /// Rotate the encoder (and with it the transmission session) at the first
    /// block boundary after this many frames in one epoch.
    pub rotation_frames: Option<u64>,
    /// A single write blocked for longer than this is treated as a hang.
    pub stall_timeout: Option<Duration>,
    /// Dropped ticks up to this many are filled with the last picture and
    /// silence so the encoded timeline keeps the clock's (04: repeat the
    /// last frame only within a short bound, proposed 1 s).
    pub gap_fill_frames: u64,
    /// At most `gap_fill_frames` filled frames per this many ticks, so a
    /// persistently slow encoder cannot fall ever further behind; a gap past
    /// either bound starts a new media epoch instead.
    pub gap_fill_window: u64,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            queue_frames: 3,
            restart_budget: 5,
            restart_window: Duration::from_secs(300),
            backoff_initial: Duration::from_millis(500),
            backoff_max: Duration::from_secs(30),
            healthy_after: Duration::from_secs(60),
            rotation_frames: None,
            stall_timeout: Some(Duration::from_secs(10)),
            gap_fill_frames: 30,
            gap_fill_window: 300,
        }
    }
}

/// Restart accounting, separated from the thread so it can be tested with
/// invented instants.
#[derive(Debug)]
pub struct RestartPolicy {
    budget: u32,
    window: Duration,
    backoff_initial: Duration,
    backoff_max: Duration,
    healthy_after: Duration,
    failures: VecDeque<Instant>,
    consecutive: u32,
}

impl RestartPolicy {
    pub fn new(config: &SupervisorConfig) -> Self {
        Self {
            budget: config.restart_budget,
            window: config.restart_window,
            backoff_initial: config.backoff_initial,
            backoff_max: config.backoff_max,
            healthy_after: config.healthy_after,
            failures: VecDeque::new(),
            consecutive: 0,
        }
    }

    /// Record a failure of an encoder that had been running for `ran_for`.
    /// Returns how long to wait before the next start, or `Err` with the
    /// number of failures in the window when the budget is spent.
    pub fn failure(&mut self, now: Instant, ran_for: Duration) -> Result<Duration, u32> {
        if ran_for >= self.healthy_after {
            self.consecutive = 0;
        }
        while self
            .failures
            .front()
            .is_some_and(|&t| now.duration_since(t) > self.window)
        {
            self.failures.pop_front();
        }
        self.failures.push_back(now);
        match u32::try_from(self.failures.len()) {
            Ok(recent) if recent <= self.budget => {}
            recent => return Err(recent.unwrap_or(u32::MAX)),
        }
        let exponent = self.consecutive.min(16);
        self.consecutive += 1;
        Ok(self
            .backoff_initial
            .saturating_mul(1u32 << exponent)
            .min(self.backoff_max))
    }
}

#[derive(Default)]
struct Shared {
    fatal: Mutex<Option<String>>,
    /// When the supervisor entered the encoder call it is currently inside.
    busy_since: Mutex<Option<Instant>>,
    abort: Mutex<Option<AbortHandle>>,
}

/// The clock thread's end of the encoder queue.
pub struct FrameQueue {
    tx: SyncSender<MediaFrame>,
    /// Frames refused since the last one accepted.
    dropped: std::cell::Cell<u64>,
}

impl FrameQueue {
    /// Non-blocking. `false` means the queue was full (or the supervisor has
    /// gone) and the frame was dropped. An accepted frame carries how many
    /// were refused just before it (`MediaFrame::queue_dropped`).
    pub fn offer(&self, mut frame: MediaFrame) -> bool {
        frame.queue_dropped += self.dropped.get();
        match self.tx.try_send(frame) {
            Ok(()) => {
                self.dropped.set(0);
                true
            }
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => {
                self.dropped.set(self.dropped.get() + 1);
                false
            }
        }
    }

    /// Blocking, for faster-than-real-time runs where nothing may be dropped.
    pub fn send_blocking(&self, frame: MediaFrame) -> bool {
        self.tx.send(frame).is_ok()
    }
}

pub struct Supervisor {
    thread: JoinHandle<()>,
    shared: Arc<Shared>,
    stall_timeout: Option<Duration>,
}

/// Start the supervisor thread. The encoder itself is started lazily when the
/// first frame arrives.
pub fn spawn(
    factory: Box<dyn EncoderFactory>,
    config: SupervisorConfig,
    counters: Arc<Counters>,
) -> (FrameQueue, Supervisor) {
    let (tx, rx) = mpsc::sync_channel(config.queue_frames);
    let shared = Arc::new(Shared::default());
    let stall_timeout = config.stall_timeout;
    let worker = Worker {
        factory,
        policy: RestartPolicy::new(&config),
        config,
        counters,
        shared: Arc::clone(&shared),
        encoder: None,
        epoch: 0,
        frames_in_epoch: 0,
        started_at: Instant::now(),
        not_before: None,
        next_tick: None,
        last_video: None,
        silence: Vec::new(),
        fill_window: (0, 0),
    };
    let thread = thread::Builder::new()
        .name("encoder-supervisor".into())
        .spawn(move || worker.run(rx))
        .expect("spawn encoder supervisor");
    (
        FrameQueue {
            tx,
            dropped: std::cell::Cell::new(0),
        },
        Supervisor {
            thread,
            shared,
            stall_timeout,
        },
    )
}

impl Supervisor {
    /// Set once the restart budget is exhausted; the engine must stop.
    pub fn fatal(&self) -> Option<String> {
        self.shared.fatal.lock().unwrap().clone()
    }

    /// A cheap handle for the engine and housekeeping threads.
    pub fn monitor(&self) -> SupervisorMonitor {
        SupervisorMonitor {
            shared: Arc::clone(&self.shared),
            stall_timeout: self.stall_timeout,
        }
    }

    /// Close the queue, let the encoder flush, and wait for the thread. If it
    /// does not finish within `grace` the encoder is aborted.
    pub fn finish(self, queue: FrameQueue, grace: Duration) -> Result<(), String> {
        drop(queue);
        let deadline = Instant::now() + grace;
        while !self.thread.is_finished() {
            if Instant::now() >= deadline {
                if let Some(abort) = self.shared.abort.lock().unwrap().clone() {
                    abort();
                }
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let joined = self.thread.join();
        if joined.is_err() {
            return Err("encoder supervisor panicked".into());
        }
        match self.shared.fatal.lock().unwrap().clone() {
            Some(message) => Err(message),
            None => Ok(()),
        }
    }
}

#[derive(Clone)]
pub struct SupervisorMonitor {
    shared: Arc<Shared>,
    stall_timeout: Option<Duration>,
}

impl SupervisorMonitor {
    pub fn fatal(&self) -> Option<String> {
        self.shared.fatal.lock().unwrap().clone()
    }

    /// Abort the encoder if one call into it has been blocked for too long.
    /// Returns true when it did. Call periodically from a housekeeping thread.
    pub fn check_stall(&self) -> bool {
        let Some(limit) = self.stall_timeout else {
            return false;
        };
        let stalled = self
            .shared
            .busy_since
            .lock()
            .unwrap()
            .is_some_and(|since| since.elapsed() > limit);
        if stalled && let Some(abort) = self.shared.abort.lock().unwrap().clone() {
            abort();
            return true;
        }
        false
    }
}

struct Worker {
    factory: Box<dyn EncoderFactory>,
    policy: RestartPolicy,
    config: SupervisorConfig,
    counters: Arc<Counters>,
    shared: Arc<Shared>,
    encoder: Option<Box<dyn Encoder>>,
    epoch: u64,
    frames_in_epoch: u64,
    started_at: Instant,
    /// Backoff: no restart attempt before this instant.
    not_before: Option<Instant>,
    /// The tick the current epoch expects next.
    next_tick: Option<u64>,
    /// Picture and silence used to fill a short gap.
    last_video: Option<Arc<Vec<u8>>>,
    silence: Vec<f32>,
    /// (first tick of the accounting window, frames filled in it).
    fill_window: (u64, u64),
}

impl Worker {
    fn run(mut self, rx: Receiver<MediaFrame>) {
        // Ends when the engine drops its end of the queue.
        for frame in rx {
            if self.shared.fatal.lock().unwrap().is_some() {
                continue; // keep draining so the clock thread sees a free queue
            }
            self.handle(&frame);
        }
        if let Some(encoder) = self.encoder.take() {
            self.set_abort(None);
            if let Err(err) = self.busy(|| encoder.finish()) {
                eprintln!("station-playout: encoder did not finish cleanly: {err}");
            }
        }
    }

    fn handle(&mut self, frame: &MediaFrame) {
        let rotation_due = self
            .config
            .rotation_frames
            .is_some_and(|limit| self.frames_in_epoch >= limit);
        if rotation_due
            && frame.block_boundary
            && let Some(encoder) = self.encoder.take()
        {
            self.set_abort(None);
            stats::inc(&self.counters.planned_rotations);
            eprintln!(
                "station-playout: planned session rotation after {} frames in epoch {}",
                self.frames_in_epoch, self.epoch
            );
            if let Err(err) = self.busy(|| encoder.finish()) {
                eprintln!("station-playout: encoder did not finish cleanly at rotation: {err}");
            }
        }

        if self.encoder.is_some() && !self.bridge_gap(frame.tick, frame.queue_dropped) {
            self.new_timeline_epoch(frame.tick);
        }

        if self.encoder.is_none() {
            if self.not_before.is_some_and(|t| Instant::now() < t) {
                stats::inc(&self.counters.frames_discarded_encoder_down);
                return;
            }
            self.not_before = None;
            self.epoch += 1;
            self.counters
                .media_epoch
                .store(self.epoch, Ordering::Relaxed);
            self.frames_in_epoch = 0;
            self.next_tick = None;
            self.fill_window = (frame.tick, 0);
            self.started_at = Instant::now();
            let epoch = self.epoch;
            self.shared
                .busy_since
                .lock()
                .unwrap()
                .replace(Instant::now());
            let started = self.factory.start(epoch);
            self.shared.busy_since.lock().unwrap().take();
            match started {
                Ok(encoder) => {
                    self.set_abort(Some(encoder.abort_handle()));
                    self.encoder = Some(encoder);
                }
                Err(err) => {
                    stats::inc(&self.counters.frames_discarded_encoder_down);
                    self.failed(&format!("encoder failed to start: {err}"));
                    return;
                }
            }
        }

        if self.write(frame.tick, &frame.video, &frame.audio) {
            self.last_video = Some(Arc::clone(&frame.video));
            if self.silence.len() != frame.audio.len() {
                self.silence = vec![0.0; frame.audio.len()];
            }
        }
    }

    /// Make the epoch's timeline reach `tick`: true when it already does or
    /// a short gap was filled; false when the gap is too long (or the tick
    /// went backwards) and a new epoch must start. The `queue_dropped` ticks
    /// at the end of the gap are always filled: the clock did not step, the
    /// encoder fell behind, and restarting it would cut the stream.
    fn bridge_gap(&mut self, tick: u64, queue_dropped: u64) -> bool {
        let Some(expected) = self.next_tick else {
            return true;
        };
        if tick == expected {
            return true;
        }
        let Some(gap) = tick.checked_sub(expected) else {
            return false;
        };
        let (window_start, filled) = &mut self.fill_window;
        if tick - *window_start >= self.config.gap_fill_window {
            *window_start = tick;
            *filled = 0;
        }
        let stepped = gap - queue_dropped.min(gap);
        if stepped > self.config.gap_fill_frames || *filled + stepped > self.config.gap_fill_frames
        {
            return false;
        }
        *filled += stepped;
        let (Some(video), silence) = (self.last_video.clone(), std::mem::take(&mut self.silence))
        else {
            return false;
        };
        let mut ok = true;
        for t in expected..tick {
            if !self.write(t, &video, &silence) {
                ok = false;
                break;
            }
            stats::inc(&self.counters.frames_filled);
        }
        self.silence = silence;
        // A failed fill already dropped the encoder; the restart handles it.
        ok || self.encoder.is_none()
    }

    /// End the current epoch cleanly at a timeline discontinuity; the next
    /// frame starts a new one.
    fn new_timeline_epoch(&mut self, tick: u64) {
        stats::inc(&self.counters.timeline_epochs);
        eprintln!(
            "station-playout: media timeline discontinuity at tick {tick} (epoch {} expected tick {:?}); \
             ending the epoch and starting media epoch {}",
            self.epoch,
            self.next_tick,
            self.epoch + 1
        );
        if let Some(encoder) = self.encoder.take() {
            self.set_abort(None);
            if let Err(err) = self.busy(|| encoder.finish()) {
                eprintln!(
                    "station-playout: encoder did not finish cleanly at the discontinuity: {err}"
                );
            }
        }
    }

    /// One write into the live encoder. False (and the encoder dropped and
    /// the failure counted) when it fails.
    fn write(&mut self, tick: u64, video: &[u8], audio: &[f32]) -> bool {
        let Some(encoder) = self.encoder.as_mut() else {
            return false;
        };
        self.shared
            .busy_since
            .lock()
            .unwrap()
            .replace(Instant::now());
        let result = encoder.write(tick, video, audio);
        self.shared.busy_since.lock().unwrap().take();
        match result {
            Ok(()) => {
                self.frames_in_epoch += 1;
                self.next_tick = Some(tick + 1);
                true
            }
            Err(err) => {
                self.set_abort(None);
                // Dropping the encoder tears the child process down.
                self.encoder = None;
                self.failed(&format!(
                    "encoder write failed after {} frames: {err}",
                    self.frames_in_epoch
                ));
                false
            }
        }
    }

    fn busy<T>(&self, call: impl FnOnce() -> T) -> T {
        self.shared
            .busy_since
            .lock()
            .unwrap()
            .replace(Instant::now());
        let out = call();
        self.shared.busy_since.lock().unwrap().take();
        out
    }

    fn set_abort(&self, handle: Option<AbortHandle>) {
        *self.shared.abort.lock().unwrap() = handle;
    }

    fn failed(&mut self, what: &str) {
        stats::inc(&self.counters.encoder_restarts);
        let now = Instant::now();
        match self
            .policy
            .failure(now, now.duration_since(self.started_at))
        {
            Ok(backoff) => {
                eprintln!(
                    "station-playout: {what} (epoch {}); restarting in {} ms",
                    self.epoch,
                    backoff.as_millis()
                );
                self.not_before = Some(now + backoff);
            }
            Err(recent) => {
                let message = format!(
                    "{what}; restart budget exhausted ({recent} failures within {} s, budget {}), stopping",
                    self.config.restart_window.as_secs(),
                    self.config.restart_budget
                );
                eprintln!("station-playout: {message}");
                *self.shared.fatal.lock().unwrap() = Some(message);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
