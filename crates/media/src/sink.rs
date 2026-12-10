//! Where the encoder's FLV goes: a file for offline work, or the transmitter's
//! Unix socket for air. The encoder output is cut into tags first so that
//! everything downstream can drop and resume on tag boundaries.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use station_flv::{Header, Tag, header_bytes};

use crate::stats::{self, Counters};

/// Consumes one encoder's output. `begin_epoch` is called before the first
/// byte of every encoder generation, `end_epoch` when its output ends.
pub trait FlvSink: Send {
    fn begin_epoch(&mut self, epoch: u64);
    fn header(&mut self, header: Header);
    fn tag(&mut self, tag: &Tag);
    fn end_epoch(&mut self);
    /// Flush and release; called once at shutdown.
    fn close(&mut self) {}
}

/// The sinks of a run, plus measurements of what the encoder actually made.
pub struct SinkSet {
    sinks: Vec<Box<dyn FlvSink>>,
    counters: Arc<Counters>,
    gop_frames: u64,
    frames_since_key: Option<u64>,
    bytes_since_key: u64,
    last_key_ts: Option<u32>,
}

pub type SharedSinks = Arc<Mutex<SinkSet>>;

impl SinkSet {
    pub fn new(sinks: Vec<Box<dyn FlvSink>>, counters: Arc<Counters>, gop_frames: u64) -> Self {
        Self {
            sinks,
            counters,
            gop_frames,
            frames_since_key: None,
            bytes_since_key: 0,
            last_key_ts: None,
        }
    }

    pub fn shared(self) -> SharedSinks {
        Arc::new(Mutex::new(self))
    }

    pub fn begin_epoch(&mut self, epoch: u64) {
        self.frames_since_key = None;
        self.bytes_since_key = 0;
        self.last_key_ts = None;
        for sink in &mut self.sinks {
            sink.begin_epoch(epoch);
        }
    }

    pub fn header(&mut self, header: Header) {
        for sink in &mut self.sinks {
            sink.header(header);
        }
    }

    pub fn tag(&mut self, tag: &Tag) {
        let counters = &self.counters;
        stats::add(&counters.encoded_bytes, tag.encoded_len() as u64);
        if tag.is_video_keyframe() {
            stats::inc(&counters.encoded_keyframes);
            if let Some(frames) = self.frames_since_key {
                stats::set(&counters.keyframe_interval_frames, frames);
                if frames != self.gop_frames {
                    stats::inc(&counters.keyframe_interval_violations);
                }
            }
            if let Some(previous) = self.last_key_ts
                && tag.timestamp_ms > previous
            {
                let kbps = self.bytes_since_key * 8 / u64::from(tag.timestamp_ms - previous);
                stats::set(&counters.encoded_kbps_last_gop, kbps);
            }
            self.frames_since_key = Some(0);
            self.bytes_since_key = 0;
            self.last_key_ts = Some(tag.timestamp_ms);
        }
        if tag.is_video_frame() {
            stats::inc(&counters.encoded_video_frames);
            if let Some(frames) = self.frames_since_key.as_mut() {
                *frames += 1;
            }
        } else if tag.is_aac_frame() {
            stats::inc(&counters.encoded_audio_frames);
        }
        self.bytes_since_key += tag.encoded_len() as u64;
        for sink in &mut self.sinks {
            sink.tag(tag);
        }
    }

    pub fn end_epoch(&mut self) {
        for sink in &mut self.sinks {
            sink.end_epoch();
        }
    }

    pub fn close(&mut self) {
        for sink in &mut self.sinks {
            sink.close();
        }
    }
}

/// Writes FLV to a file. A second encoder epoch (after a restart) goes to a
/// sibling file, because one FLV file cannot hold two timelines.
pub struct FileSink {
    path: PathBuf,
    out: Option<BufWriter<File>>,
    written: Vec<PathBuf>,
    error: Option<io::Error>,
}

impl FileSink {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            out: None,
            written: Vec::new(),
            error: None,
        }
    }

    fn path_for(&self, epoch: u64) -> PathBuf {
        if epoch <= 1 {
            return self.path.clone();
        }
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("out");
        let ext = self
            .path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("flv");
        self.path
            .with_file_name(format!("{stem}.epoch{epoch}.{ext}"))
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Some(out) = self.out.as_mut()
            && let Err(err) = out.write_all(bytes)
        {
            eprintln!(
                "station-playout: writing {} failed: {err}",
                self.path.display()
            );
            self.error = Some(err);
            self.out = None;
        }
    }
}

impl FlvSink for FileSink {
    fn begin_epoch(&mut self, epoch: u64) {
        self.end_epoch();
        let path = self.path_for(epoch);
        match File::create(&path) {
            Ok(file) => {
                self.out = Some(BufWriter::with_capacity(1 << 20, file));
                self.written.push(path);
            }
            Err(err) => {
                eprintln!("station-playout: cannot create {}: {err}", path.display());
                self.error = Some(err);
            }
        }
    }

    fn header(&mut self, header: Header) {
        self.write(&header_bytes(header.has_audio, header.has_video));
    }

    fn tag(&mut self, tag: &Tag) {
        let mut bytes = Vec::with_capacity(tag.encoded_len());
        tag.encode_into(&mut bytes);
        self.write(&bytes);
        // Hand each tag over as it is produced. The output may be a pipe or
        // a file read while it grows (`tools/demo.sh --watch`); without this
        // the 1 MiB buffer released about 1.9 s of media at a time.
        if let Some(out) = self.out.as_mut()
            && let Err(err) = out.flush()
        {
            eprintln!(
                "station-playout: writing {} failed: {err}",
                self.path.display()
            );
            self.error = Some(err);
            self.out = None;
        }
    }

    fn end_epoch(&mut self) {
        if let Some(mut out) = self.out.take()
            && let Err(err) = out.flush()
        {
            eprintln!(
                "station-playout: flushing {} failed: {err}",
                self.path.display()
            );
            self.error = Some(err);
        }
    }

    fn close(&mut self) {
        self.end_epoch();
    }
}

#[derive(Debug, Clone)]
pub struct SocketSinkConfig {
    pub path: PathBuf,
    /// Most media (by timestamp span) that may wait for the transmitter.
    pub max_queue_ms: u32,
    /// And the most bytes, whatever the timestamps say.
    pub max_queue_bytes: usize,
    /// Never drop: block the encoder output instead. Only for
    /// faster-than-real-time runs, where there is no clock to protect.
    pub lossless: bool,
    pub write_timeout: Duration,
    pub reconnect_interval: Duration,
}

impl SocketSinkConfig {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            max_queue_ms: 2_000,
            max_queue_bytes: 4 * 1024 * 1024,
            lossless: false,
            // Longer than the transmitter's own network write timeout, so a
            // network stall is handled there (and by the queue cap here)
            // without tearing down this connection as well.
            write_timeout: Duration::from_secs(10),
            reconnect_interval: Duration::from_millis(250),
        }
    }
}

enum Item {
    /// FLV header and cached codec configuration, first thing on a connection.
    Preamble(Vec<u8>),
    Tag {
        timestamp_ms: u32,
        bytes: Vec<u8>,
    },
}

impl Item {
    fn bytes(&self) -> &[u8] {
        match self {
            Item::Preamble(bytes) | Item::Tag { bytes, .. } => bytes,
        }
    }
}

#[derive(Default)]
struct SocketState {
    queue: VecDeque<Item>,
    queued_bytes: usize,
    connected: bool,
    /// The preamble for the current connection is queued or already written.
    preamble_done: bool,
    /// Discard until the next video keyframe.
    need_keyframe: bool,
    /// Bumped to make the writer thread drop its connection.
    generation: u64,
    header: Option<Header>,
    metadata: Option<Tag>,
    avc_config: Option<Tag>,
    aac_config: Option<Tag>,
    /// A tag is being written right now (so the queue is not really drained).
    writing: bool,
    closing: bool,
}

impl SocketState {
    fn clear_queue(&mut self) {
        if self
            .queue
            .iter()
            .any(|item| matches!(item, Item::Preamble(_)))
        {
            self.preamble_done = false;
        }
        self.queue.clear();
        self.queued_bytes = 0;
    }

    fn span_ms(&self) -> u32 {
        let mut stamps = self.queue.iter().filter_map(|item| match item {
            Item::Tag { timestamp_ms, .. } => Some(*timestamp_ms),
            Item::Preamble(_) => None,
        });
        match (stamps.next(), stamps.next_back()) {
            (Some(first), Some(last)) => last.saturating_sub(first),
            _ => 0,
        }
    }
}

struct SocketShared {
    config: SocketSinkConfig,
    state: Mutex<SocketState>,
    wake: Condvar,
    counters: Arc<Counters>,
}

/// Streams FLV to the transmitter. One connection carries one well-formed FLV
/// stream: header, metadata and codec configuration, then media starting at a
/// keyframe. While the transmitter is away media is discarded, not stored.
pub struct SocketSink {
    shared: Arc<SocketShared>,
    thread: Option<JoinHandle<()>>,
}

impl SocketSink {
    pub fn new(config: SocketSinkConfig, counters: Arc<Counters>) -> Self {
        let shared = Arc::new(SocketShared {
            config,
            state: Mutex::new(SocketState {
                need_keyframe: true,
                ..SocketState::default()
            }),
            wake: Condvar::new(),
            counters,
        });
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("transmit-socket".into())
            .spawn(move || writer(&worker))
            .expect("spawn socket sink thread");
        Self {
            shared,
            thread: Some(thread),
        }
    }
}

impl SocketSink {
    /// Give queued media a moment to leave; a lossless run waits longer.
    fn drain(&self) {
        let shared = &self.shared;
        let limit = if shared.config.lossless {
            Duration::from_secs(60)
        } else {
            Duration::from_millis(500)
        };
        let deadline = Instant::now() + limit;
        let mut state = shared.state.lock().unwrap();
        while (state.writing || !state.queue.is_empty())
            && state.connected
            && Instant::now() < deadline
        {
            state = shared
                .wake
                .wait_timeout(state, Duration::from_millis(20))
                .unwrap()
                .0;
        }
    }
}

impl FlvSink for SocketSink {
    fn begin_epoch(&mut self, _epoch: u64) {
        let shared = &self.shared;
        let mut state = shared.state.lock().unwrap();
        // A new encoder means new timestamps and new codec configuration: the
        // transmitter must see it as a new stream, so force a new connection.
        if state.header.is_some() || state.avc_config.is_some() {
            state.generation += 1;
            state.connected = false;
            stats::set(&shared.counters.sink_connected, 0);
        }
        state.clear_queue();
        state.header = None;
        state.metadata = None;
        state.avc_config = None;
        state.aac_config = None;
        state.need_keyframe = true;
        state.preamble_done = false;
        shared.wake.notify_all();
    }

    fn header(&mut self, header: Header) {
        self.shared.state.lock().unwrap().header = Some(header);
    }

    fn tag(&mut self, tag: &Tag) {
        let shared = &self.shared;
        let config = &shared.config;
        let mut state = shared.state.lock().unwrap();

        // Always remember what a new connection will need first.
        if tag.is_metadata() {
            state.metadata = Some(tag.clone());
            return;
        }
        if tag.is_avc_sequence_header() {
            state.avc_config = Some(tag.clone());
            return;
        }
        if tag.is_aac_sequence_header() {
            state.aac_config = Some(tag.clone());
            return;
        }

        if config.lossless {
            while !state.connected && !state.closing {
                state = shared.wake.wait(state).unwrap();
            }
        }
        if !state.connected {
            stats::inc(&shared.counters.sink_dropped_tags);
            return;
        }

        if state.need_keyframe {
            if !tag.is_video_keyframe() {
                stats::inc(&shared.counters.sink_dropped_tags);
                return;
            }
            state.need_keyframe = false;
        }
        if !state.preamble_done {
            let header = state.header.unwrap_or(Header {
                has_audio: true,
                has_video: true,
            });
            let mut bytes = header_bytes(header.has_audio, header.has_video).to_vec();
            for config_tag in [&state.metadata, &state.avc_config, &state.aac_config]
                .into_iter()
                .flatten()
            {
                config_tag.encode_into(&mut bytes);
            }
            state.queued_bytes += bytes.len();
            state.queue.push_back(Item::Preamble(bytes));
            state.preamble_done = true;
        }

        let mut bytes = Vec::with_capacity(tag.encoded_len());
        tag.encode_into(&mut bytes);

        let over = |state: &SocketState, extra: usize| {
            state.span_ms() > config.max_queue_ms
                || state.queued_bytes + extra > config.max_queue_bytes
        };
        if config.lossless {
            while over(&state, bytes.len()) && state.connected && !state.closing {
                state = shared.wake.wait(state).unwrap();
            }
        } else if over(&state, bytes.len()) {
            // The transmitter is not keeping up. Old media is worthless:
            // throw the backlog away and resume at the next keyframe.
            let dropped = state.queue.len() as u64 + 1;
            state.clear_queue();
            state.need_keyframe = true;
            stats::inc(&shared.counters.sink_overflows);
            stats::add(&shared.counters.sink_dropped_tags, dropped);
            return;
        }
        state.queued_bytes += bytes.len();
        state.queue.push_back(Item::Tag {
            timestamp_ms: tag.timestamp_ms,
            bytes,
        });
        shared.wake.notify_all();
    }

    fn end_epoch(&mut self) {
        // The encoder has ended (rotation, restart or shutdown). Let what it
        // produced leave before the next epoch resets the connection. This
        // runs on the encoder's output thread, never on the clock thread.
        self.drain();
    }

    fn close(&mut self) {
        let shared = &self.shared;
        {
            self.drain();
            let mut state = shared.state.lock().unwrap();
            state.closing = true;
            shared.wake.notify_all();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for SocketSink {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.close();
        }
    }
}

fn writer(shared: &SocketShared) {
    let config = &shared.config;
    let counters = &shared.counters;
    loop {
        // Connect, retrying for as long as it takes.
        let (mut stream, generation) = loop {
            if shared.state.lock().unwrap().closing {
                return;
            }
            match UnixStream::connect(&config.path) {
                Ok(stream) => {
                    let _ = stream.set_write_timeout(Some(config.write_timeout));
                    let mut state = shared.state.lock().unwrap();
                    state.clear_queue();
                    state.connected = true;
                    state.need_keyframe = true;
                    state.preamble_done = false;
                    stats::set(&counters.sink_connected, 1);
                    stats::inc(&counters.sink_connects);
                    shared.wake.notify_all();
                    break (stream, state.generation);
                }
                Err(_) => thread::sleep(config.reconnect_interval),
            }
        };
        eprintln!(
            "station-playout: connected to transmitter socket {}",
            config.path.display()
        );

        // Drain the queue into the socket until something goes wrong.
        let mut encoder_restarted = false;
        let reason = loop {
            let item = {
                let mut state = shared.state.lock().unwrap();
                loop {
                    if state.generation != generation {
                        break None;
                    }
                    if let Some(item) = state.queue.pop_front() {
                        state.queued_bytes -= item.bytes().len();
                        state.writing = true;
                        break Some(item);
                    }
                    if state.closing {
                        return;
                    }
                    state = shared
                        .wake
                        .wait_timeout(state, Duration::from_millis(200))
                        .unwrap()
                        .0;
                }
            };
            let Some(item) = item else {
                encoder_restarted = true;
                break "new encoder epoch".to_string();
            };
            let result = stream.write_all(item.bytes());
            let mut state = shared.state.lock().unwrap();
            state.writing = false;
            shared.wake.notify_all();
            match result {
                Ok(()) => stats::add(&counters.sink_bytes, item.bytes().len() as u64),
                Err(err) => break err.to_string(),
            }
            drop(state);
        };

        let _ = stream.shutdown(std::net::Shutdown::Both);
        let mut state = shared.state.lock().unwrap();
        state.connected = false;
        state.writing = false;
        state.clear_queue();
        state.need_keyframe = true;
        state.preamble_done = false;
        stats::set(&counters.sink_connected, 0);
        shared.wake.notify_all();
        let closing = state.closing;
        drop(state);
        eprintln!(
            "station-playout: transmitter socket closed ({reason}); media is discarded until it returns"
        );
        if closing {
            return;
        }
        // After a failure pause briefly so a dying transmitter is not
        // hammered. After an encoder restart reconnect at once: the new
        // encoder's first keyframe is only a moment away.
        if !encoder_restarted {
            thread::sleep(config.reconnect_interval.min(Duration::from_millis(100)));
        }
    }
}

#[cfg(test)]
mod tests;
