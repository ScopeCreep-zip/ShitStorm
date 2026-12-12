//! The playout-facing side: a Unix socket that accepts one FLV stream at a
//! time and treats every byte of it as untrusted.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use station_flv::{Event, Parser};

use crate::health::HealthHandle;
use crate::uplink::Uplink;
use crate::validate::StreamValidator;

#[derive(Debug)]
pub enum BindError {
    /// Something that is not a socket is in the way; it is left alone.
    NotASocket(PathBuf),
    /// A socket owned by another user.
    NotOurs {
        path: PathBuf,
        uid: u32,
    },
    /// Another transmitter is listening on it.
    InUse(PathBuf),
    Io(PathBuf, io::Error),
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BindError::NotASocket(p) => {
                write!(
                    f,
                    "{} exists and is not a socket; refusing to replace it",
                    p.display()
                )
            }
            BindError::NotOurs { path, uid } => {
                write!(
                    f,
                    "{} is a socket owned by uid {uid}; refusing to replace it",
                    path.display()
                )
            }
            BindError::InUse(p) => write!(
                f,
                "{} is in use: another transmitter is already listening",
                p.display()
            ),
            BindError::Io(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

impl std::error::Error for BindError {}

fn euid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

/// Create the listening socket with the given mode (0600 unless the operator
/// widened it to the group). A stale socket of our own (nobody listening) is
/// replaced; anything else in the way is an error.
///
/// Must be called before other threads exist: it changes the process umask
/// for the duration of the bind so the socket is never more open than `mode`.
pub fn bind_socket(path: &Path, mode: u32) -> Result<UnixListener, BindError> {
    let mode = mode & 0o660;
    let io_err = |err| BindError::Io(path.to_path_buf(), err);
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                return Err(BindError::NotASocket(path.to_path_buf()));
            }
            if meta.uid() != euid() {
                return Err(BindError::NotOurs {
                    path: path.to_path_buf(),
                    uid: meta.uid(),
                });
            }
            match UnixStream::connect(path) {
                Ok(_) => return Err(BindError::InUse(path.to_path_buf())),
                Err(err) if err.kind() == io::ErrorKind::ConnectionRefused => {
                    fs::remove_file(path).map_err(io_err)?;
                }
                Err(err) => return Err(io_err(err)),
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(io_err)?;
            }
        }
        Err(err) => return Err(io_err(err)),
    }
    // SAFETY: umask only swaps the process file-mode mask; no other thread
    // exists yet to observe the temporary value.
    let previous = unsafe { libc::umask((!mode & 0o777) as libc::mode_t) };
    let bound = UnixListener::bind(path);
    // SAFETY: as above; restores the previous mask.
    unsafe { libc::umask(previous) };
    let listener = bound.map_err(io_err)?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(io_err)?;
    Ok(listener)
}

/// The user id of the process at the other end of a connection.
#[cfg(target_os = "linux")]
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = libc::socklen_t::try_from(std::mem::size_of::<libc::ucred>())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    // SAFETY: `cred` and `len` are valid for writes of the sizes passed.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &raw mut len,
        )
    };
    if rc != 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(cred.uid)
    }
}

/// The user id of the process at the other end of a connection.
#[cfg(not(target_os = "linux"))]
pub fn peer_uid(stream: &UnixStream) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
    // SAFETY: both out-pointers are valid for writes.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &raw mut uid, &raw mut gid) };
    if rc != 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(uid)
    }
}

pub struct Server {
    pub health: HealthHandle,
    /// Set by the stop flag or a signal: finish and return.
    pub stop: Arc<AtomicBool>,
    /// Builds the uplink for one incoming stream; `None` is dry-run.
    pub uplink: Option<Box<dyn Fn() -> Uplink + Send>>,
    /// Peers allowed to connect, by user id.
    pub allowed_uids: Vec<u32>,
    pub max_tag_bytes: usize,
    /// At the start of a stream, wait up to this long for the first ingest
    /// session before reading media, so a stream does not lose its opening
    /// seconds to the connect. Shorter than playout's two-second queue, so it
    /// never causes an overflow there; reconnects never wait.
    pub first_session_wait: Duration,
}

/// Why a stream ended.
#[derive(Debug, PartialEq, Eq)]
pub enum StreamEnd {
    /// Playout closed the connection.
    Eof,
    /// The stream broke a rule; the class says which.
    Rejected(String),
    Stopped,
    Io(String),
}

impl Server {
    /// Accept streams until told to stop.
    pub fn serve(&self, listener: &UnixListener) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        while !self.stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((conn, _)) => {
                    conn.set_nonblocking(false)?;
                    match peer_uid(&conn) {
                        Ok(uid) if self.allowed_uids.contains(&uid) => {}
                        Ok(uid) => {
                            eprintln!("station-transmitter: refused a connection from uid {uid}");
                            self.health.error("peer_not_allowed");
                            self.health.update(|h| h.streams_rejected += 1);
                            continue;
                        }
                        Err(err) => {
                            eprintln!(
                                "station-transmitter: cannot identify the connecting peer: {err}"
                            );
                            self.health.error("peer_unknown");
                            continue;
                        }
                    }
                    self.health.update(|h| {
                        h.streams_accepted += 1;
                        h.playout_connected = true;
                    });
                    eprintln!("station-transmitter: playout connected");
                    let end = self.handle_stream(conn);
                    self.health.update(|h| {
                        h.playout_connected = false;
                        h.connected = false;
                        h.state = if self.uplink.is_some() {
                            "idle"
                        } else {
                            "dry-run"
                        };
                    });
                    match &end {
                        StreamEnd::Rejected(class) => {
                            self.health.error(class);
                            self.health.update(|h| h.streams_rejected += 1);
                            eprintln!(
                                "station-transmitter: stream rejected [{class}]; connection dropped"
                            );
                        }
                        other => eprintln!("station-transmitter: stream ended: {other:?}"),
                    }
                    let h = self.health.snapshot();
                    eprintln!(
                        "station-transmitter: totals: {} bytes in, {} video frames ({} keyframes), {} audio frames; \
                         {} bytes sent in {} tags, {} tags discarded",
                        h.bytes_received,
                        h.video_frames,
                        h.keyframes,
                        h.audio_frames,
                        h.bytes_sent,
                        h.tags_sent,
                        h.tags_discarded
                    );
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    /// Read one FLV stream to its end, validating everything, and feed it to
    /// the uplink (or just count it, in dry-run).
    #[must_use]
    pub fn handle_stream(&self, mut conn: UnixStream) -> StreamEnd {
        // The timeout lets the loop service the uplink and see the stop flag
        // while playout is quiet. macOS refuses to set it (EINVAL) on a socket
        // whose peer has already closed; reads cannot block then, so go on.
        let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
        let mut uplink = self.uplink.as_ref().map(|build| build());
        if let Some(uplink) = uplink.as_mut() {
            let give_up = Instant::now() + self.first_session_wait;
            while uplink.state_name() == "connecting"
                && Instant::now() < give_up
                && !self.stop.load(Ordering::Relaxed)
            {
                thread::sleep(Duration::from_millis(5));
                uplink.tick();
            }
        }
        let mut parser = Parser::with_max_tag_data(self.max_tag_bytes);
        let mut validator = StreamValidator::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return StreamEnd::Stopped;
            }
            let n = match conn.read(&mut buf) {
                Ok(0) => {
                    return match parser.finish() {
                        Ok(()) => StreamEnd::Eof,
                        // Cut off mid-tag: playout went away. Nothing partial
                        // was forwarded, so this is just an end.
                        Err(err) => {
                            self.health.error(err.class());
                            StreamEnd::Eof
                        }
                    };
                }
                Ok(n) => n,
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if let Some(uplink) = uplink.as_mut() {
                        uplink.tick();
                    }
                    continue;
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return StreamEnd::Io(err.to_string()),
            };
            self.health.update(|h| h.bytes_received += n as u64);
            parser.push(&buf[..n]);
            loop {
                let tag = match parser.next_event() {
                    Ok(Some(Event::Header(_))) => continue,
                    Ok(Some(Event::Tag(tag))) => tag,
                    Ok(None) => break,
                    Err(err) => return StreamEnd::Rejected(err.class().to_string()),
                };
                if let Err(err) = validator.check(&tag) {
                    return StreamEnd::Rejected(err.class().to_string());
                }
                self.health.update(|h| {
                    h.tags_received += 1;
                    if tag.is_video_frame() {
                        h.video_frames += 1;
                    }
                    if tag.is_video_keyframe() {
                        h.keyframes += 1;
                    }
                    if tag.is_aac_frame() {
                        h.audio_frames += 1;
                    }
                });
                if let Some(uplink) = uplink.as_mut() {
                    uplink.on_tag(&tag);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_flv::{Tag, TagKind, header_bytes};
    use std::io::Write;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("st-srv-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn socket_is_created_owner_only_and_a_stale_one_is_replaced() {
        let dir = dir("bind");
        let path = dir.join("run").join("transmit.sock");
        let listener = bind_socket(&path, 0o600).unwrap();
        let mode = fs::symlink_metadata(&path).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);

        // A live listener is not displaced.
        assert!(matches!(
            bind_socket(&path, 0o600),
            Err(BindError::InUse(_))
        ));

        // A dead one (file left behind, nobody listening) is.
        drop(listener);
        assert!(path.exists());
        let again = bind_socket(&path, 0o600).unwrap();
        assert_eq!(fs::symlink_metadata(&path).unwrap().mode() & 0o777, 0o600);
        drop(again);
        // Group access only when asked for; "other" bits are never set.
        let group = bind_socket(&path, 0o667).unwrap();
        assert_eq!(fs::symlink_metadata(&path).unwrap().mode() & 0o777, 0o660);
        drop(group);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn anything_that_is_not_a_socket_is_left_alone() {
        let dir = dir("notsock");
        let file = dir.join("transmit.sock");
        fs::write(&file, b"precious").unwrap();
        assert!(matches!(
            bind_socket(&file, 0o600),
            Err(BindError::NotASocket(_))
        ));
        assert_eq!(fs::read(&file).unwrap(), b"precious");

        let sub = dir.join("a-directory");
        fs::create_dir(&sub).unwrap();
        assert!(matches!(
            bind_socket(&sub, 0o600),
            Err(BindError::NotASocket(_))
        ));

        // A symlink is not followed, whatever it points at.
        let link = dir.join("link.sock");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(matches!(
            bind_socket(&link, 0o600),
            Err(BindError::NotASocket(_))
        ));
        assert_eq!(fs::read(&file).unwrap(), b"precious");
        fs::remove_dir_all(dir).unwrap();
    }

    fn dry_run_server() -> Server {
        Server {
            health: HealthHandle::new("dry-run"),
            stop: Arc::new(AtomicBool::new(false)),
            uplink: None,
            allowed_uids: vec![euid()],
            max_tag_bytes: 1024,
            first_session_wait: Duration::ZERO,
        }
    }

    fn feed(server: &Server, bytes: &[u8]) -> StreamEnd {
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(bytes).unwrap();
        drop(writer);
        server.handle_stream(reader)
    }

    fn good_stream() -> Vec<u8> {
        let mut bytes = header_bytes(true, true).to_vec();
        let tags = [
            Tag {
                kind: TagKind::Video,
                timestamp_ms: 0,
                data: vec![0x17, 0, 0, 0, 0, 1],
            },
            Tag {
                kind: TagKind::Audio,
                timestamp_ms: 0,
                data: vec![0xAF, 0, 0x11, 0x90],
            },
            Tag {
                kind: TagKind::Video,
                timestamp_ms: 0,
                data: vec![0x17, 1, 0, 0, 0, 9, 9],
            },
            Tag {
                kind: TagKind::Audio,
                timestamp_ms: 5,
                data: vec![0xAF, 1, 3],
            },
            Tag {
                kind: TagKind::Video,
                timestamp_ms: 33,
                data: vec![0x27, 1, 0, 0, 0, 9],
            },
        ];
        for tag in &tags {
            tag.encode_into(&mut bytes);
        }
        bytes
    }

    #[test]
    fn dry_run_counts_a_valid_stream() {
        let server = dry_run_server();
        let bytes = good_stream();
        assert_eq!(feed(&server, &bytes), StreamEnd::Eof);
        let h = server.health.snapshot();
        assert_eq!(
            (h.tags_received, h.video_frames, h.keyframes, h.audio_frames),
            (5, 2, 1, 1)
        );
        assert_eq!(h.bytes_received, bytes.len() as u64);
        assert_eq!((h.bytes_sent, h.tags_sent), (0, 0));
        assert_eq!(h.last_error_class, None);
    }

    #[test]
    fn malformed_streams_are_rejected_with_a_class() {
        let server = dry_run_server();
        assert_eq!(
            feed(&server, b"GET / HTTP/1.1\r\n\r\n"),
            StreamEnd::Rejected("flv_bad_signature".into())
        );

        // A tag larger than the limit, announced by its header alone.
        let mut oversized = header_bytes(true, true).to_vec();
        oversized.extend_from_slice(&[9, 0x00, 0x04, 0x01]);
        assert_eq!(
            feed(&server, &oversized),
            StreamEnd::Rejected("flv_oversized_tag".into())
        );

        // Well-framed, wrong codec.
        let mut wrong = header_bytes(true, true).to_vec();
        Tag {
            kind: TagKind::Video,
            timestamp_ms: 0,
            data: vec![0x12, 1, 0, 0, 0],
        }
        .encode_into(&mut wrong);
        assert_eq!(
            feed(&server, &wrong),
            StreamEnd::Rejected("stream_video_codec".into())
        );

        // Truncated mid-tag: an ordinary end, noted in health.
        let good = good_stream();
        assert_eq!(feed(&server, &good[..good.len() - 3]), StreamEnd::Eof);
        assert_eq!(
            server.health.snapshot().last_error_class.as_deref(),
            Some("flv_truncated")
        );
    }

    #[test]
    fn stop_flag_ends_a_stream_that_is_still_open() {
        let server = dry_run_server();
        let (mut writer, reader) = UnixStream::pair().unwrap();
        writer.write_all(&good_stream()).unwrap();
        let stop = Arc::clone(&server.stop);
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(server.handle_stream(reader), StreamEnd::Stopped);
        stopper.join().unwrap();
        drop(writer);
    }

    #[test]
    fn peer_uid_is_our_own_for_a_local_pair() {
        let (a, _b) = UnixStream::pair().unwrap();
        assert_eq!(peer_uid(&a).unwrap(), euid());
    }
}
