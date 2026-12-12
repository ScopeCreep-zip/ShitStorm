//! Source registry and request budgets, validated at load so a bad entry
//! stops the broker instead of becoming a request.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use time::OffsetDateTime;

mod window;
pub use window::TimeWindow;

use crate::url::HttpsUrl;

pub const REGISTRY_PATH: &str = "intelligence/source-registry.json";
pub const PROFILE_PATH: &str = "config/runtime-profile.json";

const MIB: u64 = 1024 * 1024;
/// Used only when the profile does not set `bulk_total_timeout_seconds`.
const BULK_TIMEOUT_DEFAULT_SECONDS: u64 = 3600;

/// The `acquisition` object of `config/runtime-profile.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Budgets {
    pub concurrent_global: usize,
    pub concurrent_per_origin: usize,
    pub connect_timeout_seconds: u64,
    pub small_total_timeout_seconds: u64,
    pub small_compressed_max_mib: u64,
    pub small_expanded_max_mib: u64,
    pub bulk_compressed_max_mib: u64,
    pub bulk_expanded_max_mib: u64,
    pub bulk_concurrent: usize,
    pub jitter_fraction: f64,
    pub retry_backoff_max_hours: u64,
    pub retry_attempts_per_cycle_max: u32,
    #[serde(default)]
    pub bulk_total_timeout_seconds: Option<u64>,
}

#[derive(Deserialize)]
struct Profile {
    acquisition: Budgets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BodyClass {
    Small,
    Bulk,
}

impl Budgets {
    pub fn load(config_dir: &Path) -> Result<Self, String> {
        let path = config_dir.join(PROFILE_PATH);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let profile: Profile =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        profile
            .acquisition
            .validate()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(profile.acquisition)
    }

    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            ("concurrent_global", self.concurrent_global as u64),
            ("concurrent_per_origin", self.concurrent_per_origin as u64),
            ("connect_timeout_seconds", self.connect_timeout_seconds),
            (
                "small_total_timeout_seconds",
                self.small_total_timeout_seconds,
            ),
            ("small_compressed_max_mib", self.small_compressed_max_mib),
            ("small_expanded_max_mib", self.small_expanded_max_mib),
            ("bulk_compressed_max_mib", self.bulk_compressed_max_mib),
            ("bulk_expanded_max_mib", self.bulk_expanded_max_mib),
            ("bulk_concurrent", self.bulk_concurrent as u64),
            ("retry_backoff_max_hours", self.retry_backoff_max_hours),
            (
                "retry_attempts_per_cycle_max",
                u64::from(self.retry_attempts_per_cycle_max),
            ),
        ];
        for (name, value) in positive {
            if value == 0 {
                return Err(format!("acquisition.{name} must be positive"));
            }
        }
        if !(0.0..=0.5).contains(&self.jitter_fraction) {
            return Err("acquisition.jitter_fraction must be between 0 and 0.5".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn connect_timeout(&self) -> Duration {
        Duration::from_secs(self.connect_timeout_seconds)
    }

    #[must_use]
    pub fn total_timeout(&self, class: BodyClass) -> Duration {
        Duration::from_secs(match class {
            BodyClass::Small => self.small_total_timeout_seconds,
            BodyClass::Bulk => self
                .bulk_total_timeout_seconds
                .unwrap_or(BULK_TIMEOUT_DEFAULT_SECONDS),
        })
    }

    /// Most bytes accepted off the wire.
    #[must_use]
    pub fn compressed_max(&self, class: BodyClass) -> u64 {
        MIB.saturating_mul(match class {
            BodyClass::Small => self.small_compressed_max_mib,
            BodyClass::Bulk => self.bulk_compressed_max_mib,
        })
    }

    /// Most bytes written to the spool after content decoding.
    #[must_use]
    pub fn expanded_max(&self, class: BodyClass) -> u64 {
        MIB.saturating_mul(match class {
            BodyClass::Small => self.small_expanded_max_mib,
            BodyClass::Bulk => self.bulk_expanded_max_mib,
        })
    }

    #[must_use]
    pub fn backoff_max(&self) -> Duration {
        Duration::from_secs(self.retry_backoff_max_hours.saturating_mul(3600))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CredentialSpec {
    pub required: bool,
    /// Request header that carries the token, e.g. `Authorization`.
    pub header: String,
    /// Literal text placed before the token, e.g. `Bearer `.
    #[serde(default)]
    pub prefix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Discovery {
    pub kind: String,
    /// `owner/name`; the asset must live under this repository's releases.
    /// A `github_release_asset` only.
    #[serde(default)]
    pub repository: String,
    /// A `github_release_asset` only.
    #[serde(default)]
    pub asset_contains: String,
    pub asset_suffix: String,
    /// `<host>/<directory>/` the index writes before each file name, when
    /// that is not the index's own host and directory: GDELT's bucket read
    /// at `storage.googleapis.com/data.gdeltproject.org/` lists its files as
    /// `data.gdeltproject.org/`. The file is still requested beside the
    /// index. A `gdelt_lastupdate` only.
    #[serde(default)]
    pub listed_under: String,
}

pub const DISCOVERY_GITHUB_RELEASE_ASSET: &str = "github_release_asset";
/// GDELT's `lastupdate.txt`: the asset is the listed
/// `<YYYYMMDDHHMMSS><asset_suffix>` beside the index.
pub const DISCOVERY_GDELT_LASTUPDATE: &str = "gdelt_lastupdate";

/// Most `Link` `rel="next"` pages one poll follows after the first; with
/// the first page this stays under the spool's backlog of waiting bodies.
pub const NEXT_PAGES_MAX: u32 = 4;

/// A per-record endpoint the newsroom asks for by id
/// (`station_contracts::lookups`): `url` holds `{id}` once, in the path or
/// at the end of its last query value (`relatedTo=asn/{id}`), after fixed
/// plain parameters. Requests carry no credential
/// and follow no redirect; bodies are spooled under the owning source with
/// `adapter`. `spacing_seconds` is the least time between two requests to
/// it, for a provider that rate-limits per window (NVD: 5 in 30 s).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    pub url: String,
    pub allowed_origin: String,
    pub adapter: String,
    pub accept: Vec<String>,
    #[serde(default)]
    pub spacing_seconds: u64,
}

/// The lookup that fills a card with no CVE Program record, by CVE id
/// (`CveLookups::cve_ids`).
pub const LOOKUP_ADAPTER_CVE_RECORD: &str = "cve_record";
/// The enrichment lookups, asked for every card's CVE
/// (`CveLookups::enrich_ids`).
pub const LOOKUP_ADAPTERS_ENRICH: [&str; 2] = ["nvd", "osv"];
/// The enrichment lookup also asked for the records a card's CVE record
/// names in other databases (`CveLookups::osv_alias_ids`).
pub const LOOKUP_ADAPTER_OSV: &str = "osv";
/// The lookup of the countries IODA relates a network to, by AS number
/// (`NetworkLookups::asns`).
pub const LOOKUP_ADAPTER_NETWORK_COUNTRIES: &str = "ioda_entities";
/// Longest spacing a lookup may ask for.
const LOOKUP_SPACING_MAX: u64 = 60;

/// Longest query window: one week.
const TIME_WINDOW_MAX_SECONDS: u64 = 7 * 24 * 3600;

/// One registry entry. Fields the broker does not use (attribution, rights
/// notes) are ignored here; they belong to the newsroom.
#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub id: String,
    pub url: String,
    pub method: String,
    pub adapter: String,
    #[serde(default)]
    pub discovery: Option<Discovery>,
    pub poll_minutes: u64,
    pub role: String,
    #[serde(default)]
    pub credential: Option<CredentialSpec>,
    pub live_enabled: bool,
    pub allowed_origin: String,
    pub allowed_redirect_origins: Vec<String>,
    pub body_class: BodyClass,
    pub accept: Vec<String>,
    pub endpoint_status: String,
    /// A Statuspage provider's recent-incidents document, fetched after
    /// `url` in the same poll: it carries explicit resolutions that
    /// `summary.json` drops (02 "Statuspage").
    #[serde(default)]
    pub incidents_url: Option<String>,
    #[serde(default)]
    pub time_window: Option<TimeWindow>,
    #[serde(default)]
    pub lookup: Option<Lookup>,
    /// How many `Link` `rel="next"` pages a poll follows after the first
    /// (GitHub's cursor paging); 0 follows none.
    #[serde(default)]
    pub next_pages: u32,
}

/// Cursor key of a source's `incidents_url` endpoint. Not a source id: the
/// body is spooled and attributed under the owning source.
#[must_use]
pub fn incidents_cursor_key(source_id: &str) -> String {
    format!("{source_id}#incidents")
}

#[derive(Debug, Clone, Deserialize)]
pub struct Registry {
    pub version: String,
    pub sources: Vec<Source>,
}

fn is_token(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn is_media_type(s: &str) -> bool {
    let Some((kind, sub)) = s.split_once('/') else {
        return false;
    };
    let part = |p: &str| {
        !p.is_empty()
            && p.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.')
            })
    };
    s.len() <= 80 && part(kind) && part(sub)
}

/// A lookup's query: plain `name=value` pairs, the last ending in `{id}`
/// after an optional plain prefix (`relatedTo=asn/{id}`), so the id is
/// only ever a value and never adds a parameter.
fn lookup_query((_, query): (&str, &str)) -> bool {
    let plain = |s: &str| {
        s.len() <= 32
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/'))
    };
    let pairs: Vec<&str> = query.split('&').collect();
    pairs.iter().enumerate().all(|(i, pair)| {
        let Some((name, value)) = pair.split_once('=') else {
            return false;
        };
        let value = if i + 1 == pairs.len() {
            match value.strip_suffix("{id}") {
                Some(prefix) => prefix,
                None => return false,
            }
        } else {
            value
        };
        is_token(name, 32) && plain(value) && (i + 1 == pairs.len() || !value.is_empty())
    })
}

impl Source {
    /// Why the broker will not fetch this source even if it is enabled.
    #[must_use]
    pub fn blocked_reason(&self) -> Option<&'static str> {
        if self.method != "GET" {
            return Some("method is not GET");
        }
        if self.adapter == "unresolved" {
            return Some("no adapter");
        }
        match self.endpoint_status.as_str() {
            "verified" | "documented" => None,
            "needs_parameters" => Some("endpoint needs parameters"),
            "not_pollable" => Some("endpoint is not pollable"),
            _ => Some("endpoint unconfirmed"),
        }
    }

    /// The source as requested at `now`: with a `time_window`, its URL
    /// carries the window ending now; otherwise it is unchanged.
    #[must_use]
    pub fn at(&self, now: OffsetDateTime) -> Source {
        let Some(w) = &self.time_window else {
            return self.clone();
        };
        let separator = if self.url.contains('?') { '&' } else { '?' };
        Source {
            url: format!("{}{separator}{}", self.url, w.query(now)),
            ..self.clone()
        }
    }

    /// The same source pointed at its `incidents_url`.
    #[must_use]
    pub fn incidents_endpoint(&self) -> Option<Source> {
        let url = self.incidents_url.clone()?;
        Some(Source {
            url,
            incidents_url: None,
            ..self.clone()
        })
    }

    /// The source pointed at its lookup endpoint for `id`, which the
    /// caller has checked is a CVE id, a database id or an AS number: the lookup's origin, adapter and
    /// media types, without the source's credential, discovery or redirects.
    #[must_use]
    pub fn lookup_endpoint(&self, id: &str) -> Option<Source> {
        let l = self.lookup.as_ref()?;
        Some(Source {
            url: l.url.replace("{id}", id),
            adapter: l.adapter.clone(),
            discovery: None,
            credential: None,
            allowed_origin: l.allowed_origin.clone(),
            allowed_redirect_origins: Vec::new(),
            body_class: BodyClass::Small,
            accept: l.accept.clone(),
            incidents_url: None,
            time_window: None,
            lookup: None,
            // The lookup endpoint is what the registry documents for a
            // source whose own URL needs parameters (NVD, OSV).
            endpoint_status: "documented".into(),
            method: "GET".into(),
            ..self.clone()
        })
    }

    #[must_use]
    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.poll_minutes.saturating_mul(60))
    }

    #[must_use]
    pub fn redirect_allowed(&self, origin: &str) -> bool {
        self.allowed_redirect_origins.iter().any(|o| o == origin)
    }

    fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 80
            && self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !id_ok {
            return Err("id must be lowercase letters, digits and underscores".into());
        }
        let url = HttpsUrl::parse(&self.url).map_err(|e| format!("url: {e}"))?;
        let origin = HttpsUrl::parse_origin(&self.allowed_origin)
            .map_err(|e| format!("allowed_origin: {e}"))?;
        if origin != self.allowed_origin {
            return Err("allowed_origin is not in canonical form".into());
        }
        if url.origin() != origin {
            return Err("url is not on allowed_origin".into());
        }
        if let Some(extra) = &self.incidents_url {
            let parsed = HttpsUrl::parse(extra).map_err(|e| format!("incidents_url: {e}"))?;
            if parsed.origin() != origin {
                return Err("incidents_url is not on allowed_origin".into());
            }
            if self.adapter != "statuspage" {
                return Err("incidents_url is only defined for statuspage sources".into());
            }
        }
        for o in &self.allowed_redirect_origins {
            let parsed =
                HttpsUrl::parse_origin(o).map_err(|e| format!("allowed_redirect_origins: {e}"))?;
            if &parsed != o {
                return Err("allowed_redirect_origins entry is not in canonical form".into());
            }
        }
        if self.allowed_redirect_origins.len() > 8 {
            return Err("too many redirect origins".into());
        }
        if self.method != "GET" && self.method != "POST" {
            return Err("method must be GET or POST".into());
        }
        if !is_token(&self.adapter, 64) {
            return Err("adapter is not an identifier".into());
        }
        if self.poll_minutes == 0 {
            return Err("poll_minutes must be positive".into());
        }
        if self.role.len() > 80 || self.role.chars().any(char::is_control) {
            return Err("role must be short plain text".into());
        }
        if self.accept.is_empty()
            || self.accept.len() > 16
            || !self.accept.iter().all(|a| is_media_type(a))
        {
            return Err("accept must list 1 to 16 lowercase media types".into());
        }
        if let Some(c) = &self.credential {
            if !is_token(&c.header, 40) {
                return Err("credential.header is not a header name".into());
            }
            if c.prefix.len() > 16
                || !c
                    .prefix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b' ')
            {
                return Err("credential.prefix must be short plain text".into());
            }
        }
        if let Some(w) = &self.time_window {
            if !(60..=TIME_WINDOW_MAX_SECONDS).contains(&w.seconds()) {
                return Err("time_window.seconds must be between 60 and 604800".into());
            }
            let named = match w {
                TimeWindow::Unix {
                    start_param,
                    end_param,
                    ..
                } => is_token(start_param, 32) && is_token(end_param, 32),
                TimeWindow::Range { range_param, .. } => is_token(range_param, 32),
            };
            if !named {
                return Err("time_window parameters are not plain names".into());
            }
            if self.method != "GET" || self.discovery.is_some() || self.incidents_url.is_some() {
                return Err("time_window is only defined for a plain GET source".into());
            }
        }
        if self.next_pages > NEXT_PAGES_MAX {
            return Err(format!("next_pages must be at most {NEXT_PAGES_MAX}"));
        }
        if self.next_pages > 0
            && (self.method != "GET" || self.discovery.is_some() || self.incidents_url.is_some())
        {
            return Err("next_pages is only defined for a plain GET source".into());
        }
        if let Some(l) = &self.lookup {
            let origin = HttpsUrl::parse_origin(&l.allowed_origin)
                .map_err(|e| format!("lookup.allowed_origin: {e}"))?;
            let sample = HttpsUrl::parse(&l.url.replace("{id}", "CVE-2026-0001"))
                .map_err(|e| format!("lookup.url: {e}"))?;
            if origin != l.allowed_origin || sample.origin() != origin {
                return Err("lookup.url is not on its canonical allowed_origin".into());
            }
            if l.url.matches("{id}").count() != 1 || !l.url.split_once('?').is_none_or(lookup_query)
            {
                return Err(
                    "lookup.url must hold {id} once, in its path or at the end of its last query value"
                        .into(),
                );
            }
            let known = l.adapter == LOOKUP_ADAPTER_CVE_RECORD
                || l.adapter == LOOKUP_ADAPTER_NETWORK_COUNTRIES
                || LOOKUP_ADAPTERS_ENRICH.contains(&l.adapter.as_str());
            if !known || l.accept.is_empty() || !l.accept.iter().all(|a| is_media_type(a)) {
                return Err("lookup must name a lookup adapter and media types".into());
            }
            if l.spacing_seconds > LOOKUP_SPACING_MAX {
                return Err("lookup.spacing_seconds must be at most 60".into());
            }
        }
        if let Some(d) = &self.discovery {
            let piece = |s: &str| {
                !s.is_empty()
                    && s.len() <= 64
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            };
            let fields_ok = match d.kind.as_str() {
                DISCOVERY_GITHUB_RELEASE_ASSET => {
                    d.listed_under.is_empty()
                        && d.repository.split('/').count() == 2
                        && d.repository
                            .split('/')
                            .all(|p| is_token(&p.replace('.', "-"), 100))
                        && piece(&d.asset_contains)
                }
                DISCOVERY_GDELT_LASTUPDATE => {
                    d.repository.is_empty()
                        && d.asset_contains.is_empty()
                        && (d.listed_under.is_empty()
                            || (d.listed_under.ends_with('/')
                                && d.listed_under.split('/').all(|p| p.is_empty() || piece(p))))
                }
                _ => return Err("discovery.kind is not supported".into()),
            };
            if !fields_ok || !piece(&d.asset_suffix) {
                return Err("discovery fields are not plain names".into());
            }
        }
        Ok(())
    }
}

impl Registry {
    pub fn load(config_dir: &Path) -> Result<Self, String> {
        let path = config_dir.join(REGISTRY_PATH);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let registry: Registry = serde_json::from_str(text).map_err(|e| e.to_string())?;
        registry.validate()?;
        Ok(registry)
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for s in &self.sources {
            s.validate()
                .map_err(|e| format!("source '{}': {e}", s.id.escape_debug()))?;
            if !seen.insert(s.id.as_str()) {
                return Err(format!("duplicate source id '{}'", s.id));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }
}
