//! The ingest allow-list (`config/transmission.json`) and endpoint parsing.

use std::fmt;
use std::net::IpAddr;
use std::path::Path;

use serde::Deserialize;

pub const TRANSMISSION_CONFIG_PATH: &str = "config/transmission.json";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransmissionConfig {
    pub version: u32,
    #[serde(default)]
    pub note: Option<String>,
    pub default_ingest: String,
    pub ingests: Vec<IngestEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IngestEntry {
    pub id: String,
    pub url: String,
}

/// A parsed, validated ingest address. There is deliberately no field for a
/// stream name: the key is supplied separately at publish time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub id: String,
    pub tls: bool,
    pub host: String,
    pub port: u16,
    pub app: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Io(String),
    Parse(String),
    UnsupportedVersion(u32),
    UnknownIngest {
        id: String,
        known: Vec<String>,
    },
    BadUrl {
        id: String,
        reason: String,
    },
    /// Plain RTMP to anything, or plain RTMP to loopback without the test flag.
    Plaintext {
        id: String,
        host: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io(e) | ConfigError::Parse(e) => write!(f, "{e}"),
            ConfigError::UnsupportedVersion(v) => {
                write!(f, "transmission config version {v} is not supported")
            }
            ConfigError::UnknownIngest { id, known } => {
                write!(
                    f,
                    "ingest `{id}` is not in the allow-list (known: {})",
                    known.join(", ")
                )
            }
            ConfigError::BadUrl { id, reason } => write!(f, "ingest `{id}`: {reason}"),
            ConfigError::Plaintext { id, host } => write!(
                f,
                "ingest `{id}` is plain rtmp:// to {host}; unencrypted transport is refused \
                 (only loopback addresses with --allow-insecure-local, for tests)"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

impl TransmissionConfig {
    pub fn load(config_root: &Path) -> Result<Self, ConfigError> {
        let path = config_root.join(TRANSMISSION_CONFIG_PATH);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| ConfigError::Io(format!("{}: {e}", path.display())))?;
        Self::parse(&text).map_err(|e| match e {
            ConfigError::Parse(msg) => ConfigError::Parse(format!("{}: {msg}", path.display())),
            other => other,
        })
    }

    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let config: Self =
            serde_json::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        if config.version != 1 {
            return Err(ConfigError::UnsupportedVersion(config.version));
        }
        Ok(config)
    }

    /// Look an ingest up by id (or the default) and validate its URL.
    pub fn resolve(
        &self,
        id: Option<&str>,
        allow_insecure_local: bool,
    ) -> Result<Endpoint, ConfigError> {
        let id = id.unwrap_or(&self.default_ingest);
        let entry =
            self.ingests
                .iter()
                .find(|e| e.id == id)
                .ok_or_else(|| ConfigError::UnknownIngest {
                    id: id.to_string(),
                    known: self.ingests.iter().map(|e| e.id.clone()).collect(),
                })?;
        Endpoint::parse(&entry.id, &entry.url, allow_insecure_local)
    }
}

fn is_loopback(host: &str) -> bool {
    match host.parse::<IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        // No name is trusted to mean loopback, not even `localhost`: the
        // resolver decides what a name means.
        Err(_) => false,
    }
}

impl Endpoint {
    pub fn parse(id: &str, url: &str, allow_insecure_local: bool) -> Result<Self, ConfigError> {
        let bad = |reason: &str| ConfigError::BadUrl {
            id: id.to_string(),
            reason: reason.to_string(),
        };
        let (tls, rest) = if let Some(rest) = url.strip_prefix("rtmps://") {
            (true, rest)
        } else if let Some(rest) = url.strip_prefix("rtmp://") {
            (false, rest)
        } else {
            return Err(bad("URL must start with rtmps://"));
        };
        if rest.contains(['@', '?', '#', ' ', '\\']) || rest.chars().any(char::is_control) {
            return Err(bad(
                "URL must not contain credentials, a query, a fragment or whitespace",
            ));
        }
        let (authority, path) = rest
            .split_once('/')
            .ok_or_else(|| bad("URL has no application path"))?;
        let bracketed = authority.starts_with('[');
        let (host, port) = match authority.strip_prefix('[') {
            // Bracketed IPv6 literal.
            Some(v6) => {
                let (addr, after) = v6
                    .split_once(']')
                    .ok_or_else(|| bad("unterminated IPv6 literal"))?;
                addr.parse::<std::net::Ipv6Addr>()
                    .map_err(|_| bad("invalid IPv6 literal"))?;
                let port = match after.strip_prefix(':') {
                    Some(p) => Some(p),
                    None if after.is_empty() => None,
                    None => return Err(bad("unexpected text after IPv6 literal")),
                };
                (addr.to_string(), port)
            }
            None => match authority.rsplit_once(':') {
                Some((h, p)) => (h.to_string(), Some(p)),
                None => (authority.to_string(), None),
            },
        };
        let host_ok = |c: char| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-') || (bracketed && c == ':')
        };
        if host.is_empty() || !host.chars().all(host_ok) {
            return Err(bad("invalid host name"));
        }
        let port = match port {
            Some(p) => p
                .parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
                .ok_or_else(|| bad("invalid port"))?,
            None if tls => 443,
            None => 1935,
        };
        // One path segment: the application. A second segment would be a
        // stream name, and the stream name is the key, which never lives here.
        if path.is_empty()
            || !path
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return Err(bad(
                "the path must be the RTMP application name only (letters, digits, `_`, `-`); \
                 never put a stream key in this file",
            ));
        }
        let plaintext_permitted = allow_insecure_local && is_loopback(&host);
        if !tls && !plaintext_permitted {
            return Err(ConfigError::Plaintext {
                id: id.to_string(),
                host,
            });
        }
        Ok(Self {
            id: id.to_string(),
            tls,
            host,
            port,
            app: path.to_string(),
        })
    }

    /// The `tcUrl` sent in the RTMP connect command: scheme, authority and
    /// application. It never contains the stream name.
    #[must_use]
    pub fn tc_url(&self) -> String {
        let scheme = if self.tls { "rtmps" } else { "rtmp" };
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!("{scheme}://{host}:{}/{}", self.port, self.app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_config_resolves_to_the_tls_ingest() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let config = TransmissionConfig::load(&root).unwrap();
        let endpoint = config.resolve(None, false).unwrap();
        assert_eq!(
            endpoint,
            Endpoint {
                id: "twitch-global".into(),
                tls: true,
                host: "ingest.global-contribute.live-video.net".into(),
                port: 443,
                app: "app".into(),
            }
        );
        assert_eq!(
            endpoint.tc_url(),
            "rtmps://ingest.global-contribute.live-video.net:443/app"
        );
        // Every shipped entry is TLS and valid without any test flag.
        for entry in &config.ingests {
            assert!(
                Endpoint::parse(&entry.id, &entry.url, false).unwrap().tls,
                "{}",
                entry.id
            );
        }
    }

    #[test]
    fn only_listed_ingests_can_be_selected() {
        let config = TransmissionConfig::parse(
            r#"{"version":1,"default_ingest":"a","ingests":[{"id":"a","url":"rtmps://a.example:443/app"}]}"#,
        )
        .unwrap();
        assert!(config.resolve(Some("a"), false).is_ok());
        // An id is a lookup key, never a URL.
        for id in ["b", "rtmps://evil.example/app", ""] {
            assert!(
                matches!(
                    config.resolve(Some(id), false),
                    Err(ConfigError::UnknownIngest { .. })
                ),
                "{id}"
            );
        }
        assert!(
            TransmissionConfig::parse(r#"{"version":2,"default_ingest":"a","ingests":[]}"#)
                .is_err()
        );
        assert!(
            TransmissionConfig::parse(
                r#"{"version":1,"default_ingest":"a","ingests":[],"key":"x"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn plaintext_is_refused_except_loopback_with_the_test_flag() {
        let plain = |url: &str, flag: bool| Endpoint::parse("t", url, flag);
        // Never without the flag, not even to loopback.
        assert!(matches!(
            plain("rtmp://127.0.0.1:1935/app", false),
            Err(ConfigError::Plaintext { .. })
        ));
        assert!(matches!(
            plain("rtmp://ingest.example.net/app", false),
            Err(ConfigError::Plaintext { .. })
        ));
        // Never to a remote host, flag or no flag.
        for url in [
            "rtmp://ingest.global-contribute.live-video.net/app",
            "rtmp://192.168.1.10:1935/app",
            "rtmp://10.0.0.1/app",
            "rtmp://0.0.0.0/app",
            "rtmp://localhost:1935/app",
            "rtmp://localhost.evil.example/app",
            "rtmp://127.0.0.1.evil.example/app",
        ] {
            assert!(
                matches!(plain(url, true), Err(ConfigError::Plaintext { .. })),
                "{url}"
            );
        }
        // Loopback literal with the flag: allowed, for tests.
        let local = plain("rtmp://127.0.0.1:19350/app", true).unwrap();
        assert_eq!(
            (local.tls, local.host.as_str(), local.port),
            (false, "127.0.0.1", 19350)
        );
        assert_eq!(plain("rtmp://[::1]:19350/app", true).unwrap().host, "::1");
        assert_eq!(plain("rtmp://127.0.0.1/app", true).unwrap().port, 1935);
    }

    #[test]
    fn urls_that_could_carry_a_key_or_redirect_are_rejected() {
        for url in [
            "https://ingest.example/app",
            "ingest.example/app",
            "rtmps://ingest.example",
            "rtmps://ingest.example/",
            "rtmps://ingest.example/app/live_123_key",
            "rtmps://ingest.example/app?key=live_123",
            "rtmps://user:pass@ingest.example/app",
            "rtmps://ingest.example:0/app",
            "rtmps://ingest.example:99999/app",
            "rtmps://ingest.example:443x/app",
            "rtmps:///app",
            "rtmps://ingest example/app",
            "rtmps://[::1/app",
            "rtmps://a:b:443/app",
        ] {
            assert!(
                matches!(
                    Endpoint::parse("t", url, true),
                    Err(ConfigError::BadUrl { .. })
                ),
                "{url}"
            );
        }
        let v6 = Endpoint::parse("t", "rtmps://[2001:db8::1]/app", false).unwrap();
        assert_eq!((v6.host.as_str(), v6.port), ("2001:db8::1", 443));
        assert_eq!(v6.tc_url(), "rtmps://[2001:db8::1]:443/app");
    }
}
