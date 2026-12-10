//! A fake encoder that records what it was given, for supervisor and engine tests.

use super::*;
use std::sync::Condvar;
use std::sync::atomic::{AtomicBool, AtomicU64};

/// What a fake encoder saw, shared with the test.
#[derive(Default)]
pub struct Recorder {
    /// (epoch, first byte of the picture, first audio sample)
    pub frames: Mutex<Vec<(u64, u8, f32)>>,
    /// (epoch, tick) of every write, in order.
    pub ticks: Mutex<Vec<(u64, u64)>>,
    pub starts: AtomicU64,
    /// Calls to `write` that have begun (including one that is blocked).
    pub writes_entered: AtomicU64,
    pub finishes: AtomicU64,
    /// While true, `write` blocks.
    pub stalled: Mutex<bool>,
    pub wake: Condvar,
    /// Fail every write while true.
    pub fail_writes: AtomicBool,
    /// Fail `start` while true.
    pub fail_starts: AtomicBool,
    pub aborted: AtomicBool,
}

impl Recorder {
    pub fn stall(&self, on: bool) {
        *self.stalled.lock().unwrap() = on;
        self.wake.notify_all();
    }

    pub fn frame_count(&self) -> usize {
        self.frames.lock().unwrap().len()
    }
}

pub struct FakeEncoder {
    pub epoch: u64,
    pub recorder: Arc<Recorder>,
}

impl Encoder for FakeEncoder {
    fn write(&mut self, tick: u64, video: &[u8], audio: &[f32]) -> io::Result<()> {
        self.recorder.writes_entered.fetch_add(1, Ordering::Relaxed);
        let mut stalled = self.recorder.stalled.lock().unwrap();
        while *stalled && !self.recorder.aborted.load(Ordering::Relaxed) {
            stalled = self.recorder.wake.wait(stalled).unwrap();
        }
        drop(stalled);
        if self.recorder.aborted.swap(false, Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "aborted"));
        }
        if self.recorder.fail_writes.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "fake encoder died",
            ));
        }
        self.recorder
            .frames
            .lock()
            .unwrap()
            .push((self.epoch, video[0], audio[0]));
        self.recorder.ticks.lock().unwrap().push((self.epoch, tick));
        Ok(())
    }

    fn finish(self: Box<Self>) -> io::Result<()> {
        self.recorder.finishes.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn abort_handle(&self) -> AbortHandle {
        let recorder = Arc::clone(&self.recorder);
        Arc::new(move || {
            recorder.aborted.store(true, Ordering::Relaxed);
            recorder.wake.notify_all();
        })
    }
}

pub struct FakeFactory(pub Arc<Recorder>);

impl EncoderFactory for FakeFactory {
    fn start(&mut self, epoch: u64) -> io::Result<Box<dyn Encoder>> {
        self.0.starts.fetch_add(1, Ordering::Relaxed);
        if self.0.fail_starts.load(Ordering::Relaxed) {
            return Err(io::Error::other("fake start failure"));
        }
        Ok(Box::new(FakeEncoder {
            epoch,
            recorder: Arc::clone(&self.0),
        }))
    }
}

pub fn frame(tick: u64, block_boundary: bool) -> MediaFrame {
    #[expect(
        clippy::cast_precision_loss,
        reason = "The encoder fixture stores the small test tick as an f32 audio marker"
    )]
    let sample = tick as f32;
    MediaFrame {
        tick,
        video: Arc::new(vec![tick.to_le_bytes()[0]; 4]),
        audio: vec![sample; 2],
        block_boundary,
        queue_dropped: 0,
    }
}

/// Poll until `condition` holds; panics after five seconds.
pub fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}
