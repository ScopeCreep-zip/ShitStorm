//! Up next times against the as-aired log (docs/08 "Up next times"): over
//! blocks aired frame by frame, through a revision takeover, an urgent
//! bulletin and a revision that arrives while Up next is on air, every time the Up next page shows is the second the as-aired
//! log records its row's programme starting.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use station_contracts::publication::{BulletinItem, Publication, Scope};
use station_contracts::scene::{AiredVariant, PageBody, Substitution};

use super::aired::{FrameNotes, PageEnded, PageTracker, record};
use super::drawn::{DrawnPlan, Timeline};
use super::plan::Prepared;
use super::tests_takeover::on_air_schedule;

const FPS: u64 = 30;

/// The next revision of `p`, with `change` applied.
fn revised(p: &Publication, change: impl FnOnce(&mut Publication)) -> Publication {
    let mut next = p.clone();
    next.revision += 1;
    next.publication_id = format!("pub-{}", next.revision);
    change(&mut next);
    next
}

fn slot_start(p: &Prepared, product_id: &str) -> u64 {
    p.live
        .plan
        .scenes
        .iter()
        .find(|s| s.product_id == product_id)
        .map(|s| s.start_frame)
        .unwrap()
}

/// The page that ended was a full-screen bulletin.
fn bulletin(ended: &PageEnded) -> bool {
    let variant = if ended.variant == AiredVariant::Live {
        &ended.prepared.live
    } else {
        &ended.prepared.fallback
    };
    matches!(
        variant.plan.scenes[ended.scene].pages[ended.page].body,
        PageBody::Bulletin { .. }
    )
}

#[test]
fn every_up_next_time_is_when_its_row_airs_through_takeovers_and_a_bulletin() {
    let state = std::env::temp_dir().join(format!("station-up-next-{}", std::process::id()));
    let (schedule, on_air, first) = on_air_schedule(&state, 4 * 3600);
    let takeover = revised(&on_air, |p| p.views.news.truncate(1));
    let urgent = revised(&takeover, |p| {
        p.views.bulletins.push(BulletinItem {
            bulletin_id: "bul-up-next".into(),
            headline: "Synthetic test bulletin: example agency urges immediate update".into(),
            action: Some("Update Example Gateway to version 2.0.1.".into()),
            expires_unix: p.valid_until_unix,
            credit_ids: vec![p.credits[0].id.clone()],
            scope: Some(Scope::Enterprise),
            ..BulletinItem::default()
        });
    });
    // Arrives while an Up next page is on air: its own page stays up until
    // the takeover, but the next block, re-prepared without news, airs its
    // later scenes earlier, so the rows on screen must change.
    let quieter = revised(&urgent, |p| p.views.news.clear());

    // What each Up next row showed, by (block, slot), and where each row's
    // programme first aired.
    let mut shown: BTreeMap<(u64, usize), BTreeSet<Option<i64>>> = BTreeMap::new();
    let mut aired: BTreeMap<(u64, usize), i64> = BTreeMap::new();
    let mut started: BTreeSet<(u64, usize)> = BTreeSet::new();
    let mut tracker = PageTracker::default();
    let mut drawn = DrawnPlan::default();
    let mut bulletins = Vec::new();
    let mut takeovers = Vec::new();
    let mut log = |ended: PageEnded| {
        let is_bulletin = bulletin(&ended);
        let page = record(&ended, FPS, &BTreeMap::new()).unwrap();
        if is_bulletin {
            bulletins.push((page.block_index, page.slot_index));
        } else {
            aired
                .entry((page.block_index, page.slot_index))
                .or_insert(page.start_unix);
        }
    };
    let mut revisions = vec![
        (first, "vulnerabilities", 0, &takeover),
        (first + 1, "patch", 0, &urgent),
        (first + 1, "up-next", 2 * FPS, &quieter),
    ];
    let mut frame = schedule.get(first).unwrap().start_frame;
    let mut current = None;
    loop {
        let (index, in_block, top) = schedule.locate(frame).expect("the timeline has no gap");
        if current != Some(index) {
            current = Some(index);
            schedule.ensure_next(index);
        }
        // Stop when the last block's Up next starts: its rows were the
        // previous block's to show.
        if index == first + 2 && in_block == slot_start(&top, "up-next") {
            break;
        }
        schedule.on_air.store(frame, Ordering::Relaxed);
        if let Some(at) = revisions.iter().position(|(b, product, after, _)| {
            *b == index && in_block == slot_start(&top, product) + after
        }) {
            let (.., publication) = revisions.remove(at);
            schedule.revise(publication);
            takeovers.push(schedule.get(index).and_then(|p| p.takeover));
            // Rows not yet on air may move: what was shown for them before
            // was the timeline as it then stood.
            shown.retain(|row, _| started.contains(row));
            continue;
        }
        let next = schedule.get(index + 1);
        let layer = Arc::clone(top.layer(in_block));
        let (_, kind) = layer.variant(in_block, false);
        if let Some(ended) = tracker.observe(
            index,
            in_block,
            &layer,
            kind,
            (1, 1),
            &FrameNotes::default(),
        ) {
            log(ended);
        }
        let timeline = Timeline {
            on_air: &top,
            next: next.as_ref(),
            forced: false,
            fps: FPS,
        };
        let (plan, _) = drawn.plan(&layer, kind, None, &timeline);
        let on_screen = plan
            .scenes
            .iter()
            .flat_map(|s| s.pages.iter().map(move |p| (s, p)))
            .find(|(_, p)| p.start_frame <= in_block && in_block < p.end_frame);
        if let Some((scene, page)) = on_screen {
            started.insert((index, scene.slot_index));
            if let PageBody::UpNext { entries } = &page.body {
                for e in entries {
                    shown
                        .entry((e.block_index, e.slot_index))
                        .or_default()
                        .insert(e.starts_unix);
                }
            }
        }
        frame += 1;
    }
    if let Some(ended) = tracker.finish((1, 1)) {
        log(ended);
    }
    assert_eq!(
        takeovers,
        [
            Some(Substitution::RevisionTakeover),
            Some(Substitution::UrgentTakeover),
            Some(Substitution::RevisionTakeover)
        ]
    );
    assert!(!bulletins.is_empty(), "the bulletin aired");

    // Rows of all three blocks were shown and checked: the rest of the
    // first, the second (those not cleared by the bulletin's revision, then
    // the rest after its own Up next) and the third.
    for block in first..first + 3 {
        assert!(shown.keys().any(|row| row.0 == block), "block {block}");
    }
    for (row, times) in &shown {
        let Some(at) = aired.get(row) else {
            // The last block's rows after its Up next never aired here.
            assert_eq!(row.0, first + 2, "{row:?} never aired");
            assert!(times.iter().all(Option::is_some), "{row:?}: {times:?}");
            continue;
        };
        assert_eq!(times, &BTreeSet::from([Some(*at)]), "row {row:?}");
    }
    let _ = std::fs::remove_dir_all(&state);
}
