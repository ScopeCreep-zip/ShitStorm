//! The limits of `intelligence/observation.schema.json` v2 that the Rust
//! types cannot express (string lengths in characters, patterns, formats,
//! array bounds), plus the semantic checks the schema cannot: windows that
//! end after they start, counts within their denominator, finite numbers,
//! and a digest that matches the content. Parsers check what they emit and
//! the newsroom checks what it ingests, with the same function.

use std::fmt;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{Affected, OBSERVATION_SCHEMA_VERSION, Observation, Payload, content_digest};

/// Why an observation does not satisfy the contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationError(pub String);

impl fmt::Display for ObservationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ObservationError {}

type Check = Result<(), ObservationError>;

fn fail(msg: impl Into<String>) -> ObservationError {
    ObservationError(msg.into())
}

/// Largest integer JSON Schema consumers can hold exactly (2^53 - 1).
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

fn text(field: &str, s: &str, max: usize) -> Check {
    let n = s.chars().count();
    if n == 0 || n > max {
        return Err(fail(format!("{field} must be 1 to {max} characters")));
    }
    Ok(())
}

fn opt_text(field: &str, s: Option<&str>, max: usize) -> Check {
    s.map_or(Ok(()), |s| text(field, s, max))
}

fn date_time(field: &str, s: &str) -> Result<OffsetDateTime, ObservationError> {
    OffsetDateTime::parse(s, &Rfc3339).map_err(|_| fail(format!("{field} is not RFC 3339")))
}

fn opt_date_time(field: &str, s: Option<&str>) -> Check {
    s.map_or(Ok(()), |s| date_time(field, s).map(|_| ()))
}

/// `YYYY-MM-DD`, a real calendar date.
#[must_use]
pub fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !digits {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        text[..4].parse::<i32>(),
        text[5..7].parse::<u8>(),
        text[8..].parse::<u8>(),
    ) else {
        return false;
    };
    time::Month::try_from(month)
        .is_ok_and(|month| time::Date::from_calendar_date(year, month, day).is_ok())
}

fn date(field: &str, s: &str) -> Check {
    if is_date(s) {
        Ok(())
    } else {
        Err(fail(format!("{field} is not YYYY-MM-DD")))
    }
}

/// `^CVE-[0-9]{4}-[0-9]{4,19}$`
#[must_use]
pub fn is_cve(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("CVE-") else {
        return false;
    };
    let Some((year, seq)) = rest.split_once('-') else {
        return false;
    };
    year.len() == 4
        && (4..=19).contains(&seq.len())
        && year.bytes().chain(seq.bytes()).all(|b| b.is_ascii_digit())
}

fn cves(field: &str, list: &[String]) -> Check {
    if list.len() > 128 {
        return Err(fail(format!("{field} holds more than 128 ids")));
    }
    match list.iter().find(|c| !is_cve(c)) {
        Some(_) => Err(fail(format!("{field} holds a malformed CVE id"))),
        None => Ok(()),
    }
}

fn url(field: &str, s: Option<&str>) -> Check {
    match s {
        Some(u) if !u.starts_with("https://") || u.chars().count() > 2048 => Err(fail(format!(
            "{field} is not an https URL of at most 2048 characters"
        ))),
        _ => Ok(()),
    }
}

fn bounded<T>(field: &str, list: &[T], max: usize) -> Check {
    if list.len() > max {
        return Err(fail(format!("{field} holds more than {max} entries")));
    }
    Ok(())
}

fn affected(list: &[Affected]) -> Check {
    bounded("affected", list, 256)?;
    for a in list {
        opt_text("affected.ecosystem", a.ecosystem.as_deref(), 80)?;
        opt_text("affected.vendor", a.vendor.as_deref(), 200)?;
        text("affected.product", &a.product, 256)?;
        opt_text("affected.version_text", a.version_text.as_deref(), 512)?;
        opt_text("affected.fixed_version", a.fixed_version.as_deref(), 256)?;
    }
    Ok(())
}

fn window(field: &str, start: &str, end: &str) -> Check {
    if date_time(field, start)? >= date_time(field, end)? {
        return Err(fail(format!("{field} window ends before it starts")));
    }
    Ok(())
}

fn unit_interval(field: &str, v: f64) -> Check {
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        Ok(())
    } else {
        Err(fail(format!("{field} is outside 0..=1")))
    }
}

fn payload(p: &Payload) -> Check {
    match p {
        Payload::Kev(k) => {
            cves("cve", std::slice::from_ref(&k.cve))?;
            text("catalog_version", &k.catalog_version, 80)?;
            date("date_added", &k.date_added)?;
            text("vendor", &k.vendor, 200)?;
            text("product", &k.product, 256)?;
            text("name", &k.name, 512)?;
            text("required_action", &k.required_action, 1000)?;
            k.due_date
                .as_deref()
                .map_or(Ok(()), |d| date("due_date", d))
        }
        Payload::Epss(e) => {
            cves("cve", std::slice::from_ref(&e.cve))?;
            unit_interval("probability", e.probability)?;
            unit_interval("percentile", e.percentile)?;
            date("score_date", &e.score_date)?;
            text("model_version", &e.model_version, 80)
        }
        Payload::Vulnerability(v) => {
            text("id", &v.id, 128)?;
            cves("aliases", &v.aliases)?;
            opt_text("description", v.description.as_deref(), 4096)?;
            affected(&v.affected)?;
            bounded("severity", &v.severity, 16)?;
            for s in &v.severity {
                text("severity.system", &s.system, 32)?;
                if !(s.score.is_finite() && (0.0..=10.0).contains(&s.score)) {
                    return Err(fail("severity.score is outside 0..=10"));
                }
                opt_text("severity.vector", s.vector.as_deref(), 512)?;
                text("severity.assessor", &s.assessor, 128)?;
            }
            bounded("references", &v.references, 32)?;
            v.references
                .iter()
                .try_for_each(|r| url("references", Some(r)))
        }
        Payload::Vendor(v) => {
            text("advisory_id", &v.advisory_id, 128)?;
            text("title", &v.title, 512)?;
            affected(&v.affected)?;
            cves("cves", &v.cves)?;
            opt_text("guidance", v.guidance.as_deref(), 1000)?;
            url("url", v.url.as_deref())
        }
        Payload::Outage(o) => {
            text("incident_id", &o.incident_id, 128)?;
            text("provider", &o.provider, 128)?;
            text("title", &o.title, 512)?;
            bounded("components", &o.components, 128)?;
            o.components
                .iter()
                .try_for_each(|c| text("components", c, 256))?;
            bounded("region_ids", &o.region_ids, 128)?;
            o.region_ids
                .iter()
                .try_for_each(|r| text("region_ids", r, 80))?;
            opt_text("observed_impact", o.observed_impact.as_deref(), 1000)?;
            opt_text("cause", o.cause.as_deref(), 1000)?;
            url("url", o.url.as_deref())?;
            date_time("update_at", &o.update_at).map(|_| ())
        }
        Payload::Traffic(t) => {
            text("region_id", &t.region_id, 80)?;
            text("signal", &t.signal, 128)?;
            text("unit", &t.unit, 80)?;
            window("traffic", &t.start, &t.end)?;
            if t.value.is_some_and(|v| !v.is_finite()) {
                return Err(fail("traffic value is not finite"));
            }
            opt_text("model", t.model.as_deref(), 80)
        }
        Payload::Advisory(a) => {
            text("advisory_id", &a.advisory_id, 128)?;
            text("title", &a.title, 512)?;
            cves("cves", &a.cves)?;
            opt_text("excerpt", a.excerpt.as_deref(), 4096)?;
            url("url", a.url.as_deref())?;
            opt_text("guidance", a.guidance.as_deref(), 1000)
        }
        Payload::News(n) => {
            text("native_id", &n.native_id, 256)?;
            text("title", &n.title, 512)?;
            opt_text("excerpt", n.excerpt.as_deref(), 4096)?;
            url("url", n.url.as_deref())?;
            cves("cves", &n.cves)
        }
        Payload::Media(m) => {
            text("query_id", &m.query_id, 80)?;
            window("media", &m.start, &m.end)?;
            if m.total > MAX_SAFE_INTEGER || m.matched > m.total {
                return Err(fail("media matched exceeds total"));
            }
            text("index", &m.index, 80)
        }
        Payload::Dependency(d) => {
            text("parent", &d.parent, 512)?;
            text("child", &d.child, 512)?;
            date_time("as_of", &d.as_of).map(|_| ())
        }
    }
}

/// Check `obs` against the contract, its digest included.
///
/// # Errors
/// The first limit or semantic rule the observation breaks.
pub fn validate(obs: &Observation) -> Check {
    if obs.schema_version != OBSERVATION_SCHEMA_VERSION {
        return Err(fail(format!(
            "unsupported schema_version {}",
            obs.schema_version
        )));
    }
    text("source_id", &obs.source_id, 80)?;
    text("record_id", &obs.record_id, 256)?;
    if obs.revision.chars().count() > 128 {
        return Err(fail("revision is longer than 128 characters"));
    }
    if [&obs.source_id, &obs.record_id, &obs.revision]
        .iter()
        .any(|s| s.chars().any(char::is_control))
    {
        return Err(fail("identifier has control characters"));
    }
    date_time("received_at", &obs.received_at)?;
    opt_date_time("event_at", obs.event_at.as_deref())?;
    opt_date_time("published_at", obs.published_at.as_deref())?;
    opt_date_time("observed_at", obs.observed_at.as_deref())?;
    obs.effective_date
        .as_deref()
        .map_or(Ok(()), |d| date("effective_date", d))?;
    payload(&obs.payload)?;
    let expected =
        content_digest(obs).map_err(|e| fail(format!("record does not serialize: {e}")))?;
    if obs.digest != expected {
        return Err(fail("digest does not match the record content"));
    }
    Ok(())
}
