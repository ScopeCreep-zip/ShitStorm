//! The history view (docs/08 "History pages"): catalog windows exist only
//! where the catalog covers them and its prior window, and the station's
//! own record is written once per completed day, kept for its retention
//! and never filled before the station began.

#[expect(
    dead_code,
    reason = "these tests use the catalog fixtures; the others serve other files"
)]
mod common;

use std::fs;
use std::path::Path;

use common::*;
use station_contracts::publication::{Period, RecordUnit, Scope};
use station_newsroom::publish::{self, PublishOutcome};
use station_newsroom::timeutil::{DAY, HOUR};
use station_newsroom::{DATABASE_PATH, Store, ingest};

#[test]
fn a_young_catalog_shows_only_the_windows_it_covers() {
    let cfg = config(&["kev"]);
    let t = now();
    // The catalog opened 40 days ago with a batch, then one listing a week.
    let mut listings: Vec<_> = (0..5)
        .map(|i| kev(&format!("CVE-2026-10{i}"), t - 40 * DAY, t - HOUR, None))
        .collect();
    listings.extend((1..=5).map(|w| {
        kev(
            &format!("CVE-2026-20{w}"),
            t - w * 7 * DAY + DAY,
            t - HOUR,
            None,
        )
    }));
    let history = derive_from(&cfg, &listings, t).views.history.unwrap();
    let periods: Vec<Period> = history.periods.iter().map(|p| p.period).collect();
    // The quarter and the year would begin before the catalog did.
    assert_eq!(periods, [Period::Week, Period::Month]);
    let month = &history.periods[1];
    assert_eq!(month.kev.total, 4);
    // The month's prior window reaches the launch batch: not compared.
    assert_eq!(month.kev.prior_total, None);
    assert_eq!(history.periods[0].kev.prior_total, Some(1));
    assert_eq!(history.catalog_total, 10);
    // November is the first whole month after the 30 Oct launch; no
    // whole year has passed.
    let units: Vec<RecordUnit> = history.records.iter().map(|r| r.unit).collect();
    assert_eq!(units, [RecordUnit::Week, RecordUnit::Month]);
    assert_eq!(history.records[1].start, "2026-11-01");
    assert_eq!(history.records[1].count, 4);
}

#[test]
fn without_a_fresh_catalog_there_is_no_history() {
    let cfg = config(&["kev"]);
    let t = now();
    let stale = kev("CVE-2026-300", t - 400 * DAY, t - 25 * HOUR, None);
    assert!(derive_from(&cfg, &[stale], t).views.history.is_none());
}

fn publish_at(store: &mut Store, state: &Path, as_of: i64) {
    let cfg = config(&[]);
    match publish::publish(&cfg, state, store, as_of).unwrap() {
        PublishOutcome::Published(_) => {}
        PublishOutcome::Paused => panic!("unexpectedly paused"),
    }
}

#[test]
fn the_station_record_is_written_once_per_completed_day_and_pruned() {
    let state = Path::new(env!("CARGO_TARGET_TMPDIR")).join("newsroom-history-record");
    let _ = fs::remove_dir_all(&state);
    fs::create_dir_all(state.join(ingest::SPOOL_DIR)).unwrap();
    let mut store = Store::open(&state.join(DATABASE_PATH)).unwrap();
    let t = now();

    publish_at(&mut store, &state, t);
    let record = store.load_station_record().unwrap();
    assert_eq!(record.first_day, Some(t.div_euclid(DAY)));
    assert_eq!(record.days.len(), 0, "the first day is not complete");

    publish_at(&mut store, &state, t + 2 * DAY);
    let record = store.load_station_record().unwrap();
    let days: Vec<i64> = record.days.keys().copied().collect();
    let first = t.div_euclid(DAY);
    assert_eq!(days, [first, first + 1], "nothing before the station began");
    for held in record.days.values() {
        for scope in Scope::ALL {
            let seconds: i64 = held
                .iter()
                .filter(|(s, _, _)| *s == scope)
                .map(|(_, _, s)| s)
                .sum();
            assert_eq!(
                seconds, DAY,
                "{scope:?}: every second of the day is accounted for"
            );
        }
    }
    // Written days are not rewritten.
    assert_eq!(store.write_station_days(t + 2 * DAY).unwrap(), 0);

    assert!(store.prune_aggregates(t + 2 * DAY, 1).unwrap() > 0);
    let kept: Vec<i64> = store
        .load_station_record()
        .unwrap()
        .days
        .keys()
        .copied()
        .collect();
    assert_eq!(kept, [first + 1]);
}
