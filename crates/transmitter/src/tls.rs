//! The TLS client used for the ingest connection: rustls, the Mozilla root
//! set, certificate and host name verification always on. There is no switch
//! that turns verification off and no fallback to plaintext.

use std::io;
use std::net::TcpStream;
use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

pub type TlsStream = StreamOwned<ClientConnection, TcpStream>;

/// The public web PKI roots compiled into the binary.
#[must_use]
pub fn public_roots() -> RootCertStore {
    RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

/// A client configuration that trusts exactly `roots`. Production passes
/// [`public_roots`]; tests pass a private test CA.
#[must_use]
pub fn client_config(roots: RootCertStore) -> Arc<ClientConfig> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("the provider supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

#[derive(Debug)]
pub enum TlsError {
    /// `host` cannot be used as a TLS server name.
    BadServerName(String),
    /// The peer's certificate was rejected: unknown issuer, wrong name,
    /// expired and so on.
    Certificate(String),
    /// Any other TLS protocol failure.
    Protocol(String),
    Io(io::Error),
}

impl std::fmt::Display for TlsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TlsError::BadServerName(host) => write!(f, "`{host}` is not a valid TLS server name"),
            TlsError::Certificate(why) => write!(f, "server certificate rejected: {why}"),
            TlsError::Protocol(why) => write!(f, "TLS failure: {why}"),
            TlsError::Io(err) => write!(f, "I/O during TLS handshake: {err}"),
        }
    }
}

impl std::error::Error for TlsError {}

/// Run the TLS handshake to completion over `tcp`, verifying the peer against
/// `host`. Returns only once the certificate has been accepted, so a caller
/// that gets a stream back has a verified channel before it writes a byte.
pub fn handshake(
    tcp: TcpStream,
    host: &str,
    config: Arc<ClientConfig>,
) -> Result<TlsStream, TlsError> {
    let name = ServerName::try_from(host.to_string())
        .map_err(|_| TlsError::BadServerName(host.to_string()))?;
    let mut connection =
        ClientConnection::new(config, name).map_err(|err| TlsError::Protocol(err.to_string()))?;
    let mut tcp = tcp;
    while connection.is_handshaking() {
        if let Err(err) = connection.complete_io(&mut tcp) {
            // rustls reports its own errors wrapped in an io::Error.
            let tls = err
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<rustls::Error>());
            return Err(match tls {
                Some(rustls::Error::InvalidCertificate(why)) => {
                    TlsError::Certificate(format!("{why:?}"))
                }
                Some(other) => TlsError::Protocol(other.to_string()),
                None => TlsError::Io(err),
            });
        }
    }
    Ok(StreamOwned::new(connection, tcp))
}
