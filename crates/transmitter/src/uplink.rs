//! Keeping a publish session alive.
//!
//! The uplink is fed every tag of the incoming stream. It remembers the codec
//! configuration, and whenever it has a session it starts that session at a
//! video keyframe: configuration first, timestamps rebased to zero. When the
//! session drops it reconnects in the background with capped, jittered
//! exponential backoff; media that arrives meanwhile is discarded, never
//! queued, so nothing stale is ever replayed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use station_flv::{Metadata, Tag, parse_metadata};

use crate::health::{HealthHandle, unix_now};
use crate::rtmp::UplinkError;

/// An established publish session.
pub trait Link: Send {
    fn send_metadata(&mut self, meta: &Metadata) -> Result<usize, UplinkError>;
    /// Send one audio or video tag with the given session timestamp.
    fn send_tag(&mut self, tag: &Tag, timestamp_ms: u32) -> Result<usize, UplinkError>;
    /// Service the connection: read acknowledgements, notice a close.
    fn poll(&mut self) -> Result<(), UplinkError>;
    fn close(&mut self);
}

/// Establishes sessions. Called from a background thread; may block.
pub trait Dialer: Send + Sync + 'static {
    fn dial(&self) -> Result<Box<dyn Link>, UplinkError>;
    /// Remove secrets from text about to be logged.
    fn redact(&self, text: &str) -> String {
        text.to_string()
    }
}

#[derive(Debug, Clone)]
pub struct UplinkConfig {
    pub backoff_base: Duration,
    pub backoff_cap: Duration,
    /// A session that lasted this long resets the backoff.
    pub healthy_after: Duration,
    /// Replace the session at the next keyframe once it is this old (the
    /// platform's session limit, with margin). Playout normally rotates first.
    pub max_session: Option<Duration>,
    pub poll_interval: Duration,
}

impl Default for UplinkConfig {
    fn default() -> Self {
        Self {
            backoff_base: Duration::from_secs(1),
            backoff_cap: Duration::from_secs(60),
            healthy_after: Duration::from_secs(60),
            max_session: None,
            poll_interval: Duration::from_millis(200),
        }
    }
}

/// Delay before retry number `attempt` (0-based): exponential, capped, with
/// "equal jitter" (half fixed, half random) so a fleet does not reconnect in
/// step. `random` is uniform in 0..1.
#[must_use]
pub fn backoff_delay(config: &UplinkConfig, attempt: u32, random: f64) -> Duration {
    let ceiling = config
        .backoff_base
        .saturating_mul(1u32 << attempt.min(20))
        .min(config.backoff_cap);
    let half = ceiling / 2;
    half + half.mul_f64(random.clamp(0.0, 1.0))
}

/// Small non-cryptographic generator for jitter.
struct Jitter(u64);

impl Jitter {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| {
                u64::try_from(d.as_nanos() % (u128::from(u64::MAX) + 1))
                    .expect("reduced to a 64-bit jitter seed")
            })
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self((nanos ^ (u64::from(std::process::id()) << 32)) | 1)
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "The random word is shifted to 53 bits before conversion to an f64 unit interval"
    )]
    fn next(&mut self) -> f64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct DialJob {
    result: Receiver<Box<dyn Link>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for DialJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum State {
    Dialing(DialJob),
    /// Session established; waiting for a keyframe to start it on.
    Ready(Box<dyn Link>),
    Live {
        link: Box<dyn Link>,
        base_ms: u32,
        since: Instant,
    },
    Closed,
}

pub struct Uplink {
    dialer: Arc<dyn Dialer>,
    config: UplinkConfig,
    health: HealthHandle,
    state: State,
    metadata: Option<Metadata>,
    avc_config: Option<Tag>,
    aac_config: Option<Tag>,
    /// Consecutive short-lived attempts, for the backoff exponent.
    attempt: u32,
    last_poll: Instant,
}

impl Uplink {
    /// Start connecting immediately.
    pub fn start(dialer: Arc<dyn Dialer>, config: UplinkConfig, health: HealthHandle) -> Self {
        let mut uplink = Self {
            dialer,
            config,
            health,
            state: State::Closed,
            metadata: None,
            avc_config: None,
            aac_config: None,
            attempt: 0,
            last_poll: Instant::now(),
        };
        uplink.dial(false);
        uplink
    }

    #[must_use]
    pub fn state_name(&self) -> &'static str {
        match self.state {
            State::Dialing(_) => "connecting",
            State::Ready(_) => "waiting_keyframe",
            State::Live { .. } => "live",
            State::Closed => "idle",
        }
    }

    fn publish_state(&self) {
        let name = self.state_name();
        let connected = matches!(self.state, State::Ready(_) | State::Live { .. });
        self.health.update(|h| {
            h.state = name;
            h.connected = connected;
        });
    }

    fn dial(&mut self, delay_first: bool) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&cancel);
        let dialer = Arc::clone(&self.dialer);
        let config = self.config.clone();
        let health = self.health.clone();
        let mut attempt = self.attempt;
        thread::Builder::new()
            .name("ingest-dial".into())
            .spawn(move || {
                let mut jitter = Jitter::new();
                let pause = |delay: Duration| {
                    let until = Instant::now() + delay;
                    while Instant::now() < until && !cancelled.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(20).min(until.saturating_duration_since(Instant::now())));
                    }
                };
                if delay_first {
                    let delay = backoff_delay(&config, attempt, jitter.next());
                    eprintln!("station-transmitter: reconnecting to ingest in {} ms", delay.as_millis());
                    pause(delay);
                }
                loop {
                    if cancelled.load(Ordering::Relaxed) {
                        return;
                    }
                    health.update(|h| h.connect_attempts += 1);
                    match dialer.dial() {
                        Ok(link) => {
                            // If nobody is waiting any more the link is
                            // dropped here, which closes it.
                            let _ = tx.send(link);
                            return;
                        }
                        Err(err) => {
                            health.error(err.class());
                            attempt = attempt.saturating_add(1);
                            let delay = if err.is_rejection() {
                                backoff_delay(&config, u32::MAX, jitter.next())
                            } else {
                                backoff_delay(&config, attempt, jitter.next())
                            };
                            eprintln!(
                                "station-transmitter: ingest connection failed [{}]: {}; retrying in {} ms",
                                err.class(),
                                dialer.redact(&err.to_string()),
                                delay.as_millis()
                            );
                            pause(delay);
                        }
                    }
                }
            })
            .expect("spawn dial thread");
        self.state = State::Dialing(DialJob { result: rx, cancel });
        self.publish_state();
    }

    /// The session is gone. Record why and start over.
    fn lost(&mut self, err: &UplinkError) {
        let lived = match &self.state {
            State::Live { since, .. } => since.elapsed(),
            _ => Duration::ZERO,
        };
        if let State::Live { link, .. } | State::Ready(link) = &mut self.state {
            link.close();
        }
        self.attempt = if lived >= self.config.healthy_after {
            0
        } else {
            self.attempt.saturating_add(1)
        };
        self.health.error(err.class());
        self.health.update(|h| {
            h.reconnect_count += 1;
            h.session_started_unix = None;
        });
        eprintln!(
            "station-transmitter: ingest session lost after {} s [{}]: {}",
            lived.as_secs(),
            err.class(),
            self.dialer.redact(&err.to_string())
        );
        self.dial(true);
    }

    fn check_dial(&mut self) {
        if let State::Dialing(job) = &self.state {
            match job.result.try_recv() {
                Ok(link) => {
                    self.state = State::Ready(link);
                    self.health.update(|h| h.sessions += 1);
                    self.publish_state();
                    eprintln!(
                        "station-transmitter: ingest accepted the publish request; waiting for a keyframe"
                    );
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    // The dial thread died without a result; start another.
                    self.dial(true);
                }
            }
        }
    }

    /// Call regularly, also when no media is arriving.
    pub fn tick(&mut self) {
        self.check_dial();
        if self.last_poll.elapsed() < self.config.poll_interval {
            return;
        }
        self.last_poll = Instant::now();
        let result = match &mut self.state {
            State::Ready(link) | State::Live { link, .. } => link.poll(),
            _ => Ok(()),
        };
        if let Err(err) = result {
            self.lost(&err);
        }
    }

    /// Offer the next tag of the incoming stream.
    pub fn on_tag(&mut self, tag: &Tag) {
        // Remember configuration whatever the session state.
        let is_config = if tag.is_metadata() {
            if let Some(meta) = parse_metadata(&tag.data) {
                self.metadata = Some(meta);
            }
            true
        } else if tag.is_avc_sequence_header() {
            self.avc_config = Some(tag.clone());
            true
        } else if tag.is_aac_sequence_header() {
            self.aac_config = Some(tag.clone());
            true
        } else {
            false
        };

        self.tick();

        // Session age limit: swap sessions on a keyframe.
        if let State::Live { since, .. } = &self.state
            && tag.is_video_keyframe()
            && self
                .config
                .max_session
                .is_some_and(|limit| since.elapsed() >= limit)
        {
            eprintln!(
                "station-transmitter: session age limit reached; starting a new ingest session"
            );
            if let State::Live { link, .. } = &mut self.state {
                link.close();
            }
            self.attempt = 0;
            self.health.update(|h| {
                h.planned_rotations += 1;
                h.session_started_unix = None;
            });
            self.dial(false);
        }

        let outcome = match &mut self.state {
            State::Live { link, base_ms, .. } => {
                let timestamp = tag.timestamp_ms.saturating_sub(*base_ms);
                if tag.is_metadata() {
                    match &self.metadata {
                        Some(meta) => link.send_metadata(meta).map(Some),
                        None => Ok(None),
                    }
                } else {
                    link.send_tag(tag, timestamp).map(Some)
                }
            }
            State::Ready(link) => {
                if !is_config && tag.is_video_keyframe() && self.avc_config.is_some() {
                    // Fresh session: configuration, then this keyframe at t=0.
                    let mut sent = 0usize;
                    let mut preamble = || -> Result<(), UplinkError> {
                        if let Some(meta) = &self.metadata {
                            sent += link.send_metadata(meta)?;
                        }
                        if let Some(config) = &self.avc_config {
                            sent += link.send_tag(config, 0)?;
                        }
                        if let Some(config) = &self.aac_config {
                            sent += link.send_tag(config, 0)?;
                        }
                        sent += link.send_tag(tag, 0)?;
                        Ok(())
                    };
                    match preamble() {
                        Ok(()) => {
                            let base_ms = tag.timestamp_ms;
                            let State::Ready(link) =
                                std::mem::replace(&mut self.state, State::Closed)
                            else {
                                unreachable!("state was Ready")
                            };
                            self.state = State::Live {
                                link,
                                base_ms,
                                since: Instant::now(),
                            };
                            self.health
                                .update(|h| h.session_started_unix = Some(unix_now()));
                            self.publish_state();
                            eprintln!(
                                "station-transmitter: live: session starts at a keyframe (stream time {base_ms} ms)"
                            );
                            Ok(Some(sent))
                        }
                        Err(err) => Err(err),
                    }
                } else {
                    Ok(None)
                }
            }
            State::Dialing(_) | State::Closed => Ok(None),
        };

        match outcome {
            Ok(Some(bytes)) => self.health.update(|h| {
                h.bytes_sent += bytes as u64;
                h.tags_sent += 1;
            }),
            Ok(None) => {
                if !is_config {
                    self.health.update(|h| h.tags_discarded += 1);
                }
            }
            Err(err) => self.lost(&err),
        }
    }

    /// End the session cleanly and stop reconnecting.
    pub fn close(&mut self) {
        if let State::Live { link, .. } | State::Ready(link) = &mut self.state {
            link.close();
        }
        self.state = State::Closed;
        self.health.update(|h| {
            h.connected = false;
            h.session_started_unix = None;
        });
    }
}

impl Drop for Uplink {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_flv::TagKind;
    use std::sync::Mutex;

    #[derive(Debug, Clone, PartialEq)]
    enum Sent {
        Meta { session: u32, width: Option<f64> },
        Tag { session: u32, ts: u32, tag: Tag },
        Closed { session: u32 },
    }

    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<Sent>>,
        sessions: Mutex<u32>,
        /// Dial attempts fail while positive (decremented per attempt).
        dial_failures: Mutex<u32>,
        /// The live link starts failing sends.
        break_link: AtomicBool,
        /// The live link reports a close on poll.
        peer_closed: AtomicBool,
    }

    struct FakeLink {
        session: u32,
        fake: Arc<Fake>,
    }

    impl Link for FakeLink {
        fn send_metadata(&mut self, meta: &Metadata) -> Result<usize, UplinkError> {
            self.fake.log.lock().unwrap().push(Sent::Meta {
                session: self.session,
                width: meta.width,
            });
            Ok(10)
        }

        fn send_tag(&mut self, tag: &Tag, ts: u32) -> Result<usize, UplinkError> {
            if self.fake.break_link.swap(false, Ordering::Relaxed) {
                return Err(UplinkError::PeerClosed);
            }
            self.fake.log.lock().unwrap().push(Sent::Tag {
                session: self.session,
                ts,
                tag: tag.clone(),
            });
            Ok(tag.data.len())
        }

        fn poll(&mut self) -> Result<(), UplinkError> {
            if self.fake.peer_closed.swap(false, Ordering::Relaxed) {
                return Err(UplinkError::PeerClosed);
            }
            Ok(())
        }

        fn close(&mut self) {
            self.fake.log.lock().unwrap().push(Sent::Closed {
                session: self.session,
            });
        }
    }

    struct FakeDialer(Arc<Fake>);

    impl Dialer for FakeDialer {
        fn dial(&self) -> Result<Box<dyn Link>, UplinkError> {
            let mut failures = self.0.dial_failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(UplinkError::Connect("refused".into()));
            }
            let mut sessions = self.0.sessions.lock().unwrap();
            *sessions += 1;
            Ok(Box::new(FakeLink {
                session: *sessions,
                fake: Arc::clone(&self.0),
            }))
        }
    }

    fn quick() -> UplinkConfig {
        UplinkConfig {
            backoff_base: Duration::from_millis(2),
            backoff_cap: Duration::from_millis(10),
            healthy_after: Duration::from_secs(60),
            max_session: None,
            poll_interval: Duration::ZERO,
        }
    }

    fn video(ts: u32, key: bool) -> Tag {
        Tag {
            kind: TagKind::Video,
            timestamp_ms: ts,
            data: vec![if key { 0x17 } else { 0x27 }, 1, 0, 0, 0, 7],
        }
    }

    fn audio(ts: u32) -> Tag {
        Tag {
            kind: TagKind::Audio,
            timestamp_ms: ts,
            data: vec![0xAF, 1, 5],
        }
    }

    fn avc() -> Tag {
        Tag {
            kind: TagKind::Video,
            timestamp_ms: 0,
            data: vec![0x17, 0, 0, 0, 0, 1, 100],
        }
    }

    fn aac() -> Tag {
        Tag {
            kind: TagKind::Audio,
            timestamp_ms: 0,
            data: vec![0xAF, 0, 0x11, 0x90],
        }
    }

    fn metadata() -> Tag {
        let mut data = vec![0x02, 0, 10];
        data.extend_from_slice(b"onMetaData");
        data.extend_from_slice(&[0x08, 0, 0, 0, 1, 0, 5]);
        data.extend_from_slice(b"width");
        data.push(0);
        data.extend_from_slice(&1920f64.to_be_bytes());
        data.extend_from_slice(&[0, 0, 9]);
        Tag {
            kind: TagKind::Script,
            timestamp_ms: 0,
            data,
        }
    }

    fn wait_state(uplink: &mut Uplink, wanted: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while uplink.state_name() != wanted {
            assert!(
                Instant::now() < deadline,
                "never reached {wanted}; state is {}",
                uplink.state_name()
            );
            thread::sleep(Duration::from_millis(1));
            uplink.tick();
        }
    }

    fn setup() -> (Arc<Fake>, Uplink, HealthHandle) {
        let fake = Arc::new(Fake::default());
        let health = HealthHandle::new("live");
        let uplink = Uplink::start(
            Arc::new(FakeDialer(Arc::clone(&fake))),
            quick(),
            health.clone(),
        );
        (fake, uplink, health)
    }

    #[test]
    fn session_starts_on_a_keyframe_with_configuration_and_rebased_time() {
        let (fake, mut uplink, health) = setup();
        // Configuration arrives before the session exists; it is cached.
        uplink.on_tag(&metadata());
        uplink.on_tag(&avc());
        uplink.on_tag(&aac());
        wait_state(&mut uplink, "waiting_keyframe");

        // Mid-GOP media is discarded: a decoder could not start on it.
        uplink.on_tag(&video(5_000_033, false));
        uplink.on_tag(&audio(5_000_040));
        assert!(fake.log.lock().unwrap().is_empty());
        assert_eq!(health.snapshot().tags_discarded, 2);

        uplink.on_tag(&video(5_002_000, true));
        uplink.on_tag(&audio(5_002_010));
        uplink.on_tag(&video(5_002_033, false));
        assert_eq!(uplink.state_name(), "live");
        let log = fake.log.lock().unwrap().clone();
        assert_eq!(
            log,
            [
                Sent::Meta {
                    session: 1,
                    width: Some(1920.0)
                },
                Sent::Tag {
                    session: 1,
                    ts: 0,
                    tag: avc()
                },
                Sent::Tag {
                    session: 1,
                    ts: 0,
                    tag: aac()
                },
                Sent::Tag {
                    session: 1,
                    ts: 0,
                    tag: video(5_002_000, true)
                },
                Sent::Tag {
                    session: 1,
                    ts: 10,
                    tag: audio(5_002_010)
                },
                Sent::Tag {
                    session: 1,
                    ts: 33,
                    tag: video(5_002_033, false)
                },
            ]
        );
        let health = health.snapshot();
        assert!(health.connected && health.state == "live");
        assert_eq!(
            (health.sessions, health.reconnect_count, health.tags_sent),
            (1, 0, 3)
        );
        assert!(health.session_started_unix.is_some());
    }

    #[test]
    fn a_dropped_session_resumes_on_the_next_keyframe_without_replay() {
        let (fake, mut uplink, health) = setup();
        for tag in [metadata(), avc(), aac()] {
            uplink.on_tag(&tag);
        }
        wait_state(&mut uplink, "waiting_keyframe");
        uplink.on_tag(&video(0, true));
        uplink.on_tag(&video(33, false));

        // The ingest drops: the next send fails.
        fake.break_link.store(true, Ordering::Relaxed);
        uplink.on_tag(&video(67, false));
        assert_eq!(uplink.state_name(), "connecting");
        assert_eq!(
            health.snapshot().last_error_class.as_deref(),
            Some("peer_closed")
        );
        assert!(!health.snapshot().connected);

        // Media keeps arriving during the outage and is thrown away.
        for i in 3..60 {
            uplink.on_tag(&video(i * 33, false));
            uplink.on_tag(&audio(i * 33));
        }
        uplink.on_tag(&video(2000, true)); // a keyframe, but no session yet
        wait_state(&mut uplink, "waiting_keyframe");
        uplink.on_tag(&video(2033, false));
        uplink.on_tag(&audio(2040));
        // Next keyframe: session 2 starts there.
        uplink.on_tag(&video(4000, true));
        uplink.on_tag(&audio(4010));

        let log = fake.log.lock().unwrap().clone();
        let second: Vec<&Sent> = log
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    Sent::Meta { session: 2, .. } | Sent::Tag { session: 2, .. }
                )
            })
            .collect();
        assert_eq!(
            second,
            [
                &Sent::Meta {
                    session: 2,
                    width: Some(1920.0)
                },
                &Sent::Tag {
                    session: 2,
                    ts: 0,
                    tag: avc()
                },
                &Sent::Tag {
                    session: 2,
                    ts: 0,
                    tag: aac()
                },
                &Sent::Tag {
                    session: 2,
                    ts: 0,
                    tag: video(4000, true)
                },
                &Sent::Tag {
                    session: 2,
                    ts: 10,
                    tag: audio(4010)
                },
            ],
            "session 2 carries configuration, then only media from its keyframe on"
        );
        // Nothing from the outage reached either session.
        assert!(
            !log.iter().any(
                |s| matches!(s, Sent::Tag { tag, .. } if (67..4000).contains(&tag.timestamp_ms))
            )
        );
        assert!(log.contains(&Sent::Closed { session: 1 }));
        let health = health.snapshot();
        assert_eq!((health.sessions, health.reconnect_count), (2, 1));
        assert!(health.tags_discarded >= 100);
    }

    #[test]
    fn a_close_noticed_while_idle_also_reconnects_and_failed_dials_are_retried() {
        let (fake, mut uplink, health) = setup();
        for tag in [avc(), aac()] {
            uplink.on_tag(&tag);
        }
        wait_state(&mut uplink, "waiting_keyframe");
        uplink.on_tag(&video(0, true));
        *fake.dial_failures.lock().unwrap() = 3;
        fake.peer_closed.store(true, Ordering::Relaxed);
        uplink.tick();
        assert_eq!(uplink.state_name(), "connecting");
        wait_state(&mut uplink, "waiting_keyframe");
        let health = health.snapshot();
        // One initial attempt, three failures, one success.
        assert_eq!(health.connect_attempts, 5);
        assert_eq!(health.sessions, 2);
        assert_eq!(health.last_error_class.as_deref(), Some("tcp_connect"));
        drop(uplink);
        assert!(
            fake.log
                .lock()
                .unwrap()
                .contains(&Sent::Closed { session: 2 })
        );
    }

    #[test]
    fn session_age_limit_swaps_sessions_at_a_keyframe() {
        let fake = Arc::new(Fake::default());
        let health = HealthHandle::new("live");
        let config = UplinkConfig {
            max_session: Some(Duration::from_millis(30)),
            ..quick()
        };
        let mut uplink = Uplink::start(
            Arc::new(FakeDialer(Arc::clone(&fake))),
            config,
            health.clone(),
        );
        for tag in [avc(), aac()] {
            uplink.on_tag(&tag);
        }
        wait_state(&mut uplink, "waiting_keyframe");
        uplink.on_tag(&video(0, true));
        thread::sleep(Duration::from_millis(40));
        // Past the limit, but not a keyframe: the session continues.
        uplink.on_tag(&video(33, false));
        assert_eq!(uplink.state_name(), "live");
        uplink.on_tag(&video(2000, true));
        assert_ne!(uplink.state_name(), "live");
        wait_state(&mut uplink, "waiting_keyframe");
        uplink.on_tag(&video(4000, true));
        let health = health.snapshot();
        assert_eq!(
            (
                health.planned_rotations,
                health.reconnect_count,
                health.sessions
            ),
            (1, 0, 2)
        );
        let log = fake.log.lock().unwrap();
        assert!(log.contains(&Sent::Tag {
            session: 2,
            ts: 0,
            tag: video(4000, true)
        }));
    }

    #[test]
    fn backoff_is_exponential_capped_and_jittered() {
        let config = UplinkConfig::default();
        let ms = |attempt, random| backoff_delay(&config, attempt, random).as_millis();
        // Full jitter range at each step is [ceiling/2, ceiling].
        assert_eq!((ms(0, 0.0), ms(0, 1.0)), (500, 1000));
        assert_eq!((ms(1, 0.0), ms(1, 1.0)), (1000, 2000));
        assert_eq!((ms(3, 0.0), ms(3, 1.0)), (4000, 8000));
        assert_eq!((ms(6, 0.0), ms(6, 1.0)), (30_000, 60_000));
        // Capped from then on, however many attempts.
        for attempt in [7, 20, 31, 32, 1000, u32::MAX] {
            assert_eq!(
                (ms(attempt, 0.0), ms(attempt, 1.0)),
                (30_000, 60_000),
                "attempt {attempt}"
            );
        }
        // The generator stays in range and actually varies.
        let mut jitter = Jitter::new();
        let draws: Vec<f64> = (0..1000).map(|_| jitter.next()).collect();
        assert!(draws.iter().all(|d| (0.0..1.0).contains(d)));
        let mean = draws.iter().sum::<f64>() / 1000.0;
        assert!((0.4..0.6).contains(&mean), "{mean}");
    }
}
