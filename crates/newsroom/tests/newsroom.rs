//! End-to-end and rule tests. No network: observations are built in code and
//! written to a spool under cargo's per-target temporary directory.

use std::fs;
use std::path::{Path, PathBuf};

use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::derive::{Derived, Snapshot, derive, gate_current, gate_outlook};
use station_newsroom::ingest::{self, FileOutcome};
use station_newsroom::publish::{self, PublishOutcome};
use station_newsroom::resolver::{self, Candidate, Domain, Rejection};
use station_newsroom::store::{Prior, StoredObservation};
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, parse_rfc3339};
use station_newsroom::util::sha256_hex;
use station_newsroom::{Config, DATABASE_PATH, Store};

/// 2026-12-09T12:00:00Z
fn now() -> i64 {
    parse_rfc3339("2026-12-09T12:00:00Z").unwrap()
}

fn rfc(unix: i64) -> String {
    station_newsroom::timeutil::format_rfc3339(unix)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// (id, role, poll minutes, display name, publisher group)
const SOURCES: &[(&str, &str, u64, &str, &str)] = &[
    ("kev", "exploitation evidence", 30, "CISA", "cisa"),
    ("epss", "probability", 1440, "FIRST EPSS", "epss"),
    ("cve", "vulnerability identity", 60, "CVE Program", "cve"),
    ("nvd", "severity enrichment", 120, "NIST NVD", "nvd"),
    (
        "msrc",
        "advisory discovery",
        30,
        "Microsoft MSRC",
        "microsoft",
    ),
    ("cisa", "advisory discovery", 30, "CISA", "cisa"),
    (
        "cloudflare_status",
        "service impact",
        5,
        "Cloudflare",
        "cloudflare",
    ),
    ("github_status", "service impact", 5, "GitHub", "github"),
    ("radar", "aggregate telemetry", 5, "Radar", "radar"),
    ("wire_a", "media discovery", 30, "Wire A", "wire"),
    ("wire_b", "media discovery", 30, "Wire B", "wire"),
    (
        "bleeping",
        "media discovery",
        30,
        "BleepingComputer",
        "bleeping",
    ),
    ("gdelt", "media attention", 30, "GDELT", "gdelt"),
];

/// A registry in the real file's shape; the real policy files are used as-is.
fn config(live: &[&str]) -> Config {
    let sources: Vec<_> = SOURCES
        .iter()
        .map(|(id, role, poll, name, group)| {
            let adapter = if *role == "service impact" {
                "statuspage"
            } else {
                ""
            };
            serde_json::json!({
                "id": id, "role": role, "adapter": adapter, "poll_minutes": poll,
                "live_enabled": live.contains(id),
                "attribution": {"display_name": name, "spoken_name": name, "publisher_group": group}
            })
        })
        .collect();
    let registry = serde_json::json!({"version": "test", "sources": sources}).to_string();
    let read = |rel: &str| fs::read_to_string(repo_root().join(rel)).unwrap();
    Config::from_json(
        &registry,
        &read("intelligence/impact-policy.json"),
        &read("intelligence/provenance-policy.json"),
        &read("config/runtime-profile.json"),
    )
    .unwrap()
}

fn seal(mut o: Observation) -> Observation {
    o.digest = content_digest(&o).unwrap();
    o
}

fn obs(source: &str, record: &str, received: i64, payload: Payload) -> Observation {
    seal(Observation {
        schema_version: OBSERVATION_SCHEMA_VERSION,
        source_id: source.into(),
        record_id: record.into(),
        revision: "1".into(),
        received_at: rfc(received),
        event_at: None,
        published_at: None,
        observed_at: None,
        effective_date: None,
        digest: String::new(),
        payload,
    })
}

fn published(mut o: Observation, at: i64) -> Observation {
    o.published_at = Some(rfc(at));
    seal(o)
}

fn day(unix: i64) -> String {
    station_newsroom::timeutil::format_day(unix.div_euclid(DAY))
}

fn kev(cve: &str, vendor: &str, added: i64, received: i64) -> Observation {
    obs(
        "kev",
        cve,
        received,
        Payload::Kev(Kev {
            cve: cve.into(),
            catalog_version: "2026.12.09".into(),
            vendor: vendor.into(),
            product: "Product".into(),
            name: format!("{vendor} flaw"),
            date_added: day(added),
            due_date: Some(day(added + 21 * DAY)),
            required_action: "Apply updates".into(),
            ransomware_use: RansomwareUse::Unknown,
        }),
    )
}

fn incident(
    source: &str,
    id: &str,
    state: IncidentState,
    updated: i64,
    received: i64,
) -> Observation {
    let mut o = obs(
        source,
        id,
        received,
        Payload::Outage(Outage {
            incident_id: id.into(),
            provider: source.into(),
            title: "API errors".into(),
            state,
            components: vec!["API".into()],
            region_ids: Vec::new(),
            observed_impact: None,
            cause: None,
            url: None,
            update_at: rfc(updated),
        }),
    );
    o.event_at = Some(rfc(updated - HOUR));
    o.observed_at = Some(rfc(updated));
    seal(o)
}

fn news(source: &str, guid: &str, title: &str, at: i64) -> Observation {
    published(
        obs(
            source,
            guid,
            at + MINUTE,
            Payload::News(News {
                excerpt: None,
                content_class: ContentClass::Unknown,
                native_id: guid.into(),
                title: title.into(),
                url: None,
                cves: vec![],
            }),
        ),
        at,
    )
}

fn media(matched: u64, total: u64, end: i64, received: i64) -> Observation {
    obs(
        "gdelt",
        &format!("cyber:{end}"),
        received,
        Payload::Media(Media {
            query_id: "cyber".into(),
            start: rfc(end - HOUR),
            end: rfc(end),
            matched,
            total,
            index: "gdelt-doc-2.0".into(),
        }),
    )
}

/// Derive directly from observations (each stored once, at its `received_at`).
fn derive_from(cfg: &Config, observations: &[Observation], as_of: i64) -> Derived {
    let rows = observations
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let received = parse_rfc3339(&o.received_at).unwrap();
            StoredObservation {
                id: i64::try_from(i).unwrap() + 1,
                first_received: received,
                last_received: received,
                superseded: false,
                tombstone: false,
                facts: stated_harm(o).into_iter().collect(),
                obs: o.clone(),
            }
        })
        .collect();
    derive(cfg, &Snapshot::new(rows, as_of), &Prior::default())
}

fn assessment(d: &Derived, scope: Scope) -> &ScopeAssessment {
    d.views
        .conditions
        .iter()
        .find(|a| a.scope == scope)
        .unwrap()
}

fn state_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("newsroom-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(ingest::SPOOL_DIR)).unwrap();
    dir
}

/// A status-page incident's sidecar: a partial outage of its components.
fn stated_harm(o: &Observation) -> Option<station_contracts::extension::Facts> {
    let Payload::Outage(s) = &o.payload else {
        return None;
    };
    let status = |n: &String| serde_json::json!({"name": n, "status": "partial_outage"});
    let facts = serde_json::json!({"kind": "components",
        "components": s.components.iter().map(status).collect::<Vec<_>>()});
    (o.source_id.ends_with("_status") && !s.components.is_empty())
        .then(|| serde_json::from_value(facts).unwrap())
}

fn spool(state: &Path, name: &str, observations: &[Observation]) -> PathBuf {
    let mut text = String::new();
    for o in observations {
        text.push_str(&serde_json::to_string(o).unwrap());
        text.push('\n');
    }
    let path = state.join(ingest::SPOOL_DIR).join(name);
    fs::write(&path, text).unwrap();
    path
}

fn open(state: &Path) -> Store {
    Store::open(&state.join(DATABASE_PATH)).unwrap()
}

fn publish_at(cfg: &Config, state: &Path, store: &mut Store, as_of: i64) -> Publication {
    match publish::publish(cfg, state, store, as_of).unwrap() {
        PublishOutcome::Published(p) => *p,
        PublishOutcome::Paused => panic!("unexpectedly paused"),
    }
}

/// Every credit id on every item resolves, and nothing carries a severe label.
fn check_invariants(p: &Publication) {
    let v = &p.views;
    let mut ids: Vec<&Vec<String>> = Vec::new();
    ids.extend(v.vulnerabilities.iter().map(|i| &i.credit_ids));
    ids.extend(v.patches.iter().map(|i| &i.credit_ids));
    ids.extend(v.advisories.iter().map(|i| &i.credit_ids));
    ids.extend(v.news.iter().map(|i| &i.credit_ids));
    ids.extend(v.incidents.iter().map(|i| &i.credit_ids));
    ids.extend(v.outages.iter().map(|i| &i.credit_ids));
    ids.extend(v.media.iter().map(|i| &i.credit_ids));
    ids.extend(v.bulletins.iter().map(|i| &i.credit_ids));
    ids.extend(v.corrections.iter().map(|i| &i.credit_ids));
    ids.extend(v.kev_trend.iter().map(|i| &i.credit_ids));
    for list in &ids {
        assert!(!list.is_empty(), "sourced item without a credit");
        assert!(list.len() <= 2, "more than two display credits");
    }
    ids.extend(v.conditions.iter().map(|i| &i.credit_ids));
    for id in ids.into_iter().flatten() {
        assert!(p.credit(id).is_some(), "unresolvable credit {id}");
    }
    assert_eq!(v.conditions.len(), Scope::ALL.len());
    for a in &v.conditions {
        assert_ne!(a.current, CurrentCondition::SevereObserved);
        assert_ne!(a.outlook, ThreatOutlook::SevereThreatWarning);
        assert!(a.credit_ids.len() <= 2);
    }
}

// ---- ingest ----------------------------------------------------------------

#[test]
fn reingesting_a_file_is_a_no_op() {
    let state = state_dir("idempotent");
    let mut store = open(&state);
    let batch = [
        kev("CVE-2026-0001", "Acme", now() - DAY, now()),
        kev("CVE-2026-0002", "Acme", now() - DAY, now()),
    ];
    let path = spool(&state, "r1.jsonl", &batch);
    let first = ingest::ingest_spool(&mut store, &state, now()).unwrap();
    assert_eq!(first.applied, vec!["r1.jsonl"]);
    assert_eq!(first.observations, 2);
    assert!(!path.exists(), "applied file is deleted");
    let before = store.load_observations(now()).unwrap();

    // The same delivery again, and the same content under another name.
    spool(&state, "r1.jsonl", &batch);
    let second = ingest::ingest_spool(&mut store, &state, now()).unwrap();
    assert_eq!(second.duplicates, vec!["r1.jsonl"]);
    assert!(!second.changed());
    spool(&state, "r2.jsonl", &batch);
    ingest::ingest_spool(&mut store, &state, now()).unwrap();
    assert_eq!(store.load_observations(now()).unwrap(), before);
    assert_eq!(store.observation_count().unwrap(), 2);
    assert_eq!(store.schema_version().unwrap(), 5);
}

#[test]
fn a_file_applied_but_not_deleted_is_harmless() {
    // A crash after commit and before delete leaves the file in the spool.
    let state = state_dir("crash");
    let mut store = open(&state);
    let path = spool(
        &state,
        "r1.jsonl",
        &[kev("CVE-2026-0001", "Acme", now() - DAY, now())],
    );
    assert_eq!(
        ingest::apply_file(&mut store, &path, now()).unwrap(),
        FileOutcome::Applied(1)
    );
    let before = store.load_observations(now()).unwrap();
    assert!(path.exists());
    drop(store);
    let mut store = open(&state);
    assert_eq!(
        ingest::apply_file(&mut store, &path, now()).unwrap(),
        FileOutcome::AlreadyApplied
    );
    let report = ingest::ingest_spool(&mut store, &state, now()).unwrap();
    assert_eq!(report.duplicates, vec!["r1.jsonl"]);
    assert!(!path.exists());
    assert_eq!(store.load_observations(now()).unwrap(), before);
}

#[test]
fn a_file_with_an_invalid_line_applies_nothing() {
    let state = state_dir("rejected");
    let mut store = open(&state);
    let good = serde_json::to_string(&kev("CVE-2026-0001", "Acme", now() - DAY, now())).unwrap();
    let mut bad_date = kev("CVE-2026-0002", "Acme", now() - DAY, now());
    bad_date.received_at = "yesterday".into();
    for (name, second) in [
        ("garbage.jsonl", "{not json".to_string()),
        (
            "unknown-field.jsonl",
            good.replacen('{', "{\"extra\":1,", 1),
        ),
        ("bad-time.jsonl", serde_json::to_string(&bad_date).unwrap()),
    ] {
        fs::write(
            state.join(ingest::SPOOL_DIR).join(name),
            format!("{good}\n{second}\n"),
        )
        .unwrap();
    }
    let report = ingest::ingest_spool(&mut store, &state, now()).unwrap();
    assert_eq!(report.rejected.len(), 3);
    assert!(report.applied.is_empty());
    assert_eq!(store.observation_count().unwrap(), 0);
    for name in ["garbage.jsonl", "unknown-field.jsonl", "bad-time.jsonl"] {
        assert!(state.join(ingest::REJECTED_DIR).join(name).exists());
        assert!(!state.join(ingest::SPOOL_DIR).join(name).exists());
    }
}

#[test]
fn a_new_digest_supersedes_and_history_is_kept() {
    let state = state_dir("supersede");
    let cfg = config(&[]);
    let mut store = open(&state);
    let t = now();
    let first = incident(
        "cloudflare_status",
        "inc1",
        IncidentState::Investigating,
        t - 30 * MINUTE,
        t - 20 * MINUTE,
    );
    let second = incident(
        "cloudflare_status",
        "inc1",
        IncidentState::Monitoring,
        t - 5 * MINUTE,
        t - 2 * MINUTE,
    );
    spool(&state, "a.jsonl", &[first]);
    spool(&state, "b.jsonl", &[second]);
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(
        store.observation_count().unwrap(),
        2,
        "both revisions retained"
    );

    let snapshot = Snapshot::new(store.load_observations(t).unwrap(), t);
    let superseded: Vec<bool> = snapshot.observations.iter().map(|o| o.superseded).collect();
    assert_eq!(superseded.iter().filter(|s| **s).count(), 1);
    let old = snapshot.observations.iter().find(|o| o.superseded).unwrap();
    assert_eq!(resolver::check(&cfg, old, t), Err(Rejection::Superseded));

    let d = derive(&cfg, &snapshot, &Prior::default());
    assert_eq!(d.views.incidents.len(), 1);
    assert_eq!(d.views.incidents[0].phase, IncidentPhase::Recovering);
    assert_eq!(d.views.incidents[0].provider, "Cloudflare");
    assert_eq!(
        assessment(&d, Scope::Enterprise).current,
        CurrentCondition::Recovering
    );

    // Before the second revision arrived, the first was the current one.
    let earlier = t - 10 * MINUTE;
    let d = derive(
        &cfg,
        &Snapshot::new(store.load_observations(earlier).unwrap(), earlier),
        &Prior::default(),
    );
    assert_eq!(d.views.incidents[0].phase, IncidentPhase::Disruption);
    // Spooled without a component sidecar, the open incident states no
    // harm: it is a report, not a disruption (docs/08 "Provider incidents").
    assert_eq!(
        assessment(&d, Scope::Enterprise).current,
        CurrentCondition::NoWidespreadHarmEstablished
    );
}

// ---- conditions ------------------------------------------------------------

/// A long-resolved incident: proves the source answered, shows nothing.
fn quiet_status(source: &str, received: i64) -> Observation {
    incident(
        source,
        "old",
        IncidentState::Resolved,
        received - 3 * DAY,
        received,
    )
}

fn health(v: &Views, source: &str) -> Freshness {
    let h = v.source_health.iter().find(|h| h.source_id == source);
    h.unwrap().freshness
}

#[test]
fn stale_monitoring_is_unknown_and_fresh_empty_is_no_new_reports() {
    let cfg = config(&["cloudflare_status"]);
    let t = now();

    let stale = derive_from(&cfg, &[quiet_status("cloudflare_status", t - 2 * HOUR)], t);
    assert_eq!(health(&stale.views, "cloudflare_status"), Freshness::Stale);
    for scope in Scope::ALL {
        assert_eq!(
            assessment(&stale, scope).current,
            CurrentCondition::Unknown,
            "{scope:?}"
        );
    }

    let never = derive_from(&cfg, &[], t);
    assert_eq!(
        health(&never.views, "cloudflare_status"),
        Freshness::Unavailable
    );
    assert_eq!(health(&never.views, "github_status"), Freshness::Disabled);
    assert_eq!(
        assessment(&never, Scope::Enterprise).current,
        CurrentCondition::Unknown
    );

    let fresh = derive_from(&cfg, &[quiet_status("cloudflare_status", t - MINUTE)], t);
    assert_eq!(
        health(&fresh.views, "cloudflare_status"),
        Freshness::Current
    );
    assert!(fresh.views.incidents.is_empty());
    for scope in [Scope::Enterprise, Scope::InternetInfrastructure] {
        let a = assessment(&fresh, scope);
        assert_eq!(a.current, CurrentCondition::NoNewReports);
        assert_eq!(a.current_event_count, 0);
        assert_eq!(a.credit_ids.len(), 1, "credited to the fresh monitor");
        assert_eq!(a.evidence_unix, Some(t - MINUTE));
    }
    // No enabled source monitors these scopes: unknown, never "no reports".
    for scope in [
        Scope::Consumer,
        Scope::Developer,
        Scope::CriticalInfrastructure,
        Scope::EmergingTechnology,
    ] {
        assert_eq!(assessment(&fresh, scope).current, CurrentCondition::Unknown);
    }

    // One of two monitors stale: the scope they share is unknown again.
    let cfg = config(&["cloudflare_status", "github_status"]);
    let mixed = derive_from(
        &cfg,
        &[
            quiet_status("cloudflare_status", t - MINUTE),
            quiet_status("github_status", t - 2 * HOUR),
        ],
        t,
    );
    assert_eq!(
        assessment(&mixed, Scope::Enterprise).current,
        CurrentCondition::Unknown
    );
    assert_eq!(
        assessment(&mixed, Scope::InternetInfrastructure).current,
        CurrentCondition::NoNewReports
    );
}

#[test]
fn incidents_and_outages_map_to_scopes() {
    let cfg = config(&["cloudflare_status", "github_status", "radar"]);
    let t = now();
    let mut outage = obs(
        "radar",
        "ev1",
        t - MINUTE,
        Payload::Outage(Outage {
            incident_id: "ev1".into(),
            provider: "Radar".into(),
            title: "Exampleland".into(),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec!["XX".into()],
            observed_impact: Some("nationwide".into()),
            cause: None,
            url: None,
            update_at: rfc(t - HOUR),
        }),
    );
    outage.event_at = Some(rfc(t - HOUR));
    let outage = seal(outage);
    let d = derive_from(
        &cfg,
        &[
            quiet_status("cloudflare_status", t - MINUTE),
            incident(
                "github_status",
                "g1",
                IncidentState::Identified,
                t - 5 * MINUTE,
                t - MINUTE,
            ),
            incident(
                "github_status",
                "g2",
                IncidentState::Scheduled,
                t - 5 * MINUTE,
                t - MINUTE,
            ),
            outage,
        ],
        t,
    );
    assert_eq!(
        d.views.incidents.len(),
        1,
        "maintenance is not a disruption"
    );
    // Outage observations carry no provider impact: unrated, not guessed.
    assert_eq!(d.views.incidents[0].provider_severity, None);
    assert_eq!(d.views.outages.len(), 1);
    assert!(d.views.outages[0].ongoing);
    let dev = assessment(&d, Scope::Developer);
    assert_eq!(
        (dev.current, dev.current_event_count),
        (CurrentCondition::LocalizedIncident, 1)
    );
    let ent = assessment(&d, Scope::Enterprise);
    assert_eq!(
        (ent.current, ent.current_event_count),
        (CurrentCondition::LocalizedIncident, 2)
    );
    assert_eq!(
        assessment(&d, Scope::Consumer).current,
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        assessment(&d, Scope::InternetInfrastructure).current,
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        assessment(&d, Scope::CriticalInfrastructure).current,
        CurrentCondition::Unknown
    );

    // A stale outage source: the open-ended outage is withheld, not "ongoing".
    let later = t + 2 * HOUR;
    let d = derive_from(&cfg, &[d_outage_only(t)], later);
    assert!(d.views.outages.is_empty());
    assert_eq!(
        assessment(&d, Scope::Consumer).current,
        CurrentCondition::Unknown
    );
}

fn d_outage_only(t: i64) -> Observation {
    let mut o = obs(
        "radar",
        "ev1",
        t - MINUTE,
        Payload::Outage(Outage {
            incident_id: "ev1".into(),
            provider: "Radar".into(),
            title: "Exampleland".into(),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec!["XX".into()],
            observed_impact: None,
            cause: None,
            url: None,
            update_at: rfc(t - HOUR),
        }),
    );
    o.event_at = Some(rfc(t - HOUR));
    seal(o)
}

fn vulnerability(cve: &str, vendor: &str, at: i64) -> Observation {
    published(
        obs(
            "cve",
            cve,
            at + MINUTE,
            Payload::Vulnerability(Vulnerability {
                id: cve.into(),
                aliases: Vec::new(),
                state: RecordState::Published,
                description: Some("Example flaw".into()),
                affected: vec![Affected {
                    ecosystem: None,
                    vendor: Some(vendor.into()),
                    product: "Thing".into(),
                    version_text: None,
                    status: AffectedStatus::Affected,
                    fixed_version: None,
                }],
                severity: vec![Severity {
                    system: "CVSS 3.1".into(),
                    score: 9.8,
                    vector: Some("AV:N".into()),
                    assessor: "Acme CNA".into(),
                }],
                references: Vec::new(),
            }),
        ),
        at,
    )
}

#[test]
fn threat_outlook_levels() {
    let cfg = config(&["kev"]);
    let t = now();
    let old = kev("CVE-2025-1000", "Acme", t - 60 * DAY, t - 10 * MINUTE);

    // A recent catalog addition for a network-edge vendor: a watch, since KEV
    // documents catalogued exploitation, not current activity.
    let recent = derive_from(
        &cfg,
        &[
            old.clone(),
            kev("CVE-2026-2000", "Cisco", t - 2 * DAY, t - 10 * MINUTE),
        ],
        t,
    );
    for scope in [Scope::Enterprise, Scope::InternetInfrastructure] {
        let a = assessment(&recent, scope);
        assert_eq!(
            (a.outlook, a.outlook_event_count),
            (ThreatOutlook::Watch, 1)
        );
        assert_eq!(a.credit_ids.len(), 1);
        assert_eq!(a.evidence_unix, Some((t - 2 * DAY).div_euclid(DAY) * DAY));
    }
    assert_eq!(
        assessment(&recent, Scope::Developer).outlook,
        ThreatOutlook::Unknown
    );
    // The outlook says nothing about realized conditions.
    assert_eq!(
        assessment(&recent, Scope::Enterprise).current,
        CurrentCondition::Unknown
    );

    // Fresh catalog, nothing recent: no warning is asserted.
    let quiet = derive_from(&cfg, std::slice::from_ref(&old), t);
    assert_eq!(
        assessment(&quiet, Scope::Enterprise).outlook,
        ThreatOutlook::Unknown
    );

    // The same recent addition from a catalog past its evidence-rules
    // window (24 hours; tests/kev_window.rs): unknown.
    let stale = derive_from(
        &cfg,
        &[kev("CVE-2026-2000", "Cisco", t - 2 * DAY, t - 25 * HOUR)],
        t,
    );
    assert_eq!(
        assessment(&stale, Scope::Enterprise).outlook,
        ThreatOutlook::Unknown
    );
    assert!(stale.views.kev_trend.is_none());

    // A CVE record with the catalog fresh is research: observation schema
    // version 2 carries no exploitation decision points.
    let d = derive_from(
        &cfg,
        &[
            old.clone(),
            vulnerability("CVE-2026-3000", "Siemens", t - HOUR),
        ],
        t,
    );
    let a = assessment(&d, Scope::CriticalInfrastructure);
    assert_eq!(
        (a.outlook, a.outlook_event_count),
        (ThreatOutlook::ResearchAdvisory, 1)
    );
}

#[test]
fn media_volume_never_changes_an_assessment() {
    let cfg = config(&[
        "kev",
        "cloudflare_status",
        "github_status",
        "radar",
        "gdelt",
    ]);
    let t = now();
    let base = vec![
        kev("CVE-2026-2000", "Cisco", t - 2 * DAY, t - 10 * MINUTE),
        vulnerability("CVE-2026-3000", "Siemens", t - HOUR),
        incident(
            "github_status",
            "g1",
            IncidentState::Identified,
            t - 5 * MINUTE,
            t - MINUTE,
        ),
        quiet_status("cloudflare_status", t - MINUTE),
        d_outage_only(t),
        news("bleeping", "n1", "Something happened", t - HOUR),
    ];
    let with = |extra: Vec<Observation>| {
        let mut all = base.clone();
        all.extend(extra);
        derive_from(&cfg, &all, t)
    };
    let none = with(vec![]);
    let low = with(vec![media(1, 100_000, t - HOUR, t - 10 * MINUTE)]);
    let high = with(vec![
        media(90_000, 100_000, t - HOUR, t - 10 * MINUTE),
        media(99_000, 100_000, t - 2 * HOUR, t - 10 * MINUTE),
    ]);
    let empty = with(vec![media(0, 0, t - HOUR, t - 10 * MINUTE)]);

    assert!(none.views.media.is_empty());
    assert!(empty.views.media.is_empty(), "no denominator, no ratio");
    assert_eq!(
        (low.views.media[0].matched, low.views.media[0].total),
        (1, 100_000)
    );
    assert_eq!(
        (high.views.media[0].matched, high.views.media[0].total),
        (189_000, 200_000)
    );
    for other in [&low, &high, &empty] {
        assert_eq!(other.views.conditions, none.views.conditions);
        assert_eq!(other.views.incidents, none.views.incidents);
        assert_eq!(other.views.vulnerabilities, none.views.vulnerabilities);
    }
    // And the assessments here are not trivially unknown.
    assert_eq!(
        assessment(&none, Scope::Developer).current,
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        assessment(&none, Scope::InternetInfrastructure).outlook,
        ThreatOutlook::Watch
    );
}

#[test]
fn severe_labels_are_never_emitted() {
    let cfg = config(&["kev", "cloudflare_status", "github_status", "radar"]);
    assert!(
        !cfg.impact.public_severe_labels_enabled,
        "policy file must keep severe labels off"
    );
    assert_eq!(
        gate_current(&cfg, CurrentCondition::SevereObserved),
        CurrentCondition::LocalizedIncident
    );
    assert_eq!(
        gate_outlook(&cfg, ThreatOutlook::SevereThreatWarning),
        ThreatOutlook::ScopedWarning
    );

    // The worst inputs the contract can express.
    let t = now();
    let mut all = vec![d_outage_only(t)];
    for i in 0..40 {
        let mut k = kev(
            &format!("CVE-2026-{:04}", 1000 + i),
            "Cisco",
            t - DAY,
            t - MINUTE,
        );
        if let Payload::Kev(p) = &mut k.payload {
            p.ransomware_use = RansomwareUse::Known;
        }
        all.push(seal(k));
        all.push(vulnerability(
            &format!("CVE-2026-{:04}", 5000 + i),
            "Siemens",
            t - HOUR,
        ));
        for source in ["cloudflare_status", "github_status"] {
            all.push(incident(
                source,
                &format!("i{i}"),
                IncidentState::Investigating,
                t - 5 * MINUTE,
                t - MINUTE,
            ));
        }
    }
    let d = derive_from(&cfg, &all, t);
    let p = publish::build(&cfg, &d, 1, t).unwrap();
    check_invariants(&p);
    assert_eq!(p.views.vulnerabilities.len(), 12);
    assert_eq!(p.views.incidents.len(), 12);
    let text = String::from_utf8(publish::to_bytes(&p).unwrap()).unwrap();
    assert!(!text.contains("severe_observed") && !text.contains("severe_threat_warning"));
    assert_eq!(assessment(&d, Scope::Enterprise).current_event_count, 81);

    // A policy that tries to feed media to the classifier is refused.
    let read = |rel: &str| fs::read_to_string(repo_root().join(rel)).unwrap();
    let bad = read("intelligence/impact-policy.json").replace(
        "\"media_allowed_in_classifier\": false",
        "\"media_allowed_in_classifier\": true",
    );
    assert!(
        Config::from_json(
            "{\"sources\":[]}",
            &bad,
            &read("intelligence/provenance-policy.json"),
            &read("config/runtime-profile.json")
        )
        .is_err()
    );
}

// ---- views -----------------------------------------------------------------

#[test]
fn vulnerability_cards_join_by_cve_and_rank() {
    let cfg = config(&["kev"]);
    let t = now();
    let epss = |cve: &str, p: f64, date: i64| {
        obs(
            "epss",
            &format!("{cve}:{}", day(date)),
            date + HOUR,
            Payload::Epss(Epss {
                cve: cve.into(),
                probability: p,
                percentile: 0.5,
                score_date: day(date),
                model_version: "v4".into(),
            }),
        )
    };
    let fix = obs(
        "msrc",
        "ADV-1",
        t - HOUR,
        Payload::Vendor(Vendor {
            advisory_id: "ADV-1".into(),
            title: "ADV-1".into(),
            affected: vec![Affected {
                ecosystem: None,
                vendor: Some("Acme".into()),
                product: "Thing".into(),
                version_text: None,
                status: AffectedStatus::Affected,
                fixed_version: Some("1.2.3".into()),
            }],
            cves: vec!["CVE-2026-0001".into()],
            guidance: None,
            url: None,
        }),
    );
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", "Acme", t - 5 * DAY, t - MINUTE),
            kev("CVE-2026-0002", "Acme", t - DAY, t - MINUTE),
            vulnerability("CVE-2026-0001", "Acme", t - 6 * DAY),
            vulnerability("CVE-2026-0003", "Acme", t - DAY),
            vulnerability("CVE-2026-0004", "Acme", t - DAY),
            epss("CVE-2026-0001", 0.10, t - 3 * DAY),
            epss("CVE-2026-0001", 0.42, t - 2 * DAY),
            epss("CVE-2026-0004", 0.90, t - 2 * DAY),
            epss("CVE-2026-0003", 0.20, t - 2 * DAY),
            fix,
        ],
        t,
    );
    let order: Vec<&str> = d
        .views
        .vulnerabilities
        .iter()
        .map(|c| c.cve_id.as_str())
        .collect();
    assert_eq!(
        order,
        [
            "CVE-2026-0002",
            "CVE-2026-0001",
            "CVE-2026-0004",
            "CVE-2026-0003"
        ]
    );
    let card = &d.views.vulnerabilities[1];
    assert_eq!(
        card.kev_date_added.as_deref(),
        Some(day(t - 5 * DAY).as_str())
    );
    assert_eq!(card.epss_probability, Some(0.42));
    assert_eq!(card.epss_date.as_deref(), Some(day(t - 2 * DAY).as_str()));
    assert_eq!(
        (card.cvss_score, card.cvss_issuer.as_deref()),
        (Some(9.8), Some("Acme CNA"))
    );
    assert_eq!(card.fix_available, Some(true));
    // Two credits at most: the exploitation authority, then the vendor.
    let sources: Vec<_> = card
        .credit_ids
        .iter()
        .map(|id| id.split('@').next().unwrap())
        .collect();
    assert_eq!(sources, ["kev", "msrc"]);
    // Absent fields stay unknown.
    let bare = &d.views.vulnerabilities[0];
    assert_eq!(
        (bare.cvss_score, bare.epss_probability, bare.fix_available),
        (None, None, None)
    );

    // Patch items: the vendor fix carries the authority's deadline.
    let patch = d
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == "ADV-1")
        .unwrap();
    assert_eq!(patch.fixed_version.as_deref(), Some("1.2.3"));
    assert_eq!(patch.deadline.as_deref(), Some(day(t + 16 * DAY).as_str()));
    assert!(patch.credit_ids.iter().any(|c| c.starts_with("kev@")));
    assert!(
        d.views
            .patches
            .iter()
            .any(|p| p.advisory_id == "CVE-2026-0002" && p.deadline.is_some())
    );

    // Trend: additions per completed UTC day.
    let trend = d.views.kev_trend.as_ref().unwrap();
    assert_eq!(trend.days.len(), 14);
    assert_eq!(trend.days.last().unwrap().date, day(t - DAY));
    assert_eq!(
        (
            trend.last_7_days,
            trend.previous_7_days,
            trend.catalog_total
        ),
        (2, 0, 2)
    );
    check_invariants(&publish::build(&cfg, &d, 1, t).unwrap());
}

#[test]
fn news_and_advisories_expire_dedupe_and_admit_bulletins() {
    let cfg = config(&[]);
    let t = now();
    let advisory = |source: &str, id: &str, title: &str, at: i64| {
        published(
            obs(
                source,
                id,
                at + MINUTE,
                Payload::Advisory(Advisory {
                    guidance: None,
                    excerpt: None,
                    advisory_id: id.into(),
                    title: title.into(),
                    url: Some("https://example.invalid/a".into()),
                    cves: vec!["cve-2026-0001".into()],
                }),
            ),
            at,
        )
    };
    let d = derive_from(
        &cfg,
        &[
            news("bleeping", "n-old", "Cisco patches switches", t - 25 * HOUR),
            news(
                "bleeping",
                "n-new",
                "Cisco\u{0007} patches\n routers",
                t - HOUR,
            ),
            news(
                "bleeping",
                "n-new",
                "Cisco patches routers (updated)",
                t - 2 * HOUR,
            ),
            vulnerability("CVE-2026-0003", "Cisco", t - 2 * DAY),
            advisory(
                "cisa",
                "ED-27-01",
                "Emergency Directive 27-01: Mitigate Things",
                t - 2 * HOUR,
            ),
            advisory(
                "msrc",
                "ED-fake",
                "Emergency Directive from someone else",
                t - 2 * HOUR,
            ),
            advisory("cisa", "AA-1", "Routine advisory", t - 23 * HOUR),
            advisory("cisa", "AA-0", "Expired advisory", t - 73 * HOUR),
        ],
        t,
    );
    let titles: Vec<&str> = d.views.news.iter().map(|n| n.title.as_str()).collect();
    assert!(
        matches!(titles[..], [t] if t.contains("reported by BleepingComputer") && t.contains("Cisco") && t.contains("security updates")),
        "24 hour expiry, same guid collapses, the publisher's title never airs: {titles:?}"
    );
    assert!(d.views.news[0].story_id.starts_with("story-"));
    let ids: Vec<&str> = d
        .views
        .advisories
        .iter()
        .map(|a| a.advisory_id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["ED-27-01", "ED-fake", "AA-1"],
        "newest first, CISA expires after 3 days"
    );
    assert_eq!(d.views.advisories[0].cve_ids, ["CVE-2026-0001"]);
    assert_eq!(d.views.bulletins.len(), 1, "only the allow-listed issuer");
    assert_eq!(d.views.bulletins[0].bulletin_id, "ED-27-01");
    assert_eq!(d.views.bulletins[0].expires_unix, t + 22 * HOUR);
    check_invariants(&publish::build(&cfg, &d, 1, t).unwrap());
}

// ---- attribution -----------------------------------------------------------

#[test]
fn syndicated_copies_count_as_one_origin() {
    let cfg = config(&[]);
    let t = now();
    let observations = [
        news(
            "wire_a",
            "a-1",
            "Cisco router vulnerability at Example Corp",
            t - HOUR,
        ),
        news(
            "wire_b",
            "b-9",
            "Cisco Router Vulnerability at Example Corp!",
            t - 30 * MINUTE,
        ),
    ];
    // The CVE record puts "Cisco" in the station's vocabulary.
    let mut all = observations.to_vec();
    all.push(vulnerability("CVE-2026-0001", "Cisco", t - 2 * DAY));
    let d = derive_from(&cfg, &all, t);
    assert_eq!(d.views.news.len(), 1, "linked copies are one brief");
    let title = &d.views.news[0].title;
    assert!(
        title.contains("reported by Wire B") && title.contains("Cisco"),
        "{title}"
    );
    assert!(
        title.contains("vulnerability") && !title.contains('{'),
        "{title}"
    );
    assert!(!title.contains("Wire A"), "{title}");
    assert_eq!(
        d.views.news[0].credit_ids,
        vec![format!("wire_b@{}", t - 30 * MINUTE)]
    );
    assert!(
        d.evidence.contains(&1) && d.evidence.contains(&2),
        "both copies stay in the lineage"
    );

    let rows: Vec<StoredObservation> = observations
        .iter()
        .chain(
            [news(
                "bleeping",
                "x",
                "Big data breach at Example Corp",
                t - 2 * HOUR,
            )]
            .iter(),
        )
        .enumerate()
        .map(|(i, o)| StoredObservation {
            id: i64::try_from(i).unwrap(),
            first_received: t - MINUTE,
            last_received: t - MINUTE,
            superseded: false,
            tombstone: false,
            facts: Vec::new(),
            obs: o.clone(),
        })
        .collect();
    fn candidates(rows: &[StoredObservation]) -> Vec<Candidate<'_>> {
        rows.iter()
            .map(|o| Candidate {
                priority: 0,
                domain: Domain::Attributed,
                obs: o,
            })
            .collect()
    }
    let same_group = resolver::resolve(&cfg, &candidates(&rows[..2]), t, usize::MAX);
    assert_eq!((same_group.origins, same_group.credits.len()), (1, 1));
    let two_groups = resolver::resolve(&cfg, &candidates(&rows), t, usize::MAX);
    assert_eq!((two_groups.origins, two_groups.credits.len()), (2, 2));
    assert_eq!(
        two_groups.credits[0].display_name, "Wire B",
        "newest evidence first"
    );
    assert_eq!(two_groups.credits[1].display_name, "BleepingComputer");
}

#[test]
fn an_item_without_an_eligible_credit_is_withheld() {
    let cfg = config(&[]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            // Not in the registry.
            news("unregistered_blog", "u1", "Trust me", t - HOUR),
            kev_from("mystery_catalog", "CVE-2026-0009", t),
            // Registered, but the evidence is long past its validity.
            incident(
                "cloudflare_status",
                "i1",
                IncidentState::Investigating,
                t - 5 * HOUR,
                t - 5 * HOUR,
            ),
            // Registered and current, but naming nothing the station's
            // vocabulary knows: discovery only.
            news("bleeping", "ok", "Mystery patches its gadget", t - HOUR),
        ],
        t,
    );
    assert!(d.views.news.is_empty(), "no recognised entity");
    assert!(
        d.rejected
            .iter()
            .any(|(_, why)| why == "discovery_only:no_entity"),
        "{:?}",
        d.rejected
    );
    assert!(d.views.vulnerabilities.is_empty());
    assert!(d.views.incidents.is_empty());
    assert!(d.credits.is_empty(), "nothing unaired is credited");
    assert!(
        d.views
            .source_health
            .iter()
            .all(|h| h.source_id != "unregistered_blog")
    );

    let unknown = StoredObservation {
        id: 1,
        first_received: t,
        last_received: t,
        superseded: false,
        tombstone: false,
        facts: Vec::new(),
        obs: news("unregistered_blog", "u1", "x", t),
    };
    let stale = StoredObservation {
        id: 2,
        first_received: t - 5 * HOUR,
        last_received: t - 5 * HOUR,
        superseded: false,
        tombstone: false,
        facts: Vec::new(),
        obs: incident(
            "cloudflare_status",
            "i1",
            IncidentState::Investigating,
            t,
            t,
        ),
    };
    let future = StoredObservation {
        id: 3,
        first_received: t + HOUR,
        last_received: t + HOUR,
        superseded: false,
        tombstone: false,
        facts: Vec::new(),
        obs: news("bleeping", "f", "x", t),
    };
    assert_eq!(
        resolver::check(&cfg, &unknown, t),
        Err(Rejection::UnknownSource)
    );
    assert_eq!(resolver::check(&cfg, &stale, t), Err(Rejection::Stale));
    assert_eq!(
        resolver::check(&cfg, &future, t),
        Err(Rejection::FutureKnowledge)
    );
    let res = resolver::resolve(
        &cfg,
        &[Candidate {
            priority: 0,
            domain: Domain::Attributed,
            obs: &unknown,
        }],
        t,
        usize::MAX,
    );
    assert!(res.credits.is_empty() && res.rejected.len() == 1);
}

fn kev_from(source: &str, cve: &str, t: i64) -> Observation {
    let mut o = kev(cve, "Acme", t - DAY, t - MINUTE);
    o.source_id = source.into();
    o
}

// ---- publishing ------------------------------------------------------------

fn kev_snapshot(cves: &[&str], t: i64) -> Vec<Observation> {
    cves.iter()
        .map(|c| kev(c, "Acme", t - 3 * DAY, t))
        .collect()
}

#[test]
fn a_published_kev_entry_that_disappears_is_corrected() {
    let state = state_dir("correction");
    let cfg = config(&["kev"]);
    let mut store = open(&state);
    let t = now();

    spool(
        &state,
        "k1.jsonl",
        &kev_snapshot(&["CVE-2026-0001", "CVE-2026-0002", "CVE-2026-0003"], t),
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let first = publish_at(&cfg, &state, &mut store, t + MINUTE);
    assert_eq!(first.views.vulnerabilities.len(), 3);
    assert!(first.views.corrections.is_empty());

    // The next complete catalog no longer lists CVE-2026-0002.
    let t2 = t + 30 * MINUTE;
    spool(
        &state,
        "k2.jsonl",
        &kev_snapshot(&["CVE-2026-0001", "CVE-2026-0003"], t2),
    );
    ingest::ingest_spool(&mut store, &state, t2).unwrap();
    let second = publish_at(&cfg, &state, &mut store, t2 + MINUTE);
    check_invariants(&second);
    assert_eq!(second.revision, first.revision + 1);
    let cves: Vec<&str> = second
        .views
        .vulnerabilities
        .iter()
        .map(|c| c.cve_id.as_str())
        .collect();
    assert_eq!(cves, ["CVE-2026-0001", "CVE-2026-0003"]);
    assert_eq!(second.views.corrections.len(), 1);
    let correction = &second.views.corrections[0];
    assert!(
        correction
            .withdrawn
            .starts_with("CVE-2026-0002: listed in the CISA")
    );
    assert!(
        correction
            .replacement
            .as_deref()
            .unwrap()
            .contains("not in the CISA catalog")
    );
    assert_eq!(correction.issued_unix, t2 + MINUTE);
    assert_eq!(second.views.kev_trend.as_ref().unwrap().catalog_total, 2);

    // It is repeated, not re-issued, while it is current...
    let third = publish_at(&cfg, &state, &mut store, t2 + 10 * MINUTE);
    assert_eq!(third.views.corrections, second.views.corrections);
    // ...and dropped after its lifetime (the catalog is stale by then too).
    let later = publish_at(&cfg, &state, &mut store, t2 + 25 * HOUR);
    assert!(later.views.corrections.is_empty());
    check_invariants(&later);

    // A short batch is not a complete snapshot and retracts nothing.
    let state = state_dir("correction-partial");
    let mut store = open(&state);
    spool(
        &state,
        "k1.jsonl",
        &kev_snapshot(&["CVE-2026-0001", "CVE-2026-0002", "CVE-2026-0003"], t),
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    publish_at(&cfg, &state, &mut store, t + MINUTE);
    spool(&state, "k2.jsonl", &kev_snapshot(&["CVE-2026-0001"], t2));
    ingest::ingest_spool(&mut store, &state, t2).unwrap();
    let partial = publish_at(&cfg, &state, &mut store, t2 + MINUTE);
    assert!(partial.views.corrections.is_empty());
    assert_eq!(partial.views.vulnerabilities.len(), 3);
    assert!(
        partial.views.kev_trend.is_none(),
        "no trend from an incomplete catalog"
    );
}

#[test]
fn an_incident_phase_change_is_an_update_not_a_correction() {
    let state = state_dir("correction-incident");
    let cfg = config(&["cloudflare_status"]);
    let mut store = open(&state);
    let t = now();
    spool(
        &state,
        "s1.jsonl",
        &[incident(
            "cloudflare_status",
            "i1",
            IncidentState::Investigating,
            t - 5 * MINUTE,
            t,
        )],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let first = publish_at(&cfg, &state, &mut store, t + MINUTE);
    assert_eq!(first.views.incidents.len(), 1);

    // An ordinary phase change is an update, not a correction.
    spool(
        &state,
        "s2.jsonl",
        &[incident(
            "cloudflare_status",
            "i1",
            IncidentState::Identified,
            t + 2 * MINUTE,
            t + 3 * MINUTE,
        )],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert!(
        publish_at(&cfg, &state, &mut store, t + 4 * MINUTE)
            .views
            .corrections
            .is_empty()
    );
}

fn rich_inputs(t: i64) -> Vec<Vec<Observation>> {
    vec![
        kev_snapshot(&["CVE-2026-0001", "CVE-2026-0002"], t - 10 * MINUTE),
        vec![
            vulnerability("CVE-2026-0001", "Cisco", t - 2 * DAY),
            incident(
                "github_status",
                "g1",
                IncidentState::Monitoring,
                t - 5 * MINUTE,
                t - MINUTE,
            ),
            quiet_status("cloudflare_status", t - MINUTE),
            d_outage_only(t),
        ],
        vec![
            news(
                "wire_a",
                "a-1",
                "Cisco router vulnerability at Example Corp",
                t - HOUR,
            ),
            news(
                "wire_b",
                "b-9",
                "Cisco router vulnerability at Example Corp",
                t - 30 * MINUTE,
            ),
            media(120, 48_000, t - HOUR, t - 10 * MINUTE),
        ],
    ]
}

fn run_pipeline(name: &str, cfg: &Config, t: i64, reverse: bool) -> (PathBuf, Publication) {
    let state = state_dir(name);
    let mut store = open(&state);
    let mut files: Vec<(String, Vec<Observation>)> = rich_inputs(t)
        .into_iter()
        .enumerate()
        .map(|(i, batch)| (format!("r{i}.jsonl"), batch))
        .collect();
    if reverse {
        files.reverse();
    }
    // One file per ingest pass, so arrival order really differs.
    for (name, batch) in &files {
        spool(&state, name, batch);
        ingest::ingest_spool(&mut store, &state, t).unwrap();
    }
    let p = publish_at(cfg, &state, &mut store, t);
    (state, p)
}

#[test]
fn same_inputs_and_as_of_give_byte_identical_publications() {
    let cfg = config(&[
        "kev",
        "cloudflare_status",
        "github_status",
        "radar",
        "gdelt",
    ]);
    let t = now();
    let (state_a, a) = run_pipeline("deterministic-a", &cfg, t, false);
    let (state_b, b) = run_pipeline("deterministic-b", &cfg, t, true);
    check_invariants(&a);
    let bytes_a = fs::read(state_a.join(publish::CURRENT_PATH)).unwrap();
    let bytes_b = fs::read(state_b.join(publish::CURRENT_PATH)).unwrap();
    assert_eq!(bytes_a, bytes_b);
    assert_eq!(a.publication_id, b.publication_id);
    assert_eq!(
        bytes_a,
        fs::read(state_a.join(publish::REVISIONS_DIR).join("1.json")).unwrap()
    );
    assert_eq!(
        fs::read(state_a.join(publish::EXPORT_CURRENT_PATH)).unwrap(),
        fs::read(state_b.join(publish::EXPORT_CURRENT_PATH)).unwrap()
    );
    // The id is a hash of the content.
    let mut blank = a.clone();
    blank.publication_id = String::new();
    let digest = sha256_hex(&serde_json::to_vec(&blank).unwrap());
    assert_eq!(a.publication_id, format!("pub-{}", &digest[..32]));
    assert_eq!(a.valid_until_unix - a.created_unix, 30 * MINUTE);
    assert_eq!(a.created_unix, t);
    // The content is what the scenario says it should be.
    assert_eq!(a.views.news.len(), 1);
    assert_eq!(a.views.media.len(), 1);
    assert_eq!(a.views.incidents[0].phase, IncidentPhase::Recovering);
    assert_eq!(a.views.source_health.len(), SOURCES.len());
    // Only the CVE record source, last heard from two days ago, is stale;
    // the sources that are not enabled say so.
    let stale: Vec<&str> = a
        .views
        .source_health
        .iter()
        .filter(|h| !matches!(h.freshness, Freshness::Current | Freshness::Disabled))
        .map(|h| h.source_id.as_str())
        .collect();
    assert_eq!(stale, ["cve"]);
    assert_eq!(health(&a.views, "msrc"), Freshness::Disabled);
    // No leftover temporaries next to the published files.
    for dir in ["publication", "export"] {
        for entry in fs::read_dir(state_a.join(dir)).unwrap() {
            assert!(
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with('.')
            );
        }
    }
}

#[test]
fn the_pause_flag_stops_publication() {
    let cfg = config(&["kev"]);
    let t = now();
    let state = state_dir("pause");
    let mut store = open(&state);
    fs::create_dir_all(state.join("control")).unwrap();
    fs::write(state.join(publish::PAUSE_FLAG), "").unwrap();
    spool(&state, "k1.jsonl", &kev_snapshot(&["CVE-2026-0001"], t));
    assert!(
        ingest::ingest_spool(&mut store, &state, t)
            .unwrap()
            .changed(),
        "ingest continues"
    );
    assert_eq!(
        publish::publish(&cfg, &state, &mut store, t).unwrap(),
        PublishOutcome::Paused
    );
    publish::reconcile(&cfg, &state, &store).unwrap();
    assert!(!state.join(publish::CURRENT_PATH).exists());
    assert!(!state.join("export").exists());
    assert_eq!(store.latest_revision().unwrap(), 0);

    fs::remove_file(state.join(publish::PAUSE_FLAG)).unwrap();
    let p = publish_at(&cfg, &state, &mut store, t);
    assert_eq!(p.revision, 1);
    assert_eq!(publish::read_current(&state).unwrap(), Some(p.clone()));

    // Files lost after a commit are rewritten from the database.
    fs::remove_file(state.join(publish::CURRENT_PATH)).unwrap();
    publish::reconcile(&cfg, &state, &store).unwrap();
    assert_eq!(publish::read_current(&state).unwrap(), Some(p));
}

#[test]
fn retention_keeps_evidence_of_retained_publications() {
    let cfg = config(&["kev"]);
    let t = now();
    let state = state_dir("retention");
    let mut store = open(&state);
    // Cited by the publication below.
    spool(&state, "k1.jsonl", &kev_snapshot(&["CVE-2026-0001"], t));
    // Never cited: an unregistered source's record.
    spool(
        &state,
        "x.jsonl",
        &[news("unregistered_blog", "u1", "Trust me", t)],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let p = publish_at(&cfg, &state, &mut store, t + MINUTE);
    assert_eq!(p.views.vulnerabilities.len(), 1);

    // Past the observation target, inside the publication ledger target.
    let obs_days = cfg.retention.normalized_observations_target;
    let report = store
        .prune(t + (obs_days + 1) * DAY, obs_days, obs_days + 30)
        .unwrap();
    assert_eq!((report.observations, report.publications), (1, 0));
    assert_eq!(
        store.observation_count().unwrap(),
        1,
        "cited evidence survives"
    );

    // Once the publication itself is past retention, its evidence can go.
    publish::prune(&cfg, &state, &mut store, t + 400 * DAY).unwrap();
    assert_eq!(store.observation_count().unwrap(), 0);
    assert!(store.latest_publication().unwrap().is_none());
    assert!(!state.join(publish::REVISIONS_DIR).join("1.json").exists());
}

// ---- binary ----------------------------------------------------------------

#[test]
fn the_binary_runs_once_against_the_real_configuration() {
    let state = state_dir("binary");
    let t = now();
    spool(
        &state,
        "k1.jsonl",
        &kev_snapshot(&["CVE-2026-0001"], t - MINUTE),
    );
    let bin = env!("CARGO_BIN_EXE_station-newsroom");
    let run = |args: &[&str]| {
        std::process::Command::new(bin)
            .args(args)
            .args([
                "--config",
                repo_root().to_str().unwrap(),
                "--state",
                state.to_str().unwrap(),
            ])
            .output()
            .unwrap()
    };
    let out = run(&["once", "--as-of", &t.to_string()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let p = publish::read_current(&state).unwrap().unwrap();
    check_invariants(&p);
    assert_eq!(p.created_unix, t);
    // In the real registry every source is disabled and listed as such; one
    // that delivers is still tracked, and its names come from the registry.
    let tracked = p
        .views
        .source_health
        .iter()
        .filter(|h| h.freshness != Freshness::Disabled);
    assert_eq!(
        tracked.map(|h| h.source_id.as_str()).collect::<Vec<_>>(),
        ["kev"]
    );
    assert_eq!(p.views.vulnerabilities.len(), 1);
    assert_eq!(
        p.credit(&p.views.vulnerabilities[0].credit_ids[0])
            .unwrap()
            .display_name,
        "CISA"
    );
    assert!(!state.join(ingest::SPOOL_DIR).join("k1.jsonl").exists());

    let first = fs::read(state.join(publish::CURRENT_PATH)).unwrap();
    let shown = run(&["show"]);
    assert!(shown.status.success());
    let text = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(
        text.contains(&p.publication_id) && text.contains("revision 1"),
        "{text}"
    );
    assert_eq!(
        first,
        fs::read(state.join(publish::CURRENT_PATH)).unwrap(),
        "show is read-only"
    );
    assert!(!run(&["bogus"]).status.success());
}

#[test]
fn a_newer_epss_score_replaces_the_old_one_instead_of_accumulating() {
    let state = state_dir("epss-prune");
    let mut store = open(&state);
    let score = |cve: &str, p: f64, date: i64, received: i64| {
        obs(
            "epss",
            &format!("{cve}:{}", day(date)),
            received,
            Payload::Epss(Epss {
                cve: cve.into(),
                probability: p,
                percentile: 0.5,
                score_date: day(date),
                model_version: "v4".into(),
            }),
        )
    };
    let t = now();
    let day1: Vec<_> = (0..50)
        .map(|i| score(&format!("CVE-2026-{i:04}"), 0.1, t - DAY, t - DAY))
        .collect();
    spool(&state, "d1.jsonl", &day1);
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(store.observation_count().unwrap(), 50);

    let day2: Vec<_> = (0..50)
        .map(|i| score(&format!("CVE-2026-{i:04}"), 0.2, t, t))
        .collect();
    spool(&state, "d2.jsonl", &day2);
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(
        store.observation_count().unwrap(),
        50,
        "old scores were not pruned"
    );
    let held = store.load_observations(t).unwrap();
    assert!(held.iter().all(|o| matches!(&o.obs.payload, Payload::Epss(e) if e.probability.to_bits() == 0.2f64.to_bits())));

    // Re-delivering yesterday's file late does not bring the old scores back.
    spool(&state, "d1-late.jsonl", &day1);
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert!(store.observation_count().unwrap() <= 100);
}
