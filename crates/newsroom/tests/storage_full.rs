//! A full database must not crash-loop the newsroom: it stops ingesting and
//! publishing, keeps the last publication on air until it expires (and says
//! so in the airing status), and resumes once space returns.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use std::fs;

use common::*;
use pipeline::Pipeline;
use station_newsroom::error::Error;
use station_newsroom::runner::{Runner, STORAGE_RETRY_MIN};
use station_newsroom::timeutil::{DAY, MINUTE};
use station_newsroom::{Store, export, ingest, publish};

/// Cap the database at `extra` pages beyond its current size.
fn cap(store: &mut Store, extra: i64) {
    let tx = store.transaction().unwrap();
    let pages: i64 = tx.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
    let _: i64 = tx
        .query_row(
            &format!("PRAGMA max_page_count = {}", pages + extra),
            [],
            |r| r.get(0),
        )
        .unwrap();
}

fn spool_catalog(p: &Pipeline, name: &str, t: i64) {
    let catalog: String = (0..3000)
        .map(|i| {
            serde_json::to_string(&kev(
                &format!("CVE-2026-{:05}", 10_000 + i),
                t - DAY,
                t,
                None,
            ))
            .unwrap()
                + "\n"
        })
        .collect();
    fs::write(p.state.join(ingest::SPOOL_DIR).join(name), catalog).unwrap();
}

#[test]
fn a_full_database_pauses_writes_keeps_the_air_and_recovers() {
    let cfg = config(&["kev"]);
    let t = now();
    let mut p = Pipeline::new("storage-full");
    let mut runner = Runner::default();
    p.deliver(&[kev("CVE-2026-0001", t - DAY, t - MINUTE, None)], t);
    let aired = p.publish(&cfg, t);

    cap(&mut p.store, 0);
    spool_catalog(&p, "big.jsonl", t);
    runner
        .step(&cfg, &p.state, &mut p.store, t + MINUTE)
        .unwrap();
    assert_eq!(
        runner.storage.retry_at,
        Some(t + MINUTE + STORAGE_RETRY_MIN)
    );
    assert!(
        p.state.join(ingest::SPOOL_DIR).join("big.jsonl").exists(),
        "kept for later, not rejected"
    );
    assert!(
        !p.state
            .join(ingest::REJECTED_DIR)
            .join("big.jsonl")
            .exists()
    );
    assert_eq!(
        publish::read_current(&p.state).unwrap().as_ref(),
        Some(&aired)
    );

    // Still full at the retry: the backoff doubles; nothing crashes.
    let retry = t + MINUTE + STORAGE_RETRY_MIN;
    runner.step(&cfg, &p.state, &mut p.store, retry).unwrap();
    assert_eq!(runner.storage.retry_at, Some(retry + 2 * STORAGE_RETRY_MIN));

    // Past its validity the publication on air is reported stale.
    let late = aired.valid_until_unix + MINUTE;
    runner.step(&cfg, &p.state, &mut p.store, late).unwrap();
    let airing: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(p.state.join(export::EXPORT_AIRING_PATH)).unwrap(),
    )
    .unwrap();
    assert_eq!(airing["status"], "stale");

    // Space returns: the delivery is ingested and a new revision published.
    cap(&mut p.store, 1_000_000);
    let resumed = late + 10 * MINUTE;
    runner.step(&cfg, &p.state, &mut p.store, resumed).unwrap();
    assert_eq!(runner.storage.retry_at, None);
    assert!(!p.state.join(ingest::SPOOL_DIR).join("big.jsonl").exists());
    let now_on_air = publish::read_current(&p.state).unwrap().unwrap();
    assert!(now_on_air.revision > aired.revision);
    assert_eq!(now_on_air.created_unix, resumed);
}

#[test]
fn only_storage_exhaustion_is_absorbed() {
    let full =
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL), None);
    assert!(Error::Sql(full).is_storage_full());
    assert!(Error::Io(std::io::Error::from_raw_os_error(28)).is_storage_full());
    let corrupt = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
        None,
    );
    assert!(!Error::Sql(corrupt).is_storage_full());
    assert!(
        !Error::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied)).is_storage_full()
    );

    let mut runner = Runner::default();
    let denied = Error::Io(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    assert!(
        runner.storage.absorb(denied, 0).is_err(),
        "other failures still end the service"
    );
    assert_eq!(runner.storage.retry_at, None);
}
