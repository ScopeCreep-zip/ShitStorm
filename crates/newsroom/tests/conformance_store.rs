//! Conformance with the v0.14 design, through the store: the EPSS 7-day
//! change, receipt checks, the staged export with its airing status, the
//! append-only correction archive and recorded rejections.

#[expect(
    dead_code,
    reason = "this binary drives the store; the derivation fixtures serve the others"
)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use serde_json::Value;
use station_contracts::observation::*;
use station_contracts::publication::*;
use station_newsroom::export::{self, ExportOutcome};
use station_newsroom::ingest;
use station_newsroom::publish::{self, PublishOutcome};
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339};
use station_newsroom::{Config, DATABASE_PATH, Store};

fn state_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("conformance-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(ingest::SPOOL_DIR)).unwrap();
    dir
}

fn spool(state: &Path, name: &str, observations: &[Observation]) {
    let text: String = observations
        .iter()
        .map(|o| serde_json::to_string(o).unwrap() + "\n")
        .collect();
    fs::write(state.join(ingest::SPOOL_DIR).join(name), text).unwrap();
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

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_epss_change_compares_the_score_seven_days_earlier() {
    let state = state_dir("epss-change");
    let cfg = config(&["kev", "epss"]);
    let mut store = open(&state);
    let t = now();
    spool(
        &state,
        "a.jsonl",
        &[kev("CVE-2026-0001", t - 10 * DAY, t - MINUTE, None)],
    );
    for (i, (p, ago)) in [(0.10, 8), (0.12, 7), (0.30, 1), (0.37, 0)]
        .into_iter()
        .enumerate()
    {
        spool(
            &state,
            &format!("e{i}.jsonl"),
            &[epss("CVE-2026-0001", p, t - ago * DAY - 2 * HOUR)],
        );
        ingest::ingest_spool(&mut store, &state, t).unwrap();
    }
    let p = publish_at(&cfg, &state, &mut store, t);
    let card = &p.views.vulnerabilities[0];
    assert_eq!(card.epss_probability, Some(0.37));
    let change = card.epss_change_7d.unwrap();
    assert!((change - 25.0).abs() < 1e-9, "{change}");
    let claims = read_json(&state.join(publish::EXPORT_CURRENT_PATH));
    assert!(
        claims
            .to_string()
            .contains("epss_change_7d_percentage_points"),
        "exported"
    );
}

// ---- receipts and checks -----------------------------------------------------

fn receipt(source: &str, id: &str, at: i64, outcome: CheckOutcome) -> ReceiptRecord {
    ReceiptRecord {
        locator: None,
        record_version: RECEIPT_RECORD_VERSION,
        source_id: source.into(),
        receipt_id: id.into(),
        retrieved_at: format_rfc3339(at),
        outcome,
        http_status: if outcome == CheckOutcome::NotModified {
            304
        } else {
            200
        },
        sha256: None,
        observations: Some(0),
        parser_version: Some("station-parsers/test".into()),
    }
}

#[test]
fn a_304_keeps_monitoring_fresh_without_refreshing_evidence() {
    let state = state_dir("checks");
    let cfg = config(&["cloudflare_status", "github_status"]);
    let mut store = open(&state);
    let t = now();
    let quiet = |source: &str| {
        let mut o = incident(source, "old", IncidentState::Resolved, t - 3 * HOUR);
        if let Payload::Outage(s) = &mut o.payload {
            s.update_at = format_rfc3339(t - 3 * DAY);
        }
        seal(o)
    };
    spool(
        &state,
        "a.jsonl",
        &[quiet("cloudflare_status"), quiet("github_status")],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let stale = publish_at(&cfg, &state, &mut store, t);
    assert_eq!(
        assessment_of(&stale, Scope::InternetInfrastructure).current,
        CurrentCondition::Unknown
    );

    for source in ["cloudflare_status", "github_status"] {
        let id = format!("{source}-check");
        let record = receipt(source, &id, t - MINUTE, CheckOutcome::NotModified);
        fs::write(
            state
                .join(ingest::SPOOL_DIR)
                .join(format!("{id}{}", ingest::RECEIPT_SUFFIX)),
            serde_json::to_vec(&record).unwrap(),
        )
        .unwrap();
    }
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(store.receipt_count().unwrap(), 2);
    let checks = store.load_source_checks(t).unwrap();
    assert_eq!(checks["github_status"].last_checked, Some(t - MINUTE));
    assert_eq!(checks["github_status"].last_fetched, None);
    let fresh = publish_at(&cfg, &state, &mut store, t + MINUTE);
    assert_eq!(
        assessment_of(&fresh, Scope::InternetInfrastructure).current,
        CurrentCondition::NoNewReports
    );
    // The provider's last success is still its last accepted body.
    let health = fresh
        .views
        .source_health
        .iter()
        .find(|h| h.source_id == "github_status")
        .unwrap();
    assert_eq!(health.last_success_unix, Some(t - 3 * HOUR));

    // A record whose name does not match its id is rejected, not applied.
    let record = receipt("github_status", "other", t, CheckOutcome::Unchanged);
    fs::write(
        state
            .join(ingest::SPOOL_DIR)
            .join(format!("wrong{}", ingest::RECEIPT_SUFFIX)),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    let report = ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(report.rejected.len(), 1);
}

fn assessment_of(p: &Publication, scope: Scope) -> &ScopeAssessment {
    p.views
        .conditions
        .iter()
        .find(|a| a.scope == scope)
        .unwrap()
}

// ---- public export -------------------------------------------------------------

#[test]
fn the_export_is_staged_validated_and_reports_what_is_airing() {
    let state = state_dir("export-staging");
    let cfg = config(&["kev"]);
    let mut store = open(&state);
    let t = now();
    spool(
        &state,
        "a.jsonl",
        &[kev("CVE-2026-0001", t - DAY, t - MINUTE, None)],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let p = publish_at(&cfg, &state, &mut store, t);
    // One whole generation is installed behind the site link; no staging
    // directory is left behind.
    assert!(
        fs::symlink_metadata(state.join(export::SITE_LINK))
            .unwrap()
            .is_symlink()
    );
    for entry in fs::read_dir(state.join(export::GENERATIONS_DIR)).unwrap() {
        assert!(
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with('.')
        );
    }
    let airing = read_json(&state.join(export::EXPORT_AIRING_PATH));
    assert_eq!(airing["report_id"], p.publication_id.as_str());
    assert_eq!(
        (airing["stale"].clone(), airing["status"].clone()),
        (Value::Bool(false), "current".into())
    );
    assert!(state.join(export::EXPORT_CORRECTIONS_PATH).exists());

    // When the publication runs out, the airing status says so.
    let late = p.valid_until_unix + MINUTE;
    assert_eq!(
        export::write_airing(&state, &p, late).unwrap(),
        ExportOutcome::Written
    );
    let airing = read_json(&state.join(export::EXPORT_AIRING_PATH));
    assert_eq!(
        (airing["stale"].clone(), airing["status"].clone()),
        (Value::Bool(true), "stale".into())
    );
}

// ---- corrections and rejections -----------------------------------------------

#[test]
fn corrections_name_what_they_correct_and_the_archive_keeps_them() {
    let state = state_dir("correction-archive");
    let cfg = config(&["kev"]);
    let mut store = open(&state);
    let t = now();
    let catalog = |cves: &[&str], at: i64| -> Vec<Observation> {
        cves.iter().map(|c| kev(c, t - 3 * DAY, at, None)).collect()
    };
    spool(
        &state,
        "k1.jsonl",
        &catalog(&["CVE-2026-0001", "CVE-2026-0002", "CVE-2026-0003"], t),
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let first = publish_at(&cfg, &state, &mut store, t + MINUTE);
    let t2 = t + 30 * MINUTE;
    spool(
        &state,
        "k2.jsonl",
        &catalog(&["CVE-2026-0001", "CVE-2026-0003"], t2),
    );
    ingest::ingest_spool(&mut store, &state, t2).unwrap();
    let second = publish_at(&cfg, &state, &mut store, t2 + MINUTE);
    let c = &second.views.corrections[0];
    assert_eq!(
        c.prior_publication_id.as_deref(),
        Some(first.publication_id.as_str())
    );
    assert_eq!(c.prior_revision, Some(first.revision));

    // Long after the on-air lifetime and retention, the archive still has it.
    let later = publish_at(&cfg, &state, &mut store, t2 + 40 * DAY);
    assert!(later.views.corrections.is_empty());
    let archive = store.correction_archive().unwrap();
    assert_eq!(archive.len(), 1);
    assert_eq!(archive[0].correction_id, c.correction_id);
    let exported = read_json(&state.join(export::EXPORT_CORRECTIONS_PATH));
    assert_eq!(
        exported["corrections"][0]["corrects_revision"],
        first.revision
    );
}

#[test]
fn rejected_evidence_is_recorded_with_its_reason() {
    let state = state_dir("rejections");
    let cfg = config(&["kev"]);
    let mut store = open(&state);
    let t = now();
    let mut unknown = kev("CVE-2026-0002", t - DAY, t - MINUTE, None);
    unknown.source_id = "not_registered".into();
    let unknown = seal(unknown);
    spool(
        &state,
        "a.jsonl",
        &[kev("CVE-2026-0001", t - DAY, t - MINUTE, None), unknown],
    );
    ingest::ingest_spool(&mut store, &state, t).unwrap();
    let p = publish_at(&cfg, &state, &mut store, t);
    let rejected = store.rejections(p.revision).unwrap();
    assert_eq!(rejected.len(), 1, "{rejected:?}");
    assert!(rejected[0].0.starts_with("not_registered"));
    assert_eq!(rejected[0].1, "unknown_source");
    assert_eq!(p.views.vulnerabilities.len(), 1);
}

#[test]
fn the_database_states_its_version_and_publications_are_immutable() {
    let state = state_dir("immutable");
    let cfg = config(&["kev"]);
    let mut store = open(&state);
    spool(
        &state,
        "k.jsonl",
        &[kev("CVE-2026-0001", now() - DAY, now(), None)],
    );
    ingest::ingest_spool(&mut store, &state, now()).unwrap();
    let PublishOutcome::Published(p) = publish::publish(&cfg, &state, &mut store, now()).unwrap()
    else {
        panic!("paused")
    };
    drop(store);
    let conn = rusqlite::Connection::open(state.join(DATABASE_PATH)).unwrap();
    let user_version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(user_version, 5);
    let rewrite = conn.execute(
        "UPDATE publications SET body = '{}' WHERE revision = ?1",
        [p.revision.cast_signed()],
    );
    assert!(
        rewrite
            .unwrap_err()
            .to_string()
            .contains("publications are immutable")
    );
}
