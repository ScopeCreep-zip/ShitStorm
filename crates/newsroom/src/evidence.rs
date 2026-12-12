//! Per-kind evidence qualification (v0.21 `intelligence/evidence-rules.json`
//! `structured_rules`; the design's `newsroom_reference.qualifies`). An
//! observation is current evidence only inside `[known, t + fresh_hours)`,
//! where `t` is its dated time and `known` the later of `t` and its
//! receipt. An undated observation never qualifies: it is discovery only.
//! Future-dated or not-yet-received evidence is inadmissible.

use std::collections::BTreeMap;

use serde::Deserialize;
use station_contracts::observation::{Observation, Payload};

use crate::error::Result;
use crate::timeutil::parse_rfc3339;

pub const EVIDENCE_RULES_PATH: &str = "intelligence/evidence-rules.json";
pub const SHIPPED_EVIDENCE_RULES: &str = include_str!("../../../intelligence/evidence-rules.json");

/// The reference's window for kinds whose rule states none.
const DEFAULT_FRESH_HOURS: i64 = 24;
const HOUR: i64 = 3600;

#[derive(Debug, Clone, Deserialize)]
struct Rule {
    #[serde(default)]
    sources: Option<Vec<String>>,
    #[serde(default)]
    fresh_hours: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
struct RulesFile {
    structured_rules: BTreeMap<String, Rule>,
}

#[derive(Debug, Clone)]
pub struct EvidenceRules {
    rules: BTreeMap<String, Rule>,
}

/// When qualified evidence became known and when it stops being current.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Qualified {
    /// The evidence's own dated time.
    pub dated_at: i64,
    pub known_at: i64,
    pub valid_until: i64,
}

impl EvidenceRules {
    pub fn from_json(text: &str) -> Result<Self> {
        let file: RulesFile = serde_json::from_str(text)?;
        Ok(Self {
            rules: file.structured_rules,
        })
    }

    /// The freshness window of `kind`, in seconds.
    pub fn fresh_for(&self, kind: &str) -> i64 {
        self.rules
            .get(kind)
            .and_then(|r| r.fresh_hours)
            .unwrap_or(DEFAULT_FRESH_HOURS)
            * HOUR
    }

    /// Whether `o` is current evidence at `as_of`, and its interval.
    ///
    /// An outage's dated time is the provider's latest statement
    /// (`update_at`), not the incident's opening. Its window runs from the
    /// later of that statement and `received_unix`, the last provider
    /// document that still listed it: a status page lists an incident
    /// while the provider holds it open, so each fetch that lists it is a
    /// current statement, and providers often leave an open incident
    /// unedited for hours (docs/08 "Provider incidents"). The reference's
    /// `published_at or observed_at` would expire every incident an hour
    /// after it opened.
    pub fn qualifies(&self, o: &Observation, received_unix: i64, as_of: i64) -> Option<Qualified> {
        let kind = o.payload.kind();
        let rule = self.rules.get(kind);
        if let Some(sources) = rule.and_then(|r| r.sources.as_ref())
            && !sources.contains(&o.source_id)
        {
            return None;
        }
        let dated = match &o.payload {
            Payload::Outage(s) => Some(s.update_at.as_str()),
            _ => o.published_at.as_deref().or(o.observed_at.as_deref()),
        };
        let t = parse_rfc3339(dated?)?;
        if received_unix > as_of || t > as_of {
            return None;
        }
        let known_at = t.max(received_unix);
        let valid_until = match &o.payload {
            Payload::Outage(_) => known_at,
            _ => t,
        } + self.fresh_for(kind);
        (known_at <= as_of && as_of < valid_until).then_some(Qualified {
            dated_at: t,
            known_at,
            valid_until,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules() -> EvidenceRules {
        EvidenceRules::from_json(SHIPPED_EVIDENCE_RULES).unwrap()
    }

    fn news(published: Option<&str>) -> Observation {
        serde_json::from_value(json!({
            "schema_version": 2, "source_id": "bleeping", "record_id": "n1",
            "revision": "1", "kind": "news", "received_at": "2026-12-09T00:00:00Z",
            "event_at": null, "published_at": published, "observed_at": null,
            "effective_date": null, "digest": "d",
            "payload": {"native_id": "n1", "title": "t", "excerpt": "", "url": null,
                        "cves": [], "content_class": "unknown"}
        }))
        .unwrap()
    }

    #[test]
    fn news_is_current_for_a_day_and_undated_news_never() {
        let r = rules();
        let at = |s: &str| parse_rfc3339(s).unwrap();
        let o = news(Some("2026-12-09T00:00:00Z"));
        let received = at("2026-12-09T00:00:00Z");
        assert!(
            r.qualifies(&o, received, at("2026-12-09T23:59:59Z"))
                .is_some()
        );
        assert!(
            r.qualifies(&o, received, at("2026-12-10T00:00:00Z"))
                .is_none()
        );
        // Future evidence is inadmissible.
        assert!(
            r.qualifies(&o, received, at("2026-12-08T23:00:00Z"))
                .is_none()
        );
        assert!(
            r.qualifies(&news(None), received, at("2026-12-09T01:00:00Z"))
                .is_none()
        );
    }

    #[test]
    fn outage_evidence_lasts_one_hour_from_the_last_listing() {
        let r = rules();
        let at = |s: &str| parse_rfc3339(s).unwrap();
        let o: Observation = serde_json::from_value(json!({
            "schema_version": 2, "source_id": "cloudflare_status", "record_id": "i1",
            "revision": "1", "kind": "outage", "received_at": "2026-12-10T04:00:00Z",
            "event_at": "2026-11-10T01:53:58Z", "published_at": "2026-11-10T01:53:58Z",
            "observed_at": "2026-11-11T05:05:06Z", "effective_date": null, "digest": "d",
            "payload": {"incident_id": "i1", "provider": "Cloudflare", "title": "t",
                        "state": "identified", "components": [], "region_ids": [],
                        "observed_impact": null, "cause": null, "url": null,
                        "update_at": "2026-11-11T05:05:06Z"}
        }))
        .unwrap();
        // Listed an hour ago or less: current, however old the statement
        // (the newsroom retires a still-listed incident silent for 72
        // hours, rules::STALE_OPEN_INCIDENT).
        let listed = at("2026-11-11T05:10:00Z");
        assert!(
            r.qualifies(&o, listed, at("2026-11-11T06:09:59Z"))
                .is_some()
        );
        assert!(
            r.qualifies(&o, listed, at("2026-11-11T06:10:00Z"))
                .is_none()
        );
        let month_later = at("2026-12-10T04:00:00Z");
        assert_eq!(
            r.qualifies(&o, month_later, at("2026-12-10T04:52:54Z"))
                .map(|q| q.dated_at),
            Some(at("2026-11-11T05:05:06Z"))
        );
        // Not yet listed when the statement was made: inadmissible.
        assert!(
            r.qualifies(&o, listed, at("2026-11-11T05:00:00Z"))
                .is_none()
        );
    }

    /// The station's outage list adds the registry's other official status
    /// pages (docs/08 C13); a measurement source is still not one.
    #[test]
    fn every_official_status_page_qualifies_and_a_measurement_does_not() {
        let r = rules();
        let at = |s: &str| parse_rfc3339(s).unwrap();
        let from = |source: &str| -> Observation {
            serde_json::from_value(json!({
                "schema_version": 2, "source_id": source, "record_id": "i1",
                "revision": "1", "kind": "outage", "received_at": "2026-12-10T05:01:00Z",
                "event_at": null, "published_at": null,
                "observed_at": "2026-12-10T05:00:00Z", "effective_date": null, "digest": "d",
                "payload": {"incident_id": "i1", "provider": source, "title": "t",
                            "state": "investigating", "components": [], "region_ids": [],
                            "observed_impact": null, "cause": null, "url": null,
                            "update_at": "2026-12-10T05:00:00Z"}
            }))
            .unwrap()
        };
        let (received, now) = (at("2026-12-10T05:01:00Z"), at("2026-12-10T05:30:00Z"));
        for source in [
            "cloudflare_status",
            "azure",
            "okta",
            "stripe",
            "fastly",
            "anthropic_status",
        ] {
            assert!(
                r.qualifies(&from(source), received, now).is_some(),
                "{source}"
            );
        }
        assert!(r.qualifies(&from("ioda"), received, now).is_none());
    }
}
