//! Offline typed parsers: raw response bytes plus an acquisition receipt in,
//! bounded [`Observation`]s out. Nothing in this crate opens a socket, follows
//! a link or interprets feed content as anything other than data.
//!
//! Every adapter is all-or-nothing: a body either yields its complete set of
//! observations or a [`ParseError`], never a partial batch.

// Untrusted input: a panic here is a remote crash (06 "Input and availability").
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod adapters;
pub mod canonical;
pub mod error;
pub mod limits;
pub mod receipt;
pub mod record;
pub mod retention;
pub mod sanitize;
pub mod spool;
pub mod timefmt;

use std::fs::File;
use std::io::Read;
use std::path::Path;

use station_contracts::extension::{EXTENSION_VERSION, Extension, Facts};
use station_contracts::observation::{self, OBSERVATION_SCHEMA_VERSION, Observation, Payload};

pub use error::ParseError;
pub use limits::Limits;
pub use receipt::Receipt;

/// One spool line: an observation, a sidecar for the observation
/// emitted just before it, or the countries a network lookup answered.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
#[expect(
    clippy::large_enum_variant,
    reason = "each output is handed to the sink and dropped at once; observations, the larger variant, outnumber sidecars"
)]
pub enum Output {
    Observation(Observation),
    Extension(Extension),
    NetworkCountries(station_contracts::lookups::NetworkCountries),
}

impl From<Observation> for Output {
    fn from(o: Observation) -> Self {
        Output::Observation(o)
    }
}

impl Output {
    /// A sidecar carrying `facts` for `o`.
    #[must_use]
    pub fn sidecar(o: &Observation, facts: Facts) -> Self {
        Output::Extension(Extension {
            extension_version: EXTENSION_VERSION,
            source_id: o.source_id.clone(),
            record_id: o.record_id.clone(),
            digest: o.digest.clone(),
            facts,
        })
    }
}

/// Where an adapter delivers each finished observation and sidecar.
pub type Sink<'a> = dyn FnMut(Output) -> Result<(), ParseError> + 'a;

/// Adapter names this crate implements. Anything else is rejected with a
/// reason; the registry uses `unresolved` for sources with no parser yet.
pub const ADAPTERS: &[&str] = &[
    "kev_json",
    "epss_csv",
    "statuspage",
    "status_feed",
    "gcp_incidents",
    "syndication",
    "github_advisory",
    "radar_outages",
    "ioda",
    "ioda_entities",
    "gdelt",
    "gdelt_gkg",
    "cve_release",
    "cve_record",
    "nvd",
    "osv",
];

/// Recorded with every receipt the parser handles (02 "Polling and persistence").
pub const PARSER_VERSION: &str = concat!("station-parsers/", env!("CARGO_PKG_VERSION"));

pub const RECORD_ID_MAX: usize = 256;
pub const REVISION_MAX: usize = 128;
pub const SOURCE_ID_MAX: usize = 80;

/// An observation before the envelope fields the receipt supplies.
pub struct Draft {
    pub record_id: String,
    pub revision: String,
    pub event_at: Option<String>,
    pub published_at: Option<String>,
    pub observed_at: Option<String>,
    pub effective_date: Option<String>,
    pub payload: Payload,
}

impl Draft {
    pub fn new(
        record_id: impl Into<String>,
        revision: impl Into<String>,
        payload: Payload,
    ) -> Self {
        Draft {
            record_id: record_id.into(),
            revision: revision.into(),
            event_at: None,
            published_at: None,
            observed_at: None,
            effective_date: None,
            payload,
        }
    }

    /// Seal the draft: compute the content id, then check the observation
    /// against the contract, so nothing outside it leaves the parser.
    pub fn finish(self, receipt: &Receipt) -> Result<Observation, ParseError> {
        if self.record_id.is_empty() || self.record_id.len() > RECORD_ID_MAX {
            return Err(ParseError::new(
                "invalid_field",
                "record id empty or longer than 256 bytes",
            ));
        }
        if self.revision.len() > REVISION_MAX {
            return Err(ParseError::new(
                "invalid_field",
                "revision longer than 128 bytes",
            ));
        }
        let mut obs = Observation {
            schema_version: OBSERVATION_SCHEMA_VERSION,
            source_id: receipt.source_id.clone(),
            record_id: self.record_id,
            revision: self.revision,
            received_at: receipt.retrieved_at.clone(),
            event_at: self.event_at,
            published_at: self.published_at,
            observed_at: self.observed_at,
            effective_date: self.effective_date,
            digest: String::new(),
            payload: self.payload,
        };
        obs.digest = canonical::content_digest(&obs).map_err(|e| {
            ParseError::new("invalid_field", format!("record not serialisable: {e}"))
        })?;
        observation::validate(&obs).map_err(|e| ParseError::new("invalid_field", e.0))?;
        Ok(obs)
    }
}

/// Parse an in-memory body. `cve_release` works on archives and is only
/// reachable through [`parse_file`].
pub fn parse_into(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    receipt.validate()?;
    if body.len() as u64 > limits.small_body_max_bytes {
        return Err(ParseError::new(
            "too_large",
            "body exceeds the small-response budget",
        ));
    }
    match receipt.adapter.as_str() {
        "kev_json" => adapters::kev::parse(body, receipt, limits, sink),
        "epss_csv" => adapters::epss::parse(body, receipt, limits, sink),
        "statuspage" => adapters::statuspage::parse(body, receipt, limits, sink),
        "status_feed" => adapters::status_feed::parse(body, receipt, limits, sink),
        "gcp_incidents" => adapters::gcp::parse(body, receipt, limits, sink),
        "syndication" => adapters::syndication::parse(body, receipt, limits, sink),
        "github_advisory" => adapters::github_advisory::parse(body, receipt, limits, sink),
        "radar_outages" => adapters::radar::parse(body, receipt, limits, sink),
        "ioda" => adapters::ioda::parse(body, receipt, limits, sink),
        "ioda_entities" => adapters::ioda_entities::parse(body, receipt, sink),
        "gdelt" => adapters::gdelt::parse(body, receipt, limits, sink),
        "gdelt_gkg" => adapters::gdelt_gkg::parse(body, receipt, limits, sink),
        "cve_record" => adapters::cve_release::parse_record(body, receipt, sink),
        "nvd" => adapters::nvd::parse(body, receipt, limits, sink),
        "osv" => adapters::osv::parse(body, receipt, sink),
        "cve_release" => {
            adapters::cve_release::parse(std::io::Cursor::new(body), receipt, limits, sink)
        }
        other => Err(unsupported(other)),
    }
}

/// Parse an in-memory body into its observations, dropping sidecars;
/// nothing is returned on error.
pub fn parse_bytes(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
) -> Result<Vec<Observation>, ParseError> {
    Ok(parse_outputs(body, receipt, limits)?
        .into_iter()
        .filter_map(|o| match o {
            Output::Observation(o) => Some(o),
            Output::Extension(_) | Output::NetworkCountries(_) => None,
        })
        .collect())
}

/// Parse an in-memory body into every spool line, in order.
pub fn parse_outputs(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
) -> Result<Vec<Output>, ParseError> {
    let mut out = Vec::new();
    parse_into(body, receipt, limits, &mut |o| {
        out.push(o);
        Ok(())
    })?;
    Ok(out)
}

/// Parse a spooled body file, opened through [`station_contracts::spool_file`].
pub fn parse_file(
    path: &Path,
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let file = station_contracts::spool_file::open(path)
        .map_err(|e| ParseError::new("io", format!("open body: {e}")))?;
    parse_open_file(file, path, receipt, limits, sink)
}

/// Parse a body file already opened by the caller; `path` names where the
/// archive adapter puts its scratch file. Small adapters read it whole
/// (bounded); the archive adapter streams from the file.
pub(crate) fn parse_open_file(
    file: File,
    path: &Path,
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    receipt.validate()?;
    let len = file
        .metadata()
        .map_err(|e| ParseError::new("io", format!("stat body: {e}")))?
        .len();
    if receipt.adapter == "cve_release" {
        if len > limits.bulk_body_max_bytes {
            return Err(ParseError::new(
                "too_large",
                "archive exceeds the bulk-response budget",
            ));
        }
        // The baseline's inner archive is unpacked beside the body; spool
        // readers ignore names ending `.tmp`.
        let mut scratch = path.as_os_str().to_owned();
        scratch.push(".baseline.tmp");
        return adapters::cve_release::parse_archive(
            std::io::BufReader::new(file),
            receipt,
            limits,
            Some(Path::new(&scratch)),
            sink,
        );
    }
    if !ADAPTERS.contains(&receipt.adapter.as_str()) {
        return Err(unsupported(&receipt.adapter));
    }
    if len > limits.small_body_max_bytes {
        return Err(ParseError::new(
            "too_large",
            "body exceeds the small-response budget",
        ));
    }
    let capacity = usize::try_from(len)
        .map_err(|_| ParseError::new("too_large", "body does not fit in memory"))?;
    let mut body = Vec::with_capacity(capacity);
    file.take(limits.small_body_max_bytes + 1)
        .read_to_end(&mut body)
        .map_err(|e| ParseError::new("io", format!("read body: {e}")))?;
    parse_into(&body, receipt, limits, sink)
}

fn unsupported(adapter: &str) -> ParseError {
    let shown = sanitize::clean_lossy(adapter, 64);
    ParseError::new(
        "unsupported_adapter",
        format!("no parser for adapter '{shown}'"),
    )
}
