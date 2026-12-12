//! The thread that feeds FFmpeg's sound pipe.
//!
//! FFmpeg stops reading sound while its video encoder holds frames (x264's
//! lookahead, B-frames and frame threads), and resumes only after more
//! pictures arrive. The sound written meanwhile waits here, so this queue
//! must never stop the pictures: a blocking bound deadlocks the moment the
//! encoder's delay is longer than the bound (docs/08 "Media notes").

use std::io::{self, PipeWriter, Write};
use std::sync::mpsc::{self, Sender, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};

/// Audio chunks (one per frame) that may wait for FFmpeg in real time before
/// the encoder is declared stuck. Two seconds at 30 fps.
const BACKLOG_CHUNKS: usize = 60;

pub(super) enum AudioQueue {
    /// Real time: a full queue means FFmpeg has stopped, and the supervisor
    /// replaces it rather than let the clock wait.
    Bounded(SyncSender<Vec<u8>>),
    /// Offline (`--fast`): the blocking video pipe paces the run, and the
    /// sound held here never exceeds what FFmpeg's encoder delay holds back.
    Unbounded(Sender<Vec<u8>>),
}

impl AudioQueue {
    /// Start the writer thread. It closes the pipe after writing everything
    /// still queued once the queue is dropped.
    pub(super) fn spawn(pipe: PipeWriter, offline: bool) -> io::Result<(Self, JoinHandle<()>)> {
        let (queue, chunks): (Self, Box<dyn Iterator<Item = Vec<u8>> + Send>) = if offline {
            let (tx, rx) = mpsc::channel();
            (Self::Unbounded(tx), Box::new(rx.into_iter()))
        } else {
            let (tx, rx) = mpsc::sync_channel(BACKLOG_CHUNKS);
            (Self::Bounded(tx), Box::new(rx.into_iter()))
        };
        let thread = thread::Builder::new()
            .name("ffmpeg-audio-in".into())
            .spawn(move || {
                let mut pipe = pipe;
                for chunk in chunks {
                    if pipe.write_all(&chunk).is_err() {
                        break;
                    }
                }
            })?;
        Ok((queue, thread))
    }

    pub(super) fn push(&self, pcm: Vec<u8>) -> io::Result<()> {
        let closed = || io::Error::new(io::ErrorKind::BrokenPipe, "ffmpeg audio pipe closed");
        match self {
            Self::Bounded(tx) => tx.try_send(pcm).map_err(|err| match err {
                TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::TimedOut, "ffmpeg stopped reading audio")
                }
                TrySendError::Disconnected(_) => closed(),
            }),
            Self::Unbounded(tx) => tx.send(pcm).map_err(|_| closed()),
        }
    }
}
