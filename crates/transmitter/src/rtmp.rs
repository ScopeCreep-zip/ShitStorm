//! RTMP publishing: handshake, connect, createStream, publish, then audio,
//! video and metadata messages. The protocol state machine and chunking are
//! `rml_rtmp`'s; this module owns the socket, the timeouts and the errors.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use rml_rtmp::handshake::{Handshake, HandshakeProcessResult, PeerType};
use rml_rtmp::sessions::{
    ClientSession, ClientSessionConfig, ClientSessionEvent, ClientSessionResult,
    PublishRequestType, StreamMetadata,
};
use rml_rtmp::time::RtmpTimestamp;
use rustls::ClientConfig;
use station_flv::{Metadata, Tag, TagKind};
use zeroize::Zeroizing;

use crate::config::Endpoint;
use crate::key::StreamKey;
use crate::tls::{self, TlsError, TlsStream};
use crate::uplink::{Dialer, Link};

#[derive(Debug)]
pub enum UplinkError {
    Resolve(String),
    Connect(String),
    Tls(TlsError),
    Timeout(&'static str),
    PeerClosed,
    Io(String),
    Handshake(String),
    ConnectRejected(String),
    PublishRejected(String),
    Protocol(String),
}

impl UplinkError {
    /// Short stable identifier for the health file.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            UplinkError::Resolve(_) => "dns",
            UplinkError::Connect(_) => "tcp_connect",
            UplinkError::Tls(TlsError::Certificate(_) | TlsError::BadServerName(_)) => {
                "tls_certificate"
            }
            UplinkError::Tls(_) => "tls_handshake",
            UplinkError::Timeout(_) => "timeout",
            UplinkError::PeerClosed => "peer_closed",
            UplinkError::Io(_) => "io",
            UplinkError::Handshake(_) => "rtmp_handshake",
            UplinkError::ConnectRejected(_) => "rtmp_connect_rejected",
            UplinkError::PublishRejected(_) => "rtmp_publish_rejected",
            UplinkError::Protocol(_) => "rtmp_protocol",
        }
    }

    /// The ingest understood us and said no. Retrying quickly cannot help and
    /// looks like abuse, so these go straight to the longest backoff.
    #[must_use]
    pub fn is_rejection(&self) -> bool {
        matches!(
            self,
            UplinkError::ConnectRejected(_)
                | UplinkError::PublishRejected(_)
                | UplinkError::Tls(TlsError::Certificate(_) | TlsError::BadServerName(_))
        )
    }
}

/// Text from the peer is reduced to short printable ASCII before it can reach
/// a log line.
fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(120)
        .collect()
}

impl std::fmt::Display for UplinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UplinkError::Resolve(e) => write!(f, "cannot resolve ingest host: {e}"),
            UplinkError::Connect(e) => write!(f, "cannot connect to ingest: {e}"),
            UplinkError::Tls(e) => write!(f, "{e}"),
            UplinkError::Timeout(what) => write!(f, "timed out during {what}"),
            UplinkError::PeerClosed => write!(f, "ingest closed the connection"),
            UplinkError::Io(e) => write!(f, "ingest connection I/O error: {e}"),
            UplinkError::Handshake(e) => write!(f, "RTMP handshake failed: {e}"),
            UplinkError::ConnectRejected(e) => {
                write!(f, "ingest rejected the RTMP connect: {}", sanitize(e))
            }
            UplinkError::PublishRejected(e) => {
                write!(f, "ingest rejected the publish request: {}", sanitize(e))
            }
            UplinkError::Protocol(e) => write!(f, "RTMP protocol error: {}", sanitize(e)),
        }
    }
}

impl std::error::Error for UplinkError {}

fn io_error(err: &io::Error, during: &'static str) -> UplinkError {
    match err.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => UplinkError::Timeout(during),
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted => UplinkError::PeerClosed,
        _ => UplinkError::Io(err.to_string()),
    }
}

/// A byte stream to the ingest: TCP for loopback tests, TLS otherwise.
pub trait Transport: Read + Write + Send {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()>;
    fn shutdown(&mut self);
}

/// How long a closing connection waits for the peer to finish reading. The
/// send buffer holds up to about a second of stream at the station bitrate.
const CLOSE_LINGER: Duration = Duration::from_secs(2);

/// Half-close and then read until the peer closes too (or a short deadline).
/// Closing a socket that still has unread input makes the kernel send a reset,
/// and a reset lets the peer discard data it has not processed yet: the tail
/// of the stream would be lost.
fn linger(sock: &TcpStream, mut read: impl FnMut(&mut [u8]) -> io::Result<usize>) {
    let _ = sock.shutdown(std::net::Shutdown::Write);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(50)));
    let deadline = Instant::now() + CLOSE_LINGER;
    let mut sink = [0u8; 4096];
    while Instant::now() < deadline {
        match read(&mut sink) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
    let _ = sock.shutdown(std::net::Shutdown::Both);
}

impl Transport for TcpStream {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        TcpStream::set_read_timeout(self, timeout)
    }

    fn shutdown(&mut self) {
        let _ = self.flush();
        let mut reader = &*self;
        linger(self, |buf| reader.read(buf));
    }
}

impl Transport for TlsStream {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.sock.set_read_timeout(timeout)
    }

    fn shutdown(&mut self) {
        self.conn.send_close_notify();
        let _ = self.flush();
        // Read at the TCP level: all that matters now is emptying the buffer.
        let mut reader = &self.sock;
        linger(&self.sock, |buf| reader.read(buf));
    }
}

/// An established RTMP publish session.
pub struct Publisher {
    stream: Box<dyn Transport>,
    session: ClientSession,
    read_buf: Vec<u8>,
    closed: bool,
}

impl Publisher {
    /// Perform the RTMP handshake and the connect / createStream / publish
    /// exchange on an already connected (and, for TLS, already verified)
    /// stream. `publish_name` is the stream key; it is sent once, in the
    /// publish command, and appears nowhere else.
    pub fn establish(
        mut stream: Box<dyn Transport>,
        tc_url: &str,
        app: &str,
        publish_name: &str,
        deadline: Instant,
    ) -> Result<Self, UplinkError> {
        let mut handshake = Handshake::new(PeerType::Client);
        let hello = handshake
            .generate_outbound_p0_and_p1()
            .map_err(|e| UplinkError::Handshake(e.to_string()))?;
        stream
            .write_all(&hello)
            .map_err(|e| io_error(&e, "RTMP handshake"))?;
        stream.flush().map_err(|e| io_error(&e, "RTMP handshake"))?;

        let mut read_buf = vec![0u8; 16 * 1024];
        let leftover = loop {
            let n = read_until(&mut *stream, &mut read_buf, deadline, "RTMP handshake")?;
            match handshake
                .process_bytes(&read_buf[..n])
                .map_err(|e| UplinkError::Handshake(e.to_string()))?
            {
                HandshakeProcessResult::InProgress { response_bytes } => {
                    stream
                        .write_all(&response_bytes)
                        .map_err(|e| io_error(&e, "RTMP handshake"))?;
                }
                HandshakeProcessResult::Completed {
                    response_bytes,
                    remaining_bytes,
                } => {
                    stream
                        .write_all(&response_bytes)
                        .map_err(|e| io_error(&e, "RTMP handshake"))?;
                    break remaining_bytes;
                }
            }
        };
        stream.flush().map_err(|e| io_error(&e, "RTMP handshake"))?;

        let mut config = ClientSessionConfig::new();
        config.tc_url = Some(tc_url.to_string());
        config.flash_version = "FMLE/3.0 (compatible; FMSc/1.0)".to_string();
        let (session, initial) =
            ClientSession::new(config).map_err(|e| UplinkError::Protocol(e.to_string()))?;
        let mut publisher = Self {
            stream,
            session,
            read_buf,
            closed: false,
        };
        let mut events = publisher.dispatch(initial)?;
        events.extend(publisher.feed(&leftover)?);

        let request = publisher
            .session
            .request_connection(app.to_string())
            .map_err(|error| protocol(&error))?;
        events.extend(publisher.dispatch(vec![request])?);
        publisher.wait_for(events, deadline, "RTMP connect", |event| match event {
            ClientSessionEvent::ConnectionRequestAccepted => Some(Ok(())),
            ClientSessionEvent::ConnectionRequestRejected { description } => {
                Some(Err(UplinkError::ConnectRejected(description.clone())))
            }
            _ => None,
        })?;

        let request = publisher
            .session
            .request_publishing(publish_name.to_string(), PublishRequestType::Live)
            .map_err(|error| protocol(&error))?;
        let events = publisher.dispatch(vec![request])?;
        publisher.wait_for(events, deadline, "RTMP publish", |event| match event {
            ClientSessionEvent::PublishRequestAccepted => Some(Ok(())),
            ClientSessionEvent::UnhandleableOnStatusCode { code } => {
                Some(Err(UplinkError::PublishRejected(code.clone())))
            }
            _ => None,
        })?;

        // From here on reads are opportunistic polls between writes.
        publisher
            .stream
            .set_read_timeout(Some(Duration::from_millis(1)))
            .map_err(|e| io_error(&e, "socket setup"))?;
        Ok(publisher)
    }

    /// Write outbound packets and collect raised events.
    fn dispatch(
        &mut self,
        results: Vec<ClientSessionResult>,
    ) -> Result<Vec<ClientSessionEvent>, UplinkError> {
        let mut events = Vec::new();
        for result in results {
            match result {
                ClientSessionResult::OutboundResponse(packet) => {
                    self.stream
                        .write_all(&packet.bytes)
                        .map_err(|e| io_error(&e, "RTMP write"))?;
                }
                ClientSessionResult::RaisedEvent(event) => events.push(event),
                ClientSessionResult::UnhandleableMessageReceived(_) => {}
            }
        }
        self.stream
            .flush()
            .map_err(|e| io_error(&e, "RTMP write"))?;
        Ok(events)
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<Vec<ClientSessionEvent>, UplinkError> {
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        let results = self
            .session
            .handle_input(bytes)
            .map_err(|error| protocol(&error))?;
        self.dispatch(results)
    }

    fn wait_for(
        &mut self,
        mut events: Vec<ClientSessionEvent>,
        deadline: Instant,
        during: &'static str,
        decide: impl Fn(&ClientSessionEvent) -> Option<Result<(), UplinkError>>,
    ) -> Result<(), UplinkError> {
        loop {
            for event in &events {
                if let Some(outcome) = decide(event) {
                    return outcome;
                }
            }
            let mut buf = std::mem::take(&mut self.read_buf);
            let read = read_until(&mut *self.stream, &mut buf, deadline, during);
            let fed = read.and_then(|n| self.feed(&buf[..n]));
            self.read_buf = buf;
            events = fed?;
        }
    }

    /// Read whatever the ingest has sent (acknowledgements, pings, status)
    /// without waiting, answer what needs answering, and notice a close.
    pub fn poll(&mut self) -> Result<(), UplinkError> {
        loop {
            let mut buf = std::mem::take(&mut self.read_buf);
            let read = self.stream.read(&mut buf);
            let outcome = match read {
                Ok(0) => Err(UplinkError::PeerClosed),
                Ok(n) => self.feed(&buf[..n]).map(Some),
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    Ok(None)
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => Ok(Some(Vec::new())),
                Err(err) => Err(io_error(&err, "RTMP read")),
            };
            self.read_buf = buf;
            match outcome? {
                None => return Ok(()),
                Some(events) => {
                    for event in events {
                        if let ClientSessionEvent::UnhandleableOnStatusCode { code } = event {
                            // The usual way an ingest ends a session it no
                            // longer wants (e.g. NetStream.Publish.Failed).
                            return Err(UplinkError::Protocol(format!("status {code}")));
                        }
                    }
                }
            }
        }
    }

    fn send(
        &mut self,
        result: Result<ClientSessionResult, rml_rtmp::sessions::ClientSessionError>,
    ) -> Result<usize, UplinkError> {
        match result.map_err(|error| protocol(&error))? {
            ClientSessionResult::OutboundResponse(packet) => {
                self.stream
                    .write_all(&packet.bytes)
                    .map_err(|e| io_error(&e, "RTMP write"))?;
                Ok(packet.bytes.len())
            }
            _ => Ok(0),
        }
    }
}

fn protocol(err: &rml_rtmp::sessions::ClientSessionError) -> UplinkError {
    UplinkError::Protocol(err.to_string())
}

fn read_until(
    stream: &mut dyn Transport,
    buf: &mut [u8],
    deadline: Instant,
    during: &'static str,
) -> Result<usize, UplinkError> {
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(UplinkError::Timeout(during));
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|e| io_error(&e, during))?;
        match stream.read(buf) {
            Ok(0) => return Err(UplinkError::PeerClosed),
            Ok(n) => return Ok(n),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(io_error(&err, during)),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "RTMP metadata uses whole numbers after clamping AMF values to the u32 range and mapping NaN to zero"
)]
fn metadata_integer(value: f64) -> u32 {
    let value = if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, f64::from(u32::MAX))
    };
    value as u32
}

impl Link for Publisher {
    fn send_metadata(&mut self, meta: &Metadata) -> Result<usize, UplinkError> {
        let mut out = StreamMetadata::new();
        out.video_width = meta.width.map(metadata_integer);
        out.video_height = meta.height.map(metadata_integer);
        out.video_codec_id = meta.video_codec_id.map(metadata_integer);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The RTMP stream metadata API stores AMF frame rate at f32 precision"
        )]
        let frame_rate = meta.framerate.map(|v| v as f32);
        out.video_frame_rate = frame_rate;
        out.video_bitrate_kbps = meta
            .video_data_rate_kbps
            .map(|v| metadata_integer(v.round()));
        out.audio_codec_id = meta.audio_codec_id.map(metadata_integer);
        out.audio_bitrate_kbps = meta
            .audio_data_rate_kbps
            .map(|v| metadata_integer(v.round()));
        out.audio_sample_rate = meta.audio_sample_rate.map(metadata_integer);
        out.audio_channels = meta.stereo.map(|stereo| if stereo { 2 } else { 1 });
        out.audio_is_stereo = meta.stereo;
        let result = self.session.publish_metadata(&out);
        self.send(result)
    }

    fn send_tag(&mut self, tag: &Tag, timestamp_ms: u32) -> Result<usize, UplinkError> {
        let data = Bytes::copy_from_slice(&tag.data);
        let timestamp = RtmpTimestamp::new(timestamp_ms);
        let result = match tag.kind {
            TagKind::Video => self.session.publish_video_data(data, timestamp, false),
            TagKind::Audio => self.session.publish_audio_data(data, timestamp, false),
            TagKind::Script => return Ok(0),
        };
        self.send(result)
    }

    fn poll(&mut self) -> Result<(), UplinkError> {
        Publisher::poll(self)
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        // Best effort deleteStream so the ingest ends the session at once.
        if let Ok(results) = self.session.stop_publishing() {
            let _ = self.dispatch(results);
        }
        self.stream.shutdown();
    }
}

impl Drop for Publisher {
    fn drop(&mut self) {
        Link::close(self);
    }
}

/// Kernel send buffer for the ingest socket: under a second of stream at the
/// station bitrate. Left to autotune it can grow to several seconds, which
/// would be a hidden backlog replayed after every network stall.
const SEND_BUFFER_BYTES: libc::c_int = 512 * 1024;

fn bound_send_buffer(tcp: &TcpStream, bytes: libc::c_int) {
    use std::os::fd::AsRawFd;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "A single C integer always fits the socket option length type"
    )]
    let length = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: setsockopt on a socket we own, with a valid pointer and length.
    // Best effort: a refusal leaves the default buffer in place.
    unsafe {
        libc::setsockopt(
            tcp.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_SNDBUF,
            (&raw const bytes).cast(),
            length,
        );
    }
}

/// Dials the configured ingest. Holds the only reference to the key outside
/// `main`.
pub struct RtmpDialer {
    pub endpoint: Endpoint,
    pub key: Arc<StreamKey>,
    pub tls: Arc<ClientConfig>,
    /// Append Twitch's `?bandwidthtest=true` so the session is not shown live.
    pub bandwidth_test: bool,
    pub connect_timeout: Duration,
    pub setup_timeout: Duration,
    pub write_timeout: Duration,
}

impl RtmpDialer {
    #[must_use]
    pub fn new(endpoint: Endpoint, key: Arc<StreamKey>, tls: Arc<ClientConfig>) -> Self {
        Self {
            endpoint,
            key,
            tls,
            bandwidth_test: false,
            connect_timeout: Duration::from_secs(10),
            setup_timeout: Duration::from_secs(15),
            write_timeout: Duration::from_secs(5),
        }
    }

    fn connect_tcp(&self) -> Result<TcpStream, UplinkError> {
        let addrs = (self.endpoint.host.as_str(), self.endpoint.port)
            .to_socket_addrs()
            .map_err(|e| UplinkError::Resolve(e.to_string()))?;
        let mut last = UplinkError::Resolve("no addresses".into());
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, self.connect_timeout) {
                Ok(tcp) => return Ok(tcp),
                Err(err) => last = UplinkError::Connect(err.to_string()),
            }
        }
        Err(last)
    }
}

impl Dialer for RtmpDialer {
    fn dial(&self) -> Result<Box<dyn Link>, UplinkError> {
        let tcp = self.connect_tcp()?;
        let _ = tcp.set_nodelay(true);
        bound_send_buffer(&tcp, SEND_BUFFER_BYTES);
        tcp.set_write_timeout(Some(self.write_timeout))
            .map_err(|e| io_error(&e, "socket setup"))?;
        tcp.set_read_timeout(Some(self.setup_timeout))
            .map_err(|e| io_error(&e, "socket setup"))?;
        let deadline = Instant::now() + self.setup_timeout;
        let stream: Box<dyn Transport> = if self.endpoint.tls {
            // The certificate is verified here, before any RTMP byte (and long
            // before the key) is written.
            Box::new(
                tls::handshake(tcp, &self.endpoint.host, Arc::clone(&self.tls))
                    .map_err(UplinkError::Tls)?,
            )
        } else {
            Box::new(tcp)
        };
        let mut publish_name = Zeroizing::new(String::with_capacity(self.key.expose().len() + 24));
        publish_name.push_str(self.key.expose());
        if self.bandwidth_test {
            publish_name.push_str("?bandwidthtest=true");
        }
        let publisher = Publisher::establish(
            stream,
            &self.endpoint.tc_url(),
            &self.endpoint.app,
            &publish_name,
            deadline,
        )?;
        Ok(Box::new(publisher))
    }

    fn redact(&self, text: &str) -> String {
        self.key.redact(text)
    }
}
