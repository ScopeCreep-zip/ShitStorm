//! Up next draws each row's start as the station fills it from its
//! timeline (docs/08 "Up next times"), on the on-air clock, and no time
//! for a row without one.

use super::common::{frame, region, renderer, single_page_plan};
use station_contracts::scene::{BlockPlan, PageBody, UpNextEntry};
use station_renderer::SAFE_RIGHT;

fn entry(title: &str, slot_index: usize, starts_unix: Option<i64>) -> UpNextEntry {
    UpNextEntry {
        title: title.into(),
        block_index: 7,
        slot_index,
        starts_unix,
    }
}

fn up_next_plan(entries: Vec<UpNextEntry>) -> BlockPlan {
    let mut plan = single_page_plan("Up next", PageBody::UpNext { entries }, &[], None);
    let scene = &mut plan.scenes[0];
    scene.product_id = "up-next".into();
    scene.template = "up-next".into();
    plan
}

/// The time column and the title column of row `index`.
fn row(image: &[u8], index: i32) -> (Vec<u8>, Vec<u8>) {
    let (top, bottom) = (300 + 76 * index - 50, 300 + 76 * index + 16);
    (
        region(image, 128, 500, top, bottom),
        region(image, 560, SAFE_RIGHT - 8, top, bottom),
    )
}

#[test]
fn up_next_draws_each_rows_own_start_and_no_time_for_an_unknown_one() {
    let mut renderer = renderer();
    let at = 1_765_000_000;
    let plan = |first: Option<i64>| {
        up_next_plan(vec![
            entry("Security on the 8s", 9, first),
            entry("Hints and tips", 10, None),
        ])
    };
    let known = plan(Some(at));
    let later = plan(Some(at + 61));
    let unknown = plan(None);
    let one_row = up_next_plan(vec![entry("Security on the 8s", 9, Some(at))]);
    let no_rows = up_next_plan(Vec::new());
    let now = known.block_start_unix.cast_signed();
    let mut draw = |plan: &BlockPlan| frame(&mut renderer, plan, 30, None, now);
    let (a, b, c) = (draw(&known), draw(&later), draw(&unknown));
    let (one, none) = (draw(&one_row), draw(&no_rows));
    // A later start changes the time, never the title.
    assert_ne!(row(&a, 0).0, row(&b, 0).0);
    assert_eq!(row(&a, 0).1, row(&b, 0).1);
    // A row without a start draws no time: its time column is as blank as
    // that of a row that is not there.
    assert_ne!(row(&a, 0).0, row(&c, 0).0);
    assert_eq!(row(&a, 1).0, row(&one, 1).0);
    assert_eq!(row(&c, 0).0, row(&none, 0).0);
}

#[test]
fn up_next_times_do_not_follow_the_clock() {
    // The same rows drawn a minute later on the clock: nothing on the rows
    // changes, since each time is the row's own start.
    let mut renderer = renderer();
    let rows = vec![entry("News desk", 6, Some(1_765_000_000))];
    let soon = up_next_plan(rows.clone());
    let mut later = up_next_plan(rows);
    later.block_start_unix += 60;
    let a = frame(&mut renderer, &soon, 30, None, 1_765_000_000);
    let b = frame(&mut renderer, &later, 30, None, 1_765_000_060);
    assert_eq!(row(&a, 0), row(&b, 0));
}
