//! The first step of a two-step fetch: read the discovery document a
//! source's `url` names and pick the one asset the registry entry
//! describes. Two document kinds exist:
//!
//! * `github_release_asset`: a GitHub release (JSON) whose assets live
//!   under one repository's release downloads.
//! * `gdelt_lastupdate`: GDELT's `lastupdate.txt` index (text), one line
//!   per newest 15-minute file: size in bytes, MD5 and URL. The asset is
//!   requested beside the index on the source's own origin over HTTPS,
//!   whatever scheme the index writes, and must match the size and MD5 the
//!   index states.

use std::fs::File;
use std::io::Read;

use md5::{Digest, Md5};
use serde_json::Value;

use crate::client::{FailureKind, FetchError, Fetched};
use crate::config::{
    DISCOVERY_GDELT_LASTUPDATE, DISCOVERY_GITHUB_RELEASE_ASSET, Discovery, Source,
};
use crate::url::HttpsUrl;

/// Most lines read from a GDELT index; today's has three.
const INDEX_LINES_MAX: usize = 16;

/// The asset to request, and what the index says it must be.
pub(crate) struct Asset {
    pub url: HttpsUrl,
    expected: Option<Expected>,
}

struct Expected {
    bytes: u64,
    /// Lower-case hex.
    md5: String,
}

impl Discovery {
    /// The media type of the discovery document.
    #[must_use]
    pub fn document_type(&self) -> &'static str {
        if self.kind == DISCOVERY_GDELT_LASTUPDATE {
            "text/plain"
        } else {
            "application/json"
        }
    }
}

impl Asset {
    /// Hold a stored asset to what the index stated. On a mismatch the
    /// temp body is removed and the fetch fails.
    pub(crate) fn check(&self, fetched: &Fetched) -> Result<(), FetchError> {
        let Some(expected) = &self.expected else {
            return Ok(());
        };
        let result = if fetched.bytes == expected.bytes {
            md5_hex(fetched).and_then(|md5| {
                (md5 == expected.md5).then_some(()).ok_or_else(|| {
                    FetchError::new(FailureKind::Discovery, "asset MD5 differs from the index")
                })
            })
        } else {
            Err(FetchError::new(
                FailureKind::Discovery,
                "asset size differs from the index",
            ))
        };
        if result.is_err() {
            let _ = std::fs::remove_file(&fetched.tmp_path);
        }
        result
    }
}

fn md5_hex(fetched: &Fetched) -> Result<String, FetchError> {
    let io = |e: std::io::Error| FetchError::new(FailureKind::Io, format!("spool: {}", e.kind()));
    let mut file = File::open(&fetched.tmp_path).map_err(io)?;
    let mut hasher = Md5::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(station_contracts::observation::lower_hex(
        &hasher.finalize(),
    ))
}

/// Pick the asset a discovery document names.
pub(crate) fn discover_asset(
    source: &Source,
    discovery: &Discovery,
    document: &[u8],
) -> Result<Asset, FetchError> {
    match discovery.kind.as_str() {
        DISCOVERY_GITHUB_RELEASE_ASSET => Ok(Asset {
            url: release_asset(source, discovery, document)?,
            expected: None,
        }),
        DISCOVERY_GDELT_LASTUPDATE => gdelt_file(source, discovery, document),
        _ => Err(FetchError::new(
            FailureKind::Config,
            "unsupported discovery kind",
        )),
    }
}

/// The one index line whose file is `<YYYYMMDDHHMMSS><asset_suffix>` in
/// the index's own directory on the source's own host.
fn gdelt_file(
    source: &Source,
    discovery: &Discovery,
    document: &[u8],
) -> Result<Asset, FetchError> {
    let fail = |what: &str| FetchError::new(FailureKind::Discovery, what.to_string());
    let text = std::str::from_utf8(document).map_err(|_| fail("index is not UTF-8"))?;
    let index =
        HttpsUrl::parse(&source.url).map_err(|e| FetchError::new(FailureKind::Config, e.0))?;
    // `<host>[:port]/<index directory>/`: the asset sits beside the index.
    let origin = index.origin();
    let path = index.path();
    let beside = if discovery.listed_under.is_empty() {
        format!(
            "{}{}",
            origin.strip_prefix("https://").unwrap_or(&origin),
            &path[..=path.rfind('/').unwrap_or(0)]
        )
    } else {
        discovery.listed_under.clone()
    };
    let mut found: Option<(String, Expected)> = None;
    for line in text.lines().take(INDEX_LINES_MAX) {
        let mut parts = line.split_ascii_whitespace();
        let (Some(bytes), Some(md5), Some(url), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(fail("index line is not <bytes> <md5> <url>"));
        };
        let Some(name) = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"))
            .and_then(|rest| rest.strip_prefix(beside.as_str()))
            .filter(|name| {
                name.strip_suffix(&discovery.asset_suffix)
                    .is_some_and(|stamp| {
                        stamp.len() == 14 && stamp.bytes().all(|b| b.is_ascii_digit())
                    })
            })
        else {
            continue;
        };
        let bytes = bytes
            .parse()
            .map_err(|_| fail("index size is not a number"))?;
        let md5_ok = md5.len() == 32
            && md5
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !md5_ok {
            return Err(fail("index MD5 is not 32 lower-case hex digits"));
        }
        if found.is_some() {
            return Err(fail("index lists more than one matching file"));
        }
        let expected = Expected {
            bytes,
            md5: md5.to_string(),
        };
        found = Some((name.to_string(), expected));
    }
    let (name, expected) =
        found.ok_or_else(|| fail("no index line matches the registry suffix"))?;
    let url = index
        .join(&name)
        .map_err(|_| fail("index file name is not a plain path"))?;
    Ok(Asset {
        url,
        expected: Some(expected),
    })
}

/// Pick the asset a release document names. The release API is discovery
/// only: the asset must be named as the registry entry describes and must
/// live under that repository's release downloads on an approved origin.
fn release_asset(
    source: &Source,
    discovery: &Discovery,
    document: &[u8],
) -> Result<HttpsUrl, FetchError> {
    let fail = |what: &str| FetchError::new(FailureKind::Discovery, what.to_string());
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
