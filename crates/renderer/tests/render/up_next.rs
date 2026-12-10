//! Up next shows scheduled start times only. A "starts in" countdown drawn
//! once for the whole page was true for its first frame alone (it read
//! 0:30 five seconds before the start); the times count from the scene's
//! start, so a page that does not open its scene shows the same times.

use super::common::{frame, region, renderer, single_page_plan};
use station_contracts::scene::{BlockPlan, PageBody, UpNextEntry};
use station_renderer::SAFE_RIGHT;

fn entries() -> PageBody {
    PageBody::UpNext {
        entries: vec![
            UpNextEntry {
                title: "Security on the 8s".into(),
                starts_in_seconds: 30,
            },
            UpNextEntry {
                title: "Current conditions".into(),
                starts_in_seconds: 158,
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
fn up_next_draws_no_countdown_column() {
    // The same start times, one minute further off: a countdown column
    // would differ, the times and titles do not.
    let mut renderer = renderer();
    let soon = up_next_plan(false);
    let mut later = up_next_plan(false);
    later.block_start_unix -= 60;
    if let PageBody::UpNext { entries } = &mut later.scenes[0].pages[0].body {
        for e in entries {
            e.starts_in_seconds += 60;
        }
    }
    let now = soon.block_start_unix.cast_signed();
    let a = frame(&mut renderer, &soon, 330, None, now);
    let b = frame(&mut renderer, &later, 330, None, now);
    assert_eq!(
        region(&a, 128, SAFE_RIGHT - 8, ROWS.0, ROWS.1),
        region(&b, 128, SAFE_RIGHT - 8, ROWS.0, ROWS.1)
    );
}

#[test]
fn start_times_count_from_the_scene_not_the_page() {
    let mut renderer = renderer();
    let alone = up_next_plan(false);
    let after_tip = up_next_plan(true);
    let now = alone.block_start_unix.cast_signed();
    let a = frame(&mut renderer, &alone, 330, None, now);
    let b = frame(&mut renderer, &after_tip, 330, None, now);
    // The start-time column, left of the titles.
    assert_eq!(
        region(&a, 128, 390, ROWS.0, ROWS.1),
        region(&b, 128, 390, ROWS.0, ROWS.1)
    );
}
