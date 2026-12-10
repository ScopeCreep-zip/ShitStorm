//! The TLS path, proven locally: a throwaway CA and server certificate are
//! generated in the test, a rustls server listens on 127.0.0.1, and the
//! transmitter's own TLS client code connects to it. No external host is
//! contacted.

pub mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};
use station_flv::{Event, Parser};
use station_transmitter::config::Endpoint;
use station_transmitter::key::StreamKey;
use station_transmitter::rtmp::{RtmpDialer, UplinkError};
use station_transmitter::tls::{self, TlsError};
use station_transmitter::uplink::Dialer;

struct TestPki {
    ca: CertificateDer<'static>,
    server: Arc<ServerConfig>,
}

/// A private CA and one server certificate valid for `names`.
fn pki(names: &[&str]) -> TestPki {
    let ca_key = KeyPair::generate().unwrap();
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "station test CA (not trusted anywhere)");
    ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca_cert = ca_params.self_signed(&ca_key).unwrap();
    let issuer = Issuer::from_params(&ca_params, &ca_key);

    let leaf_key = KeyPair::generate().unwrap();
    let leaf_params = CertificateParams::new(
        names
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let leaf_cert = leaf_params.signed_by(&leaf_key, &issuer).unwrap();

    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let server = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![leaf_cert.der().clone()], key)
        .unwrap();
    TestPki {
        ca: ca_cert.der().clone(),
        server: Arc::new(server),
    }
}

fn roots_with(ca: &CertificateDer<'static>) -> RootCertStore {
    let mut roots = RootCertStore::empty();
    roots.add(ca.clone()).unwrap();
    roots
}

/// What the TLS server saw from one client.
struct ServerSaw {
    handshake_completed: bool,
    /// Application bytes the client sent (decrypted).
    plaintext: Vec<u8>,
}

/// Accept one TLS connection, echo application data back in upper case until
/// the client closes, and report what happened.
fn echo_server(config: Arc<ServerConfig>) -> (u16, mpsc::Receiver<ServerSaw>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut conn = ServerConnection::new(config).unwrap();
        let mut saw = ServerSaw {
            handshake_completed: false,
            plaintext: Vec::new(),
        };
        while conn.is_handshaking() {
            if conn.complete_io(&mut tcp).is_err() {
                let _ = tx.send(saw);
                return;
            }
        }
        saw.handshake_completed = true;
        let mut stream = StreamOwned::new(conn, tcp);
        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    saw.plaintext.extend_from_slice(&buf[..n]);
                    let _ = stream.write_all(&buf[..n].to_ascii_uppercase());
                }
            }
        }
        let _ = tx.send(saw);
    });
    (port, rx)
}

fn connect(port: u16) -> TcpStream {
    let tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    tcp
}

#[test]
fn right_name_and_trusted_issuer_succeeds() {
    let pki = pki(&["ingest.test"]);
    let (port, saw) = echo_server(Arc::clone(&pki.server));
    let config = tls::client_config(roots_with(&pki.ca));
    let mut stream =
        tls::handshake(connect(port), "ingest.test", config).expect("verified handshake");
    stream.write_all(b"hello over tls").unwrap();
    let mut reply = [0u8; 14];
    stream.read_exact(&mut reply).unwrap();
    assert_eq!(&reply, b"HELLO OVER TLS");
    assert!(matches!(
        stream.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3 | rustls::ProtocolVersion::TLSv1_2)
    ));
    stream.conn.send_close_notify();
    let _ = stream.flush();
    drop(stream);
    let saw = saw.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(saw.handshake_completed);
    assert_eq!(saw.plaintext, b"hello over tls");
}

#[test]
fn wrong_host_name_fails_closed() {
    // The certificate is genuine and its issuer is trusted, but it is for a
    // different name than the one being dialled.
    let pki = pki(&["ingest.test"]);
    let (port, saw) = echo_server(Arc::clone(&pki.server));
    let config = tls::client_config(roots_with(&pki.ca));
    let err = tls::handshake(connect(port), "other.test", config).expect_err("must not connect");
    match &err {
        TlsError::Certificate(why) => assert!(why.contains("NotValidForName"), "{why}"),
        other => panic!("expected a certificate error, got {other}"),
    }
    let saw = saw.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        saw.plaintext.is_empty(),
        "no application data may be sent to an unverified peer"
    );
}

#[test]
fn unknown_issuer_fails_closed_with_the_production_roots() {
    // Right name, but signed by a CA that is not in the public root set that
    // the transmitter ships with.
    let pki = pki(&["ingest.test"]);
    let (port, saw) = echo_server(Arc::clone(&pki.server));
    let config = tls::client_config(tls::public_roots());
    let err = tls::handshake(connect(port), "ingest.test", config).expect_err("must not connect");
    match &err {
        TlsError::Certificate(why) => assert!(why.contains("UnknownIssuer"), "{why}"),
        other => panic!("expected a certificate error, got {other}"),
    }
    assert!(
        saw.recv_timeout(Duration::from_secs(10))
            .unwrap()
            .plaintext
            .is_empty()
    );

    // Same with a different private CA: trust is not transferable.
    let other_ca = self::pki(&["ingest.test"]);
    let (port, _saw) = echo_server(Arc::clone(&pki.server));
    let config = tls::client_config(roots_with(&other_ca.ca));
    assert!(matches!(
        tls::handshake(connect(port), "ingest.test", config),
        Err(TlsError::Certificate(_))
    ));
}

#[test]
fn a_plaintext_server_is_not_accepted_as_tls() {
    // Something that answers but does not speak TLS: there is no fallback.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut tcp, _) = listener.accept().unwrap();
        let _ = tcp.write_all(&[0x03; 1537]); // looks like an RTMP S0+S1
        let mut sink = [0u8; 1024];
        let _ = tcp.read(&mut sink);
    });
    let config = tls::client_config(tls::public_roots());
    let err = tls::handshake(connect(port), "ingest.test", config).expect_err("must not connect");
    assert!(
        matches!(err, TlsError::Protocol(_) | TlsError::Io(_)),
        "{err}"
    );
}

fn test_key(dir: &Path) -> Arc<StreamKey> {
    Arc::new(StreamKey::load(&common::write_key(dir, 0o600)).unwrap())
}

#[test]
fn the_dialer_never_sends_the_key_to_an_unverified_ingest() {
    let dir = common::workdir("tls-dialer-refuse");
    // The server's certificate is for a DNS name; the dialer connects by IP.
    let pki = pki(&["ingest.test"]);
    let (port, saw) = echo_server(Arc::clone(&pki.server));
    let endpoint = Endpoint {
        id: "t".into(),
        tls: true,
        host: "127.0.0.1".into(),
        port,
        app: "app".into(),
    };
    let dialer = RtmpDialer::new(
        endpoint,
        test_key(&dir),
        tls::client_config(roots_with(&pki.ca)),
    );
    let err = dialer.dial().err().expect("dial must fail");
    assert_eq!(err.class(), "tls_certificate", "{err}");
    assert!(
        err.is_rejection(),
        "certificate failures back off at the maximum"
    );
    assert!(matches!(err, UplinkError::Tls(TlsError::Certificate(_))));
    let saw = saw.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        saw.plaintext.is_empty(),
        "not one RTMP byte, let alone the key, before verification"
    );
}

/// Terminate TLS and relay the plaintext to a local RTMP server, the way an
/// RTMPS ingest front end does. Returns the port and a record of everything
/// the client sent inside the tunnel.
fn tls_front_end(config: Arc<ServerConfig>, backend_port: u16) -> (u16, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        tcp.set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        let mut client = StreamOwned::new(ServerConnection::new(config).unwrap(), tcp);
        let mut backend = TcpStream::connect(("127.0.0.1", backend_port)).unwrap();
        backend
            .set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        let mut seen = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        let idle = |e: &std::io::Error| {
            matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            )
        };
        'relay: loop {
            match client.read(&mut buf) {
                Ok(0) => break 'relay,
                Ok(n) => {
                    if seen.len() < 1 << 20 {
                        seen.extend_from_slice(&buf[..n]);
                    }
                    if backend.write_all(&buf[..n]).is_err() {
                        break 'relay;
                    }
                }
                Err(e) if idle(&e) => {}
                Err(_) => break 'relay,
            }
            match backend.read(&mut buf) {
                Ok(0) => break 'relay,
                Ok(n) => {
                    if client.write_all(&buf[..n]).is_err() {
                        break 'relay;
                    }
                }
                Err(e) if idle(&e) => {}
                Err(_) => break 'relay,
            }
        }
        // Half-close and let the backend finish reading: closing with its
        // replies still unread would reset the connection and cost it the
        // tail of the stream.
        let _ = backend.shutdown(std::net::Shutdown::Write);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            match backend.read(&mut buf) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if idle(&e) => {}
                Err(_) => break,
            }
        }
        let _ = tx.send(seen);
    });
    (port, rx)
}

#[test]
fn rtmps_publish_through_a_verified_tls_tunnel_delivers_the_stream() {
    let dir = common::workdir("tls-rtmps");

    // Three seconds of real encoder output to send.
    let source = dir.join("source.flv");
    let mut play = common::playout(
        &dir,
        &[
            "--fast",
            "--duration-seconds",
            "3",
            "--output-file",
            source.to_str().unwrap(),
        ],
    );
    assert!(
        play.wait(Duration::from_secs(60)).success(),
        "{}",
        play.log_text()
    );
    let mut parser = Parser::new();
    parser.push(&std::fs::read(&source).unwrap());
    let mut tags = Vec::new();
    while let Some(event) = parser.next_event().unwrap() {
        if let Event::Tag(tag) = event {
            tags.push(tag);
        }
    }

    // Fake ingest (plain RTMP) behind a TLS front end with a test certificate
    // that names the address being dialled.
    let rtmp_port = common::free_port();
    let received = dir.join("received.flv");
    let mut ingest = common::fake_ingest(
        rtmp_port,
        common::TEST_KEY,
        &received,
        &dir.join("ingest.log"),
    );
    let pki = pki(&["127.0.0.1"]);
    let (tls_port, tunnel) = tls_front_end(Arc::clone(&pki.server), rtmp_port);

    let endpoint = Endpoint {
        id: "t".into(),
        tls: true,
        host: "127.0.0.1".into(),
        port: tls_port,
        app: "app".into(),
    };
    assert_eq!(
        endpoint.tc_url(),
        format!("rtmps://127.0.0.1:{tls_port}/app")
    );
    let dialer = RtmpDialer::new(
        endpoint,
        test_key(&dir),
        tls::client_config(roots_with(&pki.ca)),
    );
    let mut link = dialer
        .dial()
        .unwrap_or_else(|err| panic!("rtmps dial failed [{}]: {err}", err.class()));

    // Publish the way the uplink does: configuration, then media from the
    // first keyframe with timestamps rebased to it.
    let avc = tags.iter().find(|t| t.is_avc_sequence_header()).unwrap();
    let aac = tags.iter().find(|t| t.is_aac_sequence_header()).unwrap();
    let meta = tags
        .iter()
        .find_map(|t| station_flv::parse_metadata(&t.data))
        .unwrap();
    assert_eq!(
        (meta.width, meta.height, meta.framerate),
        (Some(1920.0), Some(1080.0), Some(30.0))
    );
    let mut sent = link.send_metadata(&meta).unwrap();
    sent += link.send_tag(avc, 0).unwrap();
    sent += link.send_tag(aac, 0).unwrap();
    let first_key = tags
        .iter()
        .position(station_flv::Tag::is_video_keyframe)
        .unwrap();
    let base = tags[first_key].timestamp_ms;
    let began = Instant::now();
    for tag in tags[first_key..]
        .iter()
        .filter(|t| t.is_video_frame() || t.is_aac_frame())
    {
        sent += link.send_tag(tag, tag.timestamp_ms - base).unwrap();
        link.poll().unwrap();
    }
    link.close();
    drop(link);
    ingest.wait(Duration::from_secs(20));

    let (video, audio, duration) = common::check_received(&received);
    assert_eq!(video, 90);
    assert!(audio >= 138, "{audio}");
    assert!((duration - 3.0).abs() < 0.05, "{duration}");
    assert_eq!(common::decode_errors(&received), "");

    // Inside the tunnel the conversation is RTMP (version byte 3) and the key
    // is there, in the publish command: it travelled only under TLS.
    let seen = tunnel.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(seen[0], 3);
    let contains = |needle: &[u8]| seen.windows(needle.len()).any(|w| w == needle);
    assert!(contains(b"publish") && contains(common::TEST_KEY.as_bytes()));
    // The connect command is longer than one 128-byte chunk, so a one-byte
    // continuation header (0xC0 | chunk stream id) may fall inside the tcUrl;
    // remove those bytes, which never occur in an ASCII URL.
    let head: Vec<u8> = seen
        .iter()
        .take(8192)
        .copied()
        .filter(|b| *b < 0xC0)
        .collect();
    let tc_url = format!("rtmps://127.0.0.1:{tls_port}/app");
    if !head.windows(tc_url.len()).any(|w| w == tc_url.as_bytes()) {
        let at = seen.windows(5).position(|w| w == b"tcUrl").unwrap_or(0);
        panic!(
            "tcUrl not found; want {tc_url}; bytes near it: {:02x?}",
            &seen[at..(at + 60).min(seen.len())]
        );
    }
    println!(
        "rtmps: {sent} bytes published through a verified TLS tunnel in {:.2} s; ingest received {video} video + \
         {audio} audio packets, {duration:.3} s",
        began.elapsed().as_secs_f64()
    );
}
