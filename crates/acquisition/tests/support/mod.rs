//! A tiny HTTPS/1.1 server on loopback with a throwaway CA, for exercising the
//! broker's policy without touching the public internet.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use station_acquisition::broker::{Broker, RetryPolicy};
use station_acquisition::client::HttpClient;
use station_acquisition::config::{Budgets, Registry};

/// A private CA and a server certificate for `localhost` / `127.0.0.1`.
pub struct Pki {
    pub root_der: Vec<u8>,
    server_config: Arc<ServerConfig>,
}

impl Pki {
    pub fn generate() -> Self {
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
            KeyUsagePurpose::DigitalSignature,
        ];
        ca_params
            .distinguished_name
            .push(DnType::CommonName, "broker test root");
        let ca_key = KeyPair::generate().unwrap();
        let ca_cert = ca_params.self_signed(&ca_key).unwrap();
        let issuer = Issuer::new(ca_params, ca_key);

        let leaf_params =
            CertificateParams::new(vec!["localhost".to_string(), "127.0.0.1".to_string()]).unwrap();
        let leaf_key = KeyPair::generate().unwrap();
        let leaf = leaf_params.signed_by(&leaf_key, &issuer).unwrap();

        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
        let server_config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(leaf.der().to_vec())], key)
            .unwrap();
        Pki {
            root_der: ca_cert.der().to_vec(),
            server_config: Arc::new(server_config),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub target: String,
    /// Header names lowercased.
    pub headers: Vec<(String, String)>,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap()
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Send no Content-Length and end the body by closing the connection.
    pub close_delimited: bool,
    /// Send only this many body bytes, then hold the connection open.
    pub stall_after: Option<usize>,
    /// Wait before answering.
    pub delay: Duration,
}

impl Reply {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Reply {
            status,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: body.into(),
            close_delimited: false,
            stall_after: None,
            delay: Duration::ZERO,
        }
    }
    pub fn json(body: &str) -> Self {
        Self::new(200, "application/json; charset=utf-8", body)
    }
    pub fn status(status: u16) -> Self {
        Self::new(status, "text/plain", format!("status {status}"))
    }
    pub fn redirect(status: u16, location: &str) -> Self {
        Self::status(status).header("Location", location)
    }
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

type Handler = dyn Fn(&Recorded) -> Reply + Send + Sync;

pub struct Server {
    pub origin: String,
    pub port: u16,
    requests: Arc<Mutex<Vec<Recorded>>>,
    pub max_concurrent: Arc<AtomicUsize>,
}

impl Server {
    pub fn start(pki: &Pki, handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static) -> Self {
        Self::start_on_host(pki, "localhost", handler)
    }

    pub fn start_on_host(
        pki: &Pki,
        host: &str,
        handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let active = Arc::new(AtomicUsize::new(0));
        let handler: Arc<Handler> = Arc::new(handler);
        let config = pki.server_config.clone();
        let (log, peak) = (requests.clone(), max_concurrent.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (config, handler, log, peak, active) = (
                    config.clone(),
                    handler.clone(),
                    log.clone(),
                    peak.clone(),
                    active.clone(),
                );
                std::thread::spawn(move || {
                    let _ = serve(stream, config, &*handler, &log, &peak, &active);
                });
            }
        });
        Server {
            origin: format!("https://{host}:{port}"),
            port,
            requests,
            max_concurrent,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }

    pub fn hits(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

fn serve(
    stream: TcpStream,
    config: Arc<ServerConfig>,
    handler: &Handler,
    log: &Mutex<Vec<Recorded>>,
    peak: &AtomicUsize,
    active: &AtomicUsize,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let conn = ServerConnection::new(config).map_err(std::io::Error::other)?;
    let mut tls = StreamOwned::new(conn, stream);
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if tls.read(&mut byte)? == 0 || head.len() > 16 * 1024 {
            return Ok(());
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next().unwrap_or("").split(' ');
    let recorded = Recorded {
        method: request_line.next().unwrap_or("").to_string(),
        target: request_line.next().unwrap_or("").to_string(),
        headers: lines
            .filter_map(|l| l.split_once(':'))
            .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect(),
    };
    log.lock().unwrap().push(recorded.clone());
    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
    peak.fetch_max(now, Ordering::SeqCst);
    let reply = handler(&recorded);
    std::thread::sleep(reply.delay);

    let mut out = format!("HTTP/1.1 {} Test\r\nConnection: close\r\n", reply.status);
    for (n, v) in &reply.headers {
        write!(out, "{n}: {v}\r\n").unwrap();
    }
    if !reply.close_delimited {
        write!(out, "Content-Length: {}\r\n", reply.body.len()).unwrap();
    }
    out.push_str("\r\n");
    let result = (|| -> std::io::Result<()> {
        tls.write_all(out.as_bytes())?;
        if let Some(n) = reply.stall_after {
            tls.write_all(&reply.body[..n.min(reply.body.len())])?;
            tls.flush()?;
            std::thread::sleep(Duration::from_secs(8));
        } else {
            tls.write_all(&reply.body)?;
            tls.conn.send_close_notify();
            tls.flush()?;
        }
        Ok(())
    })();
    active.fetch_sub(1, Ordering::SeqCst);
    result
}

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "station-broker-test-{}-{}-{tag}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn budgets() -> Budgets {
    Budgets {
        concurrent_global: 4,
        concurrent_per_origin: 1,
        connect_timeout_seconds: 5,
        small_total_timeout_seconds: 10,
        small_compressed_max_mib: 1,
        small_expanded_max_mib: 2,
        bulk_compressed_max_mib: 3,
        bulk_expanded_max_mib: 4,
        bulk_concurrent: 1,
        jitter_fraction: 0.0,
        retry_backoff_max_hours: 6,
        retry_attempts_per_cycle_max: 3,
        bulk_total_timeout_seconds: Some(20),
    }
}

/// An enabled, fetchable JSON source; override fields with `with`.
pub fn source(id: &str, server: &Server, path: &str) -> Value {
    json!({
        "id": id,
        "url": server.url(path),
        "method": "GET",
        "adapter": "statuspage",
        "poll_minutes": 30,
        "role": "service impact",
        "auth": "none",
        "live_enabled": true,
        "allowed_origin": server.origin,
        "allowed_redirect_origins": [],
        "body_class": "small",
        "accept": ["application/json"],
        "endpoint_status": "verified",
        "attribution": {"display_name": "ignored by the broker"}
    })
}

pub fn with(mut source: Value, overrides: &Value) -> Value {
    for (k, v) in overrides.as_object().unwrap() {
        source[k] = v.clone();
    }
    source
}

pub fn registry(sources: &[Value]) -> Registry {
    Registry::from_json(&json!({"version": "test", "sources": sources}).to_string()).unwrap()
}

pub fn test_retry() -> RetryPolicy {
    RetryPolicy {
        in_cycle_base: Duration::from_millis(20),
        in_cycle_max_wait: Duration::from_secs(3),
        backoff_base: Duration::from_secs(15 * 60),
    }
}

pub fn broker(pki: &Pki, state: &TempDir, sources: &[Value]) -> Broker {
    broker_with(pki, state, sources, budgets(), None)
}

pub fn broker_with(
    pki: &Pki,
    state: &TempDir,
    sources: &[Value],
    budgets: Budgets,
    credentials: Option<&std::path::Path>,
) -> Broker {
    let client = HttpClient::with_test_root(&budgets, &pki.root_der);
    Broker::new(registry(sources), budgets, client, &state.0, credentials)
        .unwrap()
        .with_retry_policy(test_retry())
}

/// Every file under the state directory, relative, sorted.
pub fn state_files(state: &TempDir) -> Vec<String> {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(&state.0, &state.0, &mut out);
    out.sort();
    out
}

pub fn spooled(state: &TempDir, source_id: &str) -> Vec<String> {
    state_files(state)
        .into_iter()
        .filter(|f| f.starts_with(&format!("spool/raw/{source_id}/")))
        .collect()
}

/// Write the parser's verdict on a spooled receipt, as `station-parser` does.
pub fn ack(state: &TempDir, source_id: &str, receipt_id: &str, accepted: bool) {
    let dir = state.0.join("spool/acks").join(source_id);
    std::fs::create_dir_all(&dir).unwrap();
    let verdict = if accepted { "accepted" } else { "rejected" };
    std::fs::write(dir.join(format!("{receipt_id}.{verdict}")), b"").unwrap();
}
