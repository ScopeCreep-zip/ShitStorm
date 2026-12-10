//! One bounded, policy-checked HTTPS fetch.
//!
//! Enforced here, independently of any OS-level egress policy:
//!
//! * HTTPS only, certificates validated against the bundled webpki roots
//!   (rustls + aws-lc-rs); verification cannot be switched off.
//! * Proxy settings from the environment are ignored.
//! * Resolved addresses must be public; a name that resolves to a loopback,
//!   private or link-local address is refused.
//! * Redirects are never followed by the HTTP library. Each `Location` is
//!   resolved here and followed only if its origin is listed in the source's
//!   `allowed_redirect_origins`; anything else is a failure.
//! * The source's credential is attached only to requests whose origin is the
//!   source's own `allowed_origin`.
//! * Bodies are streamed to a temp file while counting bytes: the wire
//!   (compressed) and stored (expanded) caps both apply mid-stream, and the
//!   total timeout covers the body.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::config::Config;
use ureq::http::{HeaderMap, Uri};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Body};

use crate::config::{BodyClass, Budgets, DISCOVERY_GITHUB_RELEASE_ASSET, Discovery, Source};
use crate::credentials::Secret;
use crate::timeutil;
use crate::url::HttpsUrl;

const MAX_REDIRECTS: usize = 5;
const CHUNK: usize = 64 * 1024;
const HEADER_VALUE_MAX: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// The registry entry cannot be fetched as written.
    Config,
    Credential,
    Dns,
    AddressDenied,
    Connect,
    Tls,
    Timeout,
    Transport,
    HttpStatus,
    RedirectDenied,
    RedirectInvalid,
    TooManyRedirects,
    BodyTooLarge,
    ContentType,
    ContentEncoding,
    Discovery,
    /// The parser has not consumed earlier fetches; no request was made.
    SpoolBacklog,
    Io,
}

impl FailureKind {
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            FailureKind::Config => "config",
            FailureKind::Credential => "credential",
            FailureKind::Dns => "dns",
            FailureKind::AddressDenied => "address_denied",
            FailureKind::Connect => "connect",
            FailureKind::Tls => "tls",
            FailureKind::Timeout => "timeout",
            FailureKind::Transport => "transport",
            FailureKind::HttpStatus => "http_status",
            FailureKind::RedirectDenied => "redirect_denied",
            FailureKind::RedirectInvalid => "redirect_invalid",
            FailureKind::TooManyRedirects => "too_many_redirects",
            FailureKind::BodyTooLarge => "body_too_large",
            FailureKind::ContentType => "content_type",
            FailureKind::ContentEncoding => "content_encoding",
            FailureKind::Discovery => "discovery",
            FailureKind::SpoolBacklog => "spool_backlog",
            FailureKind::Io => "io",
        }
    }

    /// Worth another attempt within the same cycle.
    fn transient(self) -> bool {
        matches!(
            self,
            FailureKind::Dns | FailureKind::Connect | FailureKind::Timeout | FailureKind::Transport
        )
    }
}

/// A failed fetch. `detail` is bounded metadata written by this module; it
/// never contains header values, query strings or provider-supplied text.
#[derive(Debug, Clone)]
pub struct FetchError {
    pub kind: FailureKind,
    pub status: Option<u16>,
    pub detail: String,
    pub retryable: bool,
    pub retry_after: Option<Duration>,
}

impl FetchError {
    fn new(kind: FailureKind, detail: impl Into<String>) -> Self {
        FetchError {
            kind,
            status: None,
            detail: detail.into(),
            retryable: kind.transient(),
            retry_after: None,
        }
    }
}

#[derive(Debug)]
pub struct Fetched {
    /// Fully written body, still under its temp name.
    pub tmp_path: PathBuf,
    /// Final URL, safe to store (see [`crate::spool::Receipt::url`]).
    pub url: String,
    pub status: u16,
    pub content_type: Option<String>,
    pub sha256: String,
    pub bytes: u64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[derive(Debug)]
pub enum FetchOutcome {
    Fetched(Fetched),
    /// 304: the provider confirmed our validators are current.
    NotModified,
}

pub struct FetchRequest<'a> {
    pub source: &'a Source,
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
    pub credential: Option<&'a Secret>,
    /// Directory (the source's spool directory) for the temp body.
    pub tmp_dir: &'a Path,
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64/10 shared address space
                || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0/24 protocol assignments
                || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18/15 benchmarking
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b) // NAT64
                || s[..6] == [0, 0, 0, 0, 0, 0]) // v4-compatible and friends
        }
    }
}

/// Resolves with the standard resolver, then refuses the whole answer if any
/// address is not public. Applies to every hop, so a redirect or a DNS answer
/// cannot steer the broker at an internal service.
#[derive(Debug)]
struct GuardedResolver {
    inner: DefaultResolver,
    allow_loopback: bool,
}

const ADDRESS_DENIED: &str = "resolved address is not public";

impl Resolver for GuardedResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addrs = self.inner.resolve(uri, config, timeout)?;
        for addr in &addrs {
            let ip = addr.ip();
            let loopback_ok =
                self.allow_loopback && (ip.is_loopback() || ip == IpAddr::V4(Ipv4Addr::LOCALHOST));
            if !loopback_ok && !is_public(ip) {
                return Err(ureq::Error::Io(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    ADDRESS_DENIED,
                )));
            }
        }
        Ok(addrs)
    }
}

pub struct HttpClient {
    agent: Agent,
    budgets: Budgets,
}

impl HttpClient {
    /// The production client: bundled webpki roots, public addresses only.
    #[must_use]
    pub fn new(budgets: &Budgets) -> Self {
        Self::build(budgets, RootCerts::WebPki, false)
    }

    /// A client that trusts exactly one extra root certificate (DER) instead
    /// of the public roots, and may connect to loopback. For exercising the
    /// policy against a local TLS server; it still requires HTTPS, still
    /// validates the chain and host name, and still refuses every other
    /// non-public address. The broker binary never calls this.
    #[must_use]
    pub fn with_test_root(budgets: &Budgets, root_der: &[u8]) -> Self {
        let cert = Certificate::from_der(root_der).to_owned();
        Self::build(budgets, RootCerts::new_with_certs(&[cert]), true)
    }

    fn build(budgets: &Budgets, roots: RootCerts, allow_loopback: bool) -> Self {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(roots)
            .unversioned_rustls_crypto_provider(provider)
            .build();
        let config = Agent::config_builder()
            .https_only(true)
            .tls_config(tls)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(crate::USER_AGENT)
            .timeout_resolve(Some(budgets.connect_timeout()))
            .timeout_connect(Some(budgets.connect_timeout()))
            .max_idle_connections(0)
            .build();
        let resolver = GuardedResolver {
            inner: DefaultResolver::default(),
            allow_loopback,
        };
        HttpClient {
            agent: Agent::with_parts(config, DefaultConnector::new(), resolver),
            budgets: budgets.clone(),
        }
    }

    /// Fetch one source. On success the body is in a temp file in
    /// `request.tmp_dir`; the caller renames or removes it.
    pub fn fetch(&self, request: &FetchRequest<'_>) -> Result<FetchOutcome, FetchError> {
        let source = request.source;
        if let Some(reason) = source.blocked_reason() {
            return Err(FetchError::new(FailureKind::Config, reason));
        }
        let start =
            HttpsUrl::parse(&source.url).map_err(|e| FetchError::new(FailureKind::Config, e.0))?;
        if start.origin() != source.allowed_origin {
            return Err(FetchError::new(
                FailureKind::Config,
                "url is not on allowed_origin",
            ));
        }
        let conditional = Conditional {
            etag: request.etag,
            last_modified: request.last_modified,
        };

        match &source.discovery {
            None => {
                let accept = source.accept.join(", ");
                let deadline = Instant::now() + self.budgets.total_timeout(source.body_class);
                let (response, url) = self.get(
                    source,
                    start,
                    &accept,
                    &conditional,
                    request.credential,
                    deadline,
                )?;
                if response.status().as_u16() == 304 {
                    return Ok(FetchOutcome::NotModified);
                }
                let validators = Validators::from(response.headers());
                self.store(
                    source,
                    response,
                    &url,
                    validators,
                    request.tmp_dir,
                    deadline,
                )
                .map(FetchOutcome::Fetched)
            }
            Some(discovery) => {
                // Step 1: the discovery document, under the small budget,
                // with the validators and the credential.
                let deadline = Instant::now() + self.budgets.total_timeout(BodyClass::Small);
                let (response, _) = self.get(
                    source,
                    start,
                    "application/json",
                    &conditional,
                    request.credential,
                    deadline,
                )?;
                if response.status().as_u16() == 304 {
                    return Ok(FetchOutcome::NotModified);
                }
                let validators = Validators::from(response.headers());
                check_content_type(response.headers(), &["application/json".to_string()])?;
                let mut document = Vec::new();
                drain(
                    response,
                    self.budgets.compressed_max(BodyClass::Small),
                    self.budgets.expanded_max(BodyClass::Small),
                    deadline,
                    &mut document,
                )?;
                let asset = discover_asset(source, discovery, &document)?;

                // Step 2: the asset, unconditionally, under the source's own
                // budget. The discovered URL is held to the redirect policy.
                let accept = source.accept.join(", ");
                let deadline = Instant::now() + self.budgets.total_timeout(source.body_class);
                let (response, url) = self.get(
                    source,
                    asset,
                    &accept,
                    &Conditional::NONE,
                    request.credential,
                    deadline,
                )?;
                if response.status().as_u16() == 304 {
                    return Err(FetchError::new(
                        FailureKind::HttpStatus,
                        "unsolicited 304 for the asset",
                    ));
                }
                self.store(
                    source,
                    response,
                    &url,
                    validators,
                    request.tmp_dir,
                    deadline,
                )
                .map(FetchOutcome::Fetched)
            }
        }
    }

    /// Issue a GET and walk approved redirects. Returns a 200 or (only when
    /// validators were sent) a 304; every other status is an error.
    fn get(
        &self,
        source: &Source,
        start: HttpsUrl,
        accept: &str,
        conditional: &Conditional<'_>,
        credential: Option<&Secret>,
        deadline: Instant,
    ) -> Result<(ureq::http::Response<Body>, HttpsUrl), FetchError> {
        let mut url = start;
        for _hop in 0..=MAX_REDIRECTS {
            let origin = url.origin();
            let own_origin = origin == source.allowed_origin;
            if !own_origin && !source.redirect_allowed(&origin) {
                return Err(FetchError::new(
                    FailureKind::RedirectDenied,
                    format!("origin {origin} is not approved for this source"),
                ));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(FetchError::new(
                    FailureKind::Timeout,
                    "total timeout reached",
                ));
            }
            let mut req = self
                .agent
                .get(url.as_request_string())
                .header("Accept", accept)
                .header("Accept-Encoding", "gzip");
            if let Some(etag) = conditional.etag {
                req = req.header("If-None-Match", etag);
            }
            if let Some(lm) = conditional.last_modified {
                req = req.header("If-Modified-Since", lm);
            }
            // The credential goes to the source's own origin and nowhere else.
            if let (true, Some(spec), Some(secret)) = (own_origin, &source.credential, credential) {
                req = req.header(
                    spec.header.as_str(),
                    format!("{}{}", spec.prefix, secret.expose()),
                );
            }
            let response = req
                .config()
                .timeout_global(Some(remaining))
                .build()
                .call()
                .map_err(|error| transport_error(&error))?;
            let status = response.status().as_u16();
            match status {
                200 => return Ok((response, url)),
                304 if conditional.is_some() => return Ok((response, url)),
                301 | 302 | 303 | 307 | 308 => {
                    let location = response
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .ok_or_else(|| {
                            FetchError::new(
                                FailureKind::RedirectInvalid,
                                "redirect without a usable Location",
                            )
                        })?;
                    let next = url
                        .join(location)
                        .map_err(|e| FetchError::new(FailureKind::RedirectInvalid, e.0))?;
                    let next_origin = next.origin();
                    // A same-origin redirect must be listed too.
                    if !source.redirect_allowed(&next_origin) {
                        return Err(FetchError::new(
                            FailureKind::RedirectDenied,
                            format!("redirect to {next_origin} is not approved for this source"),
                        ));
                    }
                    url = next;
                }
                _ => {
                    let mut err =
                        FetchError::new(FailureKind::HttpStatus, format!("HTTP {status}"));
                    err.status = Some(status);
                    err.retryable = matches!(status, 408 | 425 | 429 | 500..=599);
                    err.retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| timeutil::retry_after(v, timeutil::now()));
                    return Err(err);
                }
            }
        }
        Err(FetchError::new(
            FailureKind::TooManyRedirects,
            "more than 5 redirects",
        ))
    }

    fn store(
        &self,
        source: &Source,
        response: ureq::http::Response<Body>,
        url: &HttpsUrl,
        validators: Validators,
        tmp_dir: &Path,
        deadline: Instant,
    ) -> Result<Fetched, FetchError> {
        let status = response.status().as_u16();
        let content_type = check_content_type(response.headers(), &source.accept)?;
        let tmp_path = tmp_dir.join(format!(
            "incoming-{}-{:016x}.body.tmp",
            std::process::id(),
            fastrand::u64(..)
        ));
        let io_err =
            |e: io::Error| FetchError::new(FailureKind::Io, format!("spool: {}", e.kind()));
        let mut file = File::create(&tmp_path).map_err(io_err)?;
        let result = drain(
            response,
            self.budgets.compressed_max(source.body_class),
            self.budgets.expanded_max(source.body_class),
            deadline,
            &mut file,
        )
        .and_then(|done| file.sync_all().map(|()| done).map_err(io_err));
        match result {
            Ok((sha256, bytes)) => Ok(Fetched {
                tmp_path,
                // Signed CDN query strings are not kept.
                url: if url.origin() == source.allowed_origin {
                    url.as_request_string()
                } else {
                    url.without_query()
                },
                status,
                content_type: Some(content_type),
                sha256,
                bytes,
                etag: validators.etag,
                last_modified: validators.last_modified,
            }),
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&tmp_path);
                Err(e)
            }
        }
    }
}

struct Conditional<'a> {
    etag: Option<&'a str>,
    last_modified: Option<&'a str>,
}

impl Conditional<'_> {
    const NONE: Conditional<'static> = Conditional {
        etag: None,
        last_modified: None,
    };

    fn is_some(&self) -> bool {
        self.etag.is_some() || self.last_modified.is_some()
    }
}

struct Validators {
    etag: Option<String>,
    last_modified: Option<String>,
}

impl Validators {
    fn from(headers: &HeaderMap) -> Self {
        let pick = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|v| {
                    !v.is_empty()
                        && v.len() <= HEADER_VALUE_MAX
                        && v.bytes().all(|b| (0x20..=0x7e).contains(&b))
                })
                .map(str::to_string)
        };
        Validators {
            etag: pick("etag"),
            last_modified: pick("last-modified"),
        }
    }
}

/// The response's media type, lowercased, without parameters; an error unless
/// the registry entry lists it.
fn check_content_type(headers: &HeaderMap, accept: &[String]) -> Result<String, FetchError> {
    let media = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    if media.is_empty() {
        return Err(FetchError::new(
            FailureKind::ContentType,
            "response has no Content-Type",
        ));
    }
    if !accept.contains(&media) {
        let shown: String = media
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '+' | '-' | '.'))
            .take(60)
            .collect();
        return Err(FetchError::new(
            FailureKind::ContentType,
            format!("Content-Type {shown} is not accepted for this source"),
        ));
    }
    Ok(media)
}

/// Counts bytes read off the wire and fails once the cap is passed.
struct WireLimit<R> {
    inner: R,
    read: u64,
    cap: u64,
    exceeded: Rc<Cell<bool>>,
}

impl<R: Read> Read for WireLimit<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        if self.read > self.cap {
            self.exceeded.set(true);
            return Err(io::Error::other("wire size cap exceeded"));
        }
        Ok(n)
    }
}

/// Stream a response body into `out`, hashing as it goes. Stops with an error
/// as soon as either cap or the deadline is passed; nothing is buffered
/// beyond one chunk.
fn drain(
    response: ureq::http::Response<Body>,
    wire_cap: u64,
    stored_cap: u64,
    deadline: Instant,
    out: &mut dyn Write,
) -> Result<(String, u64), FetchError> {
    let too_large = |what: &str| FetchError::new(FailureKind::BodyTooLarge, what.to_string());
    let headers = response.headers();
    let declared = headers
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok());
    if declared.is_some_and(|n| n > wire_cap) {
        return Err(too_large("declared Content-Length exceeds the size cap"));
    }
    let encoding = headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let gzip = match encoding.as_str() {
        "" | "identity" => false,
        "gzip" | "x-gzip" => true,
        _ => {
            return Err(FetchError::new(
                FailureKind::ContentEncoding,
                "unsupported Content-Encoding",
            ));
        }
    };

    let exceeded = Rc::new(Cell::new(false));
    let wire = WireLimit {
        inner: response.into_body().into_reader(),
        read: 0,
        cap: wire_cap,
        exceeded: exceeded.clone(),
    };
    let mut reader: Box<dyn Read> = if gzip {
        Box::new(GzDecoder::new(wire))
    } else {
        Box::new(wire)
    };
    // An identity body is bounded by both budgets: it is wire and stored at once.
    let stored_cap = if gzip {
        stored_cap
    } else {
        stored_cap.min(wire_cap)
    };

    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut buf = vec![0u8; CHUNK];
    loop {
        if Instant::now() >= deadline {
            return Err(FetchError::new(
                FailureKind::Timeout,
                "total timeout reached while reading the body",
            ));
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) if exceeded.get() => return Err(too_large("body exceeds the wire size cap")),
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                return Err(FetchError::new(
                    FailureKind::Timeout,
                    "timeout while reading the body",
                ));
            }
            Err(e)
                if gzip
                    && matches!(
                        e.kind(),
                        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData
                    ) =>
            {
                return Err(FetchError::new(
                    FailureKind::ContentEncoding,
                    "gzip body is corrupt",
                ));
            }
            Err(e) => {
                // ureq reports its own timeouts through the reader as well.
                let timed_out = e
                    .get_ref()
                    .is_some_and(|inner| inner.to_string().contains("timeout"));
                let kind = if timed_out {
                    FailureKind::Timeout
                } else {
                    FailureKind::Transport
                };
                return Err(FetchError::new(
                    kind,
                    format!("body read failed: {}", e.kind()),
                ));
            }
        };
        total += n as u64;
        if total > stored_cap {
            return Err(too_large("body exceeds the expanded size cap"));
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| FetchError::new(FailureKind::Io, format!("spool write: {}", e.kind())))?;
    }
    let sha256 = format!("{:x}", hasher.finalize());
    Ok((sha256, total))
}

/// Pick the asset a release document names. The release API is discovery
/// only: the asset must be named as the registry entry describes and must
/// live under that repository's release downloads on an approved origin.
fn discover_asset(
    source: &Source,
    discovery: &Discovery,
    document: &[u8],
) -> Result<HttpsUrl, FetchError> {
    let fail = |what: &str| FetchError::new(FailureKind::Discovery, what.to_string());
    if discovery.kind != DISCOVERY_GITHUB_RELEASE_ASSET {
        return Err(FetchError::new(
            FailureKind::Config,
            "unsupported discovery kind",
        ));
    }
    let doc: Value =
        serde_json::from_slice(document).map_err(|_| fail("release document is not JSON"))?;
    let assets = doc
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("release document has no assets"))?;
    let mut best: Option<(&str, &str)> = None;
    for asset in assets.iter().take(64) {
        let (Some(name), Some(url)) = (
            asset.get("name").and_then(Value::as_str),
            asset.get("browser_download_url").and_then(Value::as_str),
        ) else {
            continue;
        };
        let plain = name.len() <= 128
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if plain
            && name.contains(&discovery.asset_contains)
            && name.ends_with(&discovery.asset_suffix)
            && best.is_none_or(|(n, _)| name > n)
        {
            best = Some((name, url));
        }
    }
    let (name, url) = best.ok_or_else(|| fail("no asset matches the registry pattern"))?;
    let url = HttpsUrl::parse(url).map_err(|_| fail("asset URL is not a plain HTTPS URL"))?;
    let origin = url.origin();
    if origin != source.allowed_origin && !source.redirect_allowed(&origin) {
        return Err(FetchError::new(
            FailureKind::RedirectDenied,
            format!("asset origin {origin} is not approved for this source"),
        ));
    }
    let prefix = format!("/{}/releases/download/", discovery.repository);
    if !url.path().starts_with(&prefix) || !url.path().ends_with(&format!("/{name}")) {
        return Err(fail(
            "asset URL is not under the expected repository's releases",
        ));
    }
    Ok(url)
}

/// Classify a transport error without echoing library text that could carry
/// a URL or header value.
fn transport_error(error: &ureq::Error) -> FetchError {
    use ureq::Error as E;
    let (kind, detail): (FailureKind, String) = match error {
        E::Timeout(_) => (FailureKind::Timeout, "request timed out".into()),
        E::HostNotFound => (FailureKind::Dns, "host not found".into()),
        E::ConnectionFailed => (FailureKind::Connect, "connection failed".into()),
        E::Tls(_) | E::Rustls(_) | E::Pem(_) | E::TlsRequired => (
            FailureKind::Tls,
            "TLS handshake or certificate validation failed".into(),
        ),
        E::RequireHttpsOnly(_) => (FailureKind::Config, "plain HTTP is not permitted".into()),
        E::BadUri(_) | E::Http(_) => (FailureKind::Config, "request could not be built".into()),
        E::Io(e)
            if e.kind() == io::ErrorKind::PermissionDenied
                && e.get_ref().is_some_and(|i| i.to_string() == ADDRESS_DENIED) =>
        {
            (FailureKind::AddressDenied, ADDRESS_DENIED.into())
        }
        E::Io(e) if e.kind() == io::ErrorKind::TimedOut => {
            (FailureKind::Timeout, "request timed out".into())
        }
        E::Io(e) => {
            // rustls surfaces certificate failures as I/O errors on the stream.
            let tls = e.get_ref().is_some_and(
                <dyn std::error::Error + std::marker::Send + std::marker::Sync + 'static>::is::<
                    rustls::Error,
                >,
            );
            if tls {
                (
                    FailureKind::Tls,
                    "TLS handshake or certificate validation failed".into(),
                )
            } else {
                (FailureKind::Connect, format!("I/O error: {}", e.kind()))
            }
        }
        E::Protocol(_) | E::LargeResponseHeader(_, _) | E::BodyStalled => (
            FailureKind::Transport,
            "malformed or stalled HTTP response".into(),
        ),
        _ => (FailureKind::Transport, "transport error".into()),
    };
    FetchError::new(kind, detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_pass() {
        for ok in ["93.184.216.34", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(is_public(ok.parse().unwrap()), "{ok}");
        }
        for bad in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "192.0.2.1",
            "::1",
            "::",
            "fe80::1",
            "fc00::1",
            "fd12::1",
            "::ffff:10.0.0.1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "2001:db8::1",
            "ff02::1",
        ] {
            assert!(!is_public(bad.parse().unwrap()), "{bad}");
        }
    }
}
