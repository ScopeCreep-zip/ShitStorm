//! The FFmpeg encoder backend.
//!
//! `ffmpeg` runs as a child process with exactly three data paths: raw RGBA
//! frames on file descriptor 3, raw float PCM on file descriptor 4, and FLV on
//! its standard output. It is given no URL, no network protocol, no
//! credential and almost no environment. Whatever is to be done with the FLV
//! (file, transmitter socket) happens in this process, not in FFmpeg.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, PipeWriter, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use station_contracts::TransmissionProfile;
use station_flv::{Event, Parser};

use crate::encoder::{AbortHandle, Encoder, EncoderFactory};
use crate::sink::{FlvSink, SharedSinks, SinkSet};
use crate::stats::Counters;

/// File descriptors the child reads raw media from.
const VIDEO_FD: i32 = 3;
const AUDIO_FD: i32 = 4;

/// Audio chunks (one per frame) that may wait for FFmpeg before the encoder is
/// declared stuck. Two seconds at 30 fps.
const AUDIO_BACKLOG_CHUNKS: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoder {
    /// Software, libx264.
    X264,
    /// Intel/AMD hardware through VA-API (Linux only).
    Vaapi,
}

impl VideoEncoder {
    pub fn name(self) -> &'static str {
        match self {
            VideoEncoder::X264 => "x264",
            VideoEncoder::Vaapi => "vaapi",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FfmpegConfig {
    /// Absolute path of the `ffmpeg` executable.
    pub ffmpeg: PathBuf,
    pub encoder: VideoEncoder,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub sample_rate: u32,
    pub video_bps: u32,
    pub audio_bps: u32,
    pub gop_frames: u32,
    pub x264_preset: String,
    /// `None` leaves x264's frame-threaded lookahead and B-frames on.
    pub x264_tune: Option<String>,
    pub vaapi_device: PathBuf,
}

impl FfmpegConfig {
    /// Build from the transmission profile, refusing anything this backend
    /// does not produce rather than quietly encoding something else.
    pub fn from_profile(
        ffmpeg: &Path,
        encoder: VideoEncoder,
        profile: &TransmissionProfile,
    ) -> Result<Self, String> {
        let expect = |field: &str, actual: &str, wanted: &str| {
            if actual.eq_ignore_ascii_case(wanted) {
                Ok(())
            } else {
                Err(format!(
                    "transmission profile {field} is `{actual}`; this encoder backend only produces `{wanted}`"
                ))
            }
        };
        expect("video_codec", &profile.video_codec, "h264")?;
        expect("profile", &profile.profile, "high")?;
        expect("pixel_format", &profile.pixel_format, "yuv420p")?;
        expect("color_primaries", &profile.color_primaries, "bt709")?;
        expect("color_transfer", &profile.color_transfer, "bt709")?;
        expect("color_space", &profile.color_space, "bt709")?;
        expect("color_range", &profile.color_range, "tv")?;
        expect("audio_codec", &profile.audio_codec, "aac-lc")?;
        if profile.channels != 2 {
            return Err(format!(
                "transmission profile has {} audio channels; only stereo is supported",
                profile.channels
            ));
        }
        if profile.fps_den != 1 || profile.fps_num == 0 {
            return Err("transmission profile frame rate must be a whole number".into());
        }
        if !profile.video_bps.is_multiple_of(1000) || !profile.audio_bps.is_multiple_of(1000) {
            return Err("transmission profile bitrates must be whole kilobits".into());
        }
        Ok(Self {
            ffmpeg: ffmpeg.to_path_buf(),
            encoder,
            width: profile.width,
            height: profile.height,
            fps: profile.fps_num,
            sample_rate: profile.sample_rate,
            video_bps: profile.video_bps,
            audio_bps: profile.audio_bps,
            gop_frames: profile.gop_frames,
            x264_preset: "veryfast".into(),
            x264_tune: Some("zerolatency".into()),
            vaapi_device: PathBuf::from("/dev/dri/renderD128"),
        })
    }

    pub fn frame_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    /// The complete FFmpeg argument list (without the program name).
    pub fn args(&self) -> Vec<OsString> {
        let video_k = format!("{}k", self.video_bps / 1000);
        let audio_k = format!("{}k", self.audio_bps / 1000);
        let gop = self.gop_frames.to_string();
        let mut args: Vec<OsString> = Vec::new();
        let mut push = |items: &[&str]| args.extend(items.iter().map(OsString::from));
        push(&[
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-loglevel",
            "warning",
        ]);
        if self.encoder == VideoEncoder::Vaapi {
            push(&["-vaapi_device", &self.vaapi_device.to_string_lossy()]);
        }
        // Input 0: raw pictures. Timestamps are implied by the frame count.
        push(&[
            "-protocol_whitelist",
            "pipe",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
            &format!("{}x{}", self.width, self.height),
            "-framerate",
            &self.fps.to_string(),
            "-i",
            &format!("pipe:{VIDEO_FD}"),
        ]);
        // Input 1: raw sound.
        push(&[
            "-protocol_whitelist",
            "pipe",
            "-f",
            "f32le",
            "-ar",
            &self.sample_rate.to_string(),
            "-ch_layout",
            "stereo",
            "-i",
            &format!("pipe:{AUDIO_FD}"),
        ]);
        push(&["-map", "0:v:0", "-map", "1:a:0"]);

        // Full-range RGB to limited-range BT.709 Y'CbCr, stated explicitly so
        // it does not depend on swscale's defaults (which are BT.601). The
        // colour description and square pixels are set on the frames
        // themselves: current FFmpeg takes the encoder's VUI from the filter
        // output, not from the output options alone.
        let convert = "scale=in_range=pc:out_range=tv:out_color_matrix=bt709:flags=accurate_rnd+full_chroma_int,\
                       setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709,setsar=1";
        match self.encoder {
            VideoEncoder::X264 => {
                push(&["-vf", &format!("{convert},format=yuv420p")]);
                push(&["-c:v", "libx264", "-preset", &self.x264_preset]);
                if let Some(tune) = &self.x264_tune {
                    push(&["-tune", tune]);
                }
                push(&["-profile:v", "high", "-pix_fmt", "yuv420p"]);
                push(&[
                    "-b:v", &video_k, "-minrate", &video_k, "-maxrate", &video_k, "-bufsize",
                    &video_k,
                ]);
                // Constant bitrate on the wire needs HRD signalling with filler.
                push(&["-x264-params", "nal-hrd=cbr:force-cfr=1"]);
                push(&["-g", &gop, "-keyint_min", &gop, "-sc_threshold", "0"]);
            }
            VideoEncoder::Vaapi => {
                push(&["-vf", &format!("{convert},format=nv12,hwupload")]);
                push(&[
                    "-c:v",
                    "h264_vaapi",
                    "-profile:v",
                    "high",
                    "-rc_mode",
                    "CBR",
                ]);
                push(&["-b:v", &video_k, "-maxrate", &video_k, "-bufsize", &video_k]);
                push(&[
                    "-g",
                    &gop,
                    "-keyint_min",
                    &gop,
                    "-sc_threshold",
                    "0",
                    "-bf",
                    "0",
                ]);
            }
        }
        push(&[
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-color_range",
            "tv",
            "-fps_mode",
            "cfr",
        ]);
        push(&["-c:a", "aac", "-profile:a", "aac_low", "-b:a", &audio_k]);
        push(&["-aac_is", "0"]); // FFmpeg 9.1 overshoots -2 dBTP with it (docs/08)
        push(&["-ar", &self.sample_rate.to_string(), "-ac", "2"]);
        push(&[
            "-f",
            "flv",
            "-flvflags",
            "no_duration_filesize",
            "-flush_packets",
            "1",
            "pipe:1",
        ]);
        args
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.ffmpeg);
        command.args(self.args());
        // Minimal environment: nothing inherited except what a VA-API driver
        // lookup needs on NixOS.
        command.env_clear();
        command.env("LC_ALL", "C");
        for name in ["LIBVA_DRIVER_NAME", "LIBVA_DRIVERS_PATH"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command.current_dir("/");
        command
    }
}

/// Find `name` on `PATH`, or validate an explicit path. The child is started
/// by absolute path so its own environment needs no `PATH`.
pub fn resolve_executable(explicit: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return match path.canonicalize() {
            Ok(found) if found.is_file() => Ok(found),
            _ => Err(format!("{} is not an executable file", path.display())),
        };
    }
    let path_var = std::env::var_os("PATH").ok_or("PATH is not set and no --ffmpeg was given")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
        .and_then(|found| found.canonicalize().ok())
        .ok_or_else(|| format!("`{name}` was not found on PATH; pass --ffmpeg <path>"))
}

fn dup_above(fd: &impl AsRawFd, minimum: i32) -> io::Result<OwnedFd> {
    // SAFETY: fcntl with F_DUPFD_CLOEXEC on a descriptor we own; the result,
    // when non-negative, is a new descriptor owned by nobody else.
    let duplicate = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, minimum) };
    if duplicate < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `duplicate` is a freshly created, valid descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(duplicate) })
}

#[cfg(target_os = "linux")]
fn enlarge_pipe(writer: &PipeWriter) {
    // Best effort: a 1 MiB pipe (the unprivileged maximum) instead of 64 KiB
    // cuts the wake-ups needed to move an 8 MiB frame.
    // SAFETY: fcntl on a descriptor we own; failure is harmless.
    unsafe {
        libc::fcntl(writer.as_raw_fd(), libc::F_SETPIPE_SZ, 1 << 20);
    }
}

#[cfg(not(target_os = "linux"))]
fn enlarge_pipe(_writer: &PipeWriter) {}

pub struct FfmpegEncoder {
    epoch: u64,
    frame_bytes: usize,
    child: Arc<Mutex<Child>>,
    video: Option<PipeWriter>,
    audio: Option<SyncSender<Vec<u8>>>,
    audio_thread: Option<JoinHandle<()>>,
    output_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
    log_tail: Arc<Mutex<Vec<String>>>,
    finished: bool,
    next_tick: Option<u64>,
}

impl FfmpegEncoder {
    /// Start FFmpeg. Its FLV output is parsed on a reader thread and handed to
    /// `sinks` tag by tag.
    pub fn start(config: &FfmpegConfig, epoch: u64, sinks: SharedSinks) -> io::Result<Self> {
        let (video_read, video_write) = io::pipe()?;
        let (audio_read, audio_write) = io::pipe()?;
        enlarge_pipe(&video_write);
        // Move the read ends out of the way of the numbers they are about to
        // be given in the child, so the two dup2 calls cannot collide.
        let video_high = dup_above(&video_read, 10)?;
        let audio_high = dup_above(&audio_read, 10)?;
        drop(video_read);
        drop(audio_read);
        let (video_raw, audio_raw) = (video_high.as_raw_fd(), audio_high.as_raw_fd());

        let mut command = config.command();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: the closure runs in the forked child before exec and only
        // calls dup2, which is async-signal-safe. dup2 clears close-on-exec on
        // the new descriptors; every other descriptor of ours is close-on-exec
        // (the Rust standard library opens them that way), so the child ends
        // up with stdin, stdout, stderr, 3 and 4 and nothing else.
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(video_raw, VIDEO_FD) < 0 || libc::dup2(audio_raw, AUDIO_FD) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = command.spawn().map_err(|err| {
            io::Error::new(
                err.kind(),
                format!("cannot start {}: {err}", config.ffmpeg.display()),
            )
        })?;
        drop(video_high);
        drop(audio_high);

        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let log_tail = Arc::new(Mutex::new(Vec::new()));

        let (audio_tx, audio_rx) = mpsc::sync_channel::<Vec<u8>>(AUDIO_BACKLOG_CHUNKS);
        let audio_thread = thread::Builder::new()
            .name("ffmpeg-audio-in".into())
            .spawn(move || {
                let mut pipe = audio_write;
                for chunk in audio_rx {
                    if pipe.write_all(&chunk).is_err() {
                        break;
                    }
                }
            })?;
        let output_thread = thread::Builder::new()
            .name("ffmpeg-flv-out".into())
            .spawn(move || read_output(stdout, epoch, &sinks))?;
        let tail = Arc::clone(&log_tail);
        let stderr_thread = thread::Builder::new()
            .name("ffmpeg-log".into())
            .spawn(move || read_log(stderr, epoch, &tail))?;

        Ok(Self {
            epoch,
            frame_bytes: config.frame_bytes(),
            child: Arc::new(Mutex::new(child)),
            video: Some(video_write),
            audio: Some(audio_tx),
            audio_thread: Some(audio_thread),
            output_thread: Some(output_thread),
            stderr_thread: Some(stderr_thread),
            log_tail,
            finished: false,
            next_tick: None,
        })
    }

    fn describe_failure(&self, err: &io::Error) -> io::Error {
        let tail = self.log_tail.lock().unwrap().join(" | ");
        let status = match self.child.lock().unwrap().try_wait() {
            Ok(Some(status)) => format!("ffmpeg exited ({status})"),
            _ => "ffmpeg still running".to_string(),
        };
        io::Error::new(err.kind(), format!("{err}; {status}; last log: [{tail}]"))
    }

    /// Close the inputs and wait for the child, killing it after `grace`.
    fn shut_down(&mut self, grace: Duration) -> io::Result<()> {
        self.finished = true;
        drop(self.video.take());
        drop(self.audio.take());
        // FFmpeg ends once both inputs reach end of file; the audio thread
        // closes its pipe after writing what is still queued.
        let deadline = Instant::now() + grace;
        let status = loop {
            let mut child = self.child.lock().unwrap();
            match child.try_wait()? {
                Some(status) => break status,
                None if Instant::now() >= deadline => {
                    let _ = child.kill();
                    break child.wait()?;
                }
                None => {}
            }
            drop(child);
            thread::sleep(Duration::from_millis(5));
        };
        // With the child gone a blocked audio write fails, so this returns.
        if let Some(thread) = self.audio_thread.take() {
            let _ = thread.join();
        }
        for thread in [self.output_thread.take(), self.stderr_thread.take()]
            .into_iter()
            .flatten()
        {
            let _ = thread.join();
        }
        if status.success() {
            Ok(())
        } else {
            let tail = self.log_tail.lock().unwrap().join(" | ");
            Err(io::Error::other(format!(
                "ffmpeg (epoch {}) ended with {status}; last log: [{tail}]",
                self.epoch
            )))
        }
    }
}

impl Encoder for FfmpegEncoder {
    fn write(&mut self, tick: u64, video: &[u8], audio: &[f32]) -> io::Result<()> {
        // Timestamps are implicit, so a skipped tick would shift everything
        // after it; the supervisor fills or re-epochs gaps before this.
        if self.next_tick.is_some_and(|next| next != tick) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "tick {tick} does not follow {:?} in epoch {}",
                    self.next_tick, self.epoch
                ),
            ));
        }
        self.next_tick = Some(tick + 1);
        if video.len() != self.frame_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "frame is {} bytes, expected {}",
                    video.len(),
                    self.frame_bytes
                ),
            ));
        }
        let mut pcm = Vec::with_capacity(audio.len() * 4);
        for sample in audio {
            pcm.extend_from_slice(&sample.to_le_bytes());
        }
        let audio_tx = self
            .audio
            .as_ref()
            .ok_or_else(|| io::Error::other("encoder already finished"))?;
        match audio_tx.try_send(pcm) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                let err = io::Error::new(io::ErrorKind::TimedOut, "ffmpeg stopped reading audio");
                return Err(self.describe_failure(&err));
            }
            Err(TrySendError::Disconnected(_)) => {
                let err = io::Error::new(io::ErrorKind::BrokenPipe, "ffmpeg audio pipe closed");
                return Err(self.describe_failure(&err));
            }
        }
        let pipe = self
            .video
            .as_mut()
            .ok_or_else(|| io::Error::other("encoder already finished"))?;
        pipe.write_all(video)
            .map_err(|err| self.describe_failure(&err))
    }

    fn finish(mut self: Box<Self>) -> io::Result<()> {
        self.shut_down(Duration::from_secs(15))
    }

    fn abort_handle(&self) -> AbortHandle {
        let child = Arc::clone(&self.child);
        Arc::new(move || {
            // try_lock: if the owner is already waiting on the child there is
            // nothing left to abort.
            if let Ok(mut child) = child.try_lock() {
                let _ = child.kill();
            }
        })
    }
}

impl Drop for FfmpegEncoder {
    fn drop(&mut self) {
        if !self.finished {
            // Not a clean end: do not let FFmpeg linger over buffered input.
            let _ = self.child.lock().unwrap().kill();
            let _ = self.shut_down(Duration::from_secs(2));
        }
    }
}

fn read_output(mut stdout: ChildStdout, epoch: u64, sinks: &SharedSinks) {
    sinks.lock().unwrap().begin_epoch(epoch);
    let mut parser = Parser::new();
    let mut buf = vec![0u8; 256 * 1024];
    'read: loop {
        let n = match stdout.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        parser.push(&buf[..n]);
        loop {
            match parser.next_event() {
                Ok(Some(Event::Header(header))) => sinks.lock().unwrap().header(header),
                Ok(Some(Event::Tag(tag))) => sinks.lock().unwrap().tag(&tag),
                Ok(None) => break,
                Err(err) => {
                    // Not expected from FFmpeg. Stop reading: closing the pipe
                    // ends the child and the supervisor replaces the encoder.
                    eprintln!(
                        "station-playout: encoder output is not valid FLV (epoch {epoch}): {err}"
                    );
                    break 'read;
                }
            }
        }
    }
    sinks.lock().unwrap().end_epoch();
}

fn read_log(stderr: ChildStderr, epoch: u64, tail: &Mutex<Vec<String>>) {
    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        let line: String = line.chars().take(400).collect();
        eprintln!("station-playout: [ffmpeg e{epoch}] {line}");
        let mut tail = tail.lock().unwrap();
        if tail.len() >= 8 {
            tail.remove(0);
        }
        tail.push(line);
    }
}

/// Starts a fresh FFmpeg for every epoch, all feeding the same sinks.
pub struct FfmpegFactory {
    config: FfmpegConfig,
    sinks: SharedSinks,
}

impl FfmpegFactory {
    pub fn new(config: FfmpegConfig, sinks: SharedSinks) -> Self {
        Self { config, sinks }
    }
}

impl EncoderFactory for FfmpegFactory {
    fn start(&mut self, epoch: u64) -> io::Result<Box<dyn Encoder>> {
        eprintln!(
            "station-playout: starting {} encoder, media epoch {epoch}",
            self.config.encoder.name()
        );
        Ok(Box::new(FfmpegEncoder::start(
            &self.config,
            epoch,
            Arc::clone(&self.sinks),
        )?))
    }
}

/// Counts what a probe encode produced.
#[derive(Default)]
struct ProbeSink {
    result: Arc<Mutex<(u64, u64, bool)>>,
}

impl FlvSink for ProbeSink {
    fn begin_epoch(&mut self, _epoch: u64) {}
    fn header(&mut self, _header: station_flv::Header) {}
    fn tag(&mut self, tag: &station_flv::Tag) {
        let mut result = self.result.lock().unwrap();
        if tag.is_video_frame() {
            result.0 += 1;
        }
        if tag.is_video_keyframe() {
            result.1 += 1;
        }
        if tag.is_avc_sequence_header() {
            result.2 = true;
        }
    }
    fn end_epoch(&mut self) {}
}

/// Encode one second of a flat picture and silence with `config` and check
/// that FFmpeg accepted every option and produced a plausible stream. This is
/// how `--encoder auto` decides whether VA-API is usable on this machine.
pub fn probe(config: &FfmpegConfig) -> Result<(), String> {
    let result = Arc::new(Mutex::new((0u64, 0u64, false)));
    let sink = ProbeSink {
        result: Arc::clone(&result),
    };
    let sinks = SinkSet::new(
        vec![Box::new(sink)],
        Arc::new(Counters::default()),
        u64::from(config.gop_frames),
    )
    .shared();
    let mut encoder = FfmpegEncoder::start(config, 0, sinks).map_err(|err| err.to_string())?;
    let picture = vec![0x40u8; config.frame_bytes()];
    let silence = vec![0.0f32; (config.sample_rate / config.fps) as usize * 2];
    for tick in 0..u64::from(config.fps) {
        encoder
            .write(tick, &picture, &silence)
            .map_err(|err| err.to_string())?;
    }
    Box::new(encoder).finish().map_err(|err| err.to_string())?;
    let (frames, keyframes, has_config) = *result.lock().unwrap();
    if frames != u64::from(config.fps) || keyframes == 0 || !has_config {
        return Err(format!(
            "probe encode produced {frames} frames, {keyframes} keyframes, codec configuration: {has_config}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
