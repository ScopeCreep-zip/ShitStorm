//! Up next lists what airs next in the order it airs, with no clock
//! times: blocks last what their content needs (docs/08 "Content sets the
//! pace"), so a time printed ahead would be a guess.

use super::common::{frame, region, renderer, single_page_plan};
use station_contracts::scene::{BlockPlan, PageBody, UpNextEntry};
use station_renderer::SAFE_RIGHT;

fn entries() -> PageBody {
    PageBody::UpNext {
        entries: vec![
            UpNextEntry {
                title: "Security on the 8s".into(),
            },
            UpNextEntry {
                title: "Current conditions".into(),
            },
        ],
    }
}

/// The up-next page alone in its scene, or second after a tip that holds
/// the first 300 frames.
fn up_next_plan(second: bool) -> BlockPlan {
    let mut plan = single_page_plan("Up next", entries(), &[], None);
    let scene = &mut plan.scenes[0];
    scene.product_id = "up-next".into();
    scene.template = "up-next".into();
    scene.end_frame = 600;
    let mut page = scene.pages[0].clone();
    page.end_frame = 600;
    if second {
        let mut tip = page.clone();
        tip.body = PageBody::Tip {
            display: None,
            heading: "A tip".into(),
            text: "Keep software updated.".into(),
        };
        tip.end_frame = 300;
        page.start_frame = 300;
        scene.pages = vec![tip, page];
    } else {
        scene.pages = vec![page];
    }
    plan
}

/// The rows of the schedule, below the column header and above the footer.
const ROWS: (i32, i32) = (300, 700);

#[test]
fn up_next_draws_no_clock_times() {
    // The same entries, a minute later on the clock: nothing on the rows
    // changes.
    let mut renderer = renderer();
    let soon = up_next_plan(false);
    let mut later = up_next_plan(false);
    later.block_start_unix += 60;
    let a = frame(
        &mut renderer,
        &soon,
        330,
        None,
        soon.block_start_unix.cast_signed(),
    );
    let b = frame(
        &mut renderer,
        &later,
        330,
        None,
        later.block_start_unix.cast_signed(),
    );
    assert_eq!(
        region(&a, 128, SAFE_RIGHT - 8, ROWS.0, ROWS.1),
        region(&b, 128, SAFE_RIGHT - 8, ROWS.0, ROWS.1)
    );
}

#[test]
fn only_the_first_page_marks_its_first_row_next() {
    let mut renderer = renderer();
    let first = up_next_plan(false);
    let second = up_next_plan(true);
    let now = first.block_start_unix.cast_signed();
    let a = frame(&mut renderer, &first, 330, None, now);
    let b = frame(&mut renderer, &second, 330, None, now);
    // The order column of the first row reads NEXT on the first page and
    // THEN on a later one; the titles are the same.
    let first_row = (ROWS.0, ROWS.0 + 60);
    assert_ne!(
        region(&a, 128, 390, first_row.0, first_row.1),
        region(&b, 128, 390, first_row.0, first_row.1)
    );
    assert_eq!(
        region(&a, 400, SAFE_RIGHT - 8, ROWS.0, ROWS.1),
        region(&b, 400, SAFE_RIGHT - 8, ROWS.0, ROWS.1)
    );
}
