//! Fixtures shared by the conformance test files.

use std::fs;
use std::path::Path;

use station_contracts::observation::*;
use station_contracts::publication::{Scope, ScopeAssessment};
use station_newsroom::Config;
use station_newsroom::derive::{Derived, Snapshot, derive};
use station_newsroom::store::{Prior, StoredObservation};
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_day, format_rfc3339, parse_rfc3339};
use station_newsroom::util::sha256_hex;

pub fn now() -> i64 {
    parse_rfc3339("2026-12-09T12:00:00Z").unwrap()
}

pub fn day(unix: i64) -> String {
    format_day(unix.div_euclid(DAY))
}

/// (id, role, display name, publisher group)
pub const SOURCES: &[(&str, &str, &str, &str)] = &[
    ("kev", "exploitation evidence", "CISA", "cisa"),
    ("epss", "probability", "FIRST EPSS", "epss"),
    ("cve", "vulnerability identity", "CVE Program", "cve"),
    ("nvd", "severity enrichment", "NIST NVD", "nvd"),
    ("msrc", "advisory discovery", "Microsoft MSRC", "microsoft"),
    ("vendor_b", "advisory discovery", "Vendor B", "vendor_b"),
    ("cisa", "advisory discovery", "CISA", "cisa"),
    (
        "cloudflare_status",
        "service impact",
        "Cloudflare",
        "cloudflare",
    ),
    ("github_status", "service impact", "GitHub", "github"),
];

pub fn config(live: &[&str]) -> Config {
    let sources: Vec<_> = SOURCES
        .iter()
        .map(|(id, role, name, group)| {
            serde_json::json!({
                "id": id, "role": role, "poll_minutes": 30,
                "live_enabled": live.contains(id),
                "attribution": {"display_name": name, "spoken_name": name, "publisher_group": group}
            })
        })
        .collect();
    let registry = serde_json::json!({"version": "test", "sources": sources}).to_string();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |rel: &str| fs::read_to_string(root.join(rel)).unwrap();
    Config::from_json(
        &registry,
        &read("intelligence/impact-policy.json"),
        &read("intelligence/provenance-policy.json"),
        &read("config/runtime-profile.json"),
    )
    .unwrap()
}

pub fn obs(source: &str, record: &str, received: i64, payload: Payload) -> Observation {
    Observation {
        schema_version: OBSERVATION_SCHEMA_VERSION,
        source_id: source.into(),
        record_id: record.into(),
        revision: "1".into(),
        received_at: format_rfc3339(received),
        event_at: None,
        published_at: None,
        observed_at: None,
        effective_date: None,
        digest: sha256_hex(&serde_json::to_vec(&payload).unwrap()),
        payload,
    }
}

pub fn kev(cve: &str, added: i64, received: i64, ransomware: Option<bool>) -> Observation {
    obs(
        "kev",
        cve,
        received,
        Payload::Kev(Kev {
            cve_id: cve.into(),
            vendor_project: "Acme".into(),
            product: "Thing".into(),
            vulnerability_name: "Acme flaw".into(),
            date_added: day(added),
            due_date: Some(day(added + 21 * DAY)),
            required_action: "Apply updates".into(),
            known_ransomware_use: ransomware,
        }),
    )
}

pub fn incident(source: &str, id: &str, status: IncidentStatus, received: i64) -> Observation {
    obs(
        source,
        id,
        received,
        Payload::ServiceStatus(ServiceStatus {
            component_ids: Vec::new(),
            updates: Vec::new(),
            incident_id: id.into(),
            name: "API errors".into(),
            status,
            impact: IncidentImpact::Major,
            components: vec!["API".into()],
            started_at: Some(format_rfc3339(received - HOUR)),
            updated_at: Some(format_rfc3339(received - MINUTE)),
            resolved_at: None,
        }),
    )
}

pub fn epss(cve: &str, p: f64, date: i64) -> Observation {
    obs(
        "epss",
        cve,
        date + HOUR,
        Payload::Epss(Epss {
            cve_id: cve.into(),
            probability: p,
            percentile: 0.5,
            score_date: day(date),
            model_version: "v4".into(),
        }),
    )
}

pub fn published(mut o: Observation, at: i64) -> Observation {
    o.published_at = Some(format_rfc3339(at));
    o
}

pub fn record(source: &str, cve: &str, score: f64, at: i64) -> Observation {
    published(
        obs(
            source,
            cve,
            at + MINUTE,
            Payload::Vulnerability(Vulnerability {
                state: RecordState::Published,
                cve_id: cve.into(),
                title: Some("Example flaw".into()),
                cvss: Some(Cvss {
                    version: "3.1".into(),
                    base_score: score,
                    vector: "AV:N".into(),
                    issuer: source.into(),
                }),
                ssvc: None,
                affected: vec![AffectedProduct {
                    vendor: "Acme".into(),
                    product: "Thing".into(),
                }],
            }),
        ),
        at,
    )
}

pub fn fix(source: &str, cve: &str, remediation: Remediation, at: i64) -> Observation {
    published(
        obs(
            source,
            &format!("{source}-ADV"),
            at,
            Payload::Vendor(VendorFix {
                withdrawn: false,
                vendor: "Acme".into(),
                product: "Thing".into(),
                advisory_id: format!("{source}-ADV"),
                cve_ids: vec![cve.into()],
                fixed_version: (remediation == Remediation::VendorFix).then(|| "1.2.3".into()),
                remediation,
            }),
        ),
        at,
    )
}

pub fn snapshot(observations: &[Observation], as_of: i64) -> Snapshot {
    let rows = observations
        .iter()
        .zip(1..)
        .map(|(o, id)| {
            let received = parse_rfc3339(&o.received_at).unwrap();
            StoredObservation {
                id,
                first_received: received,
                last_received: received,
                superseded: false,
                obs: o.clone(),
            }
        })
        .collect();
    Snapshot::new(rows, as_of)
}

pub fn derive_from(cfg: &Config, observations: &[Observation], as_of: i64) -> Derived {
    derive(cfg, &snapshot(observations, as_of), &Prior::default())
}

pub fn assessment(d: &Derived, scope: Scope) -> &ScopeAssessment {
    d.views
        .conditions
        .iter()
        .find(|a| a.scope == scope)
        .unwrap()
}
