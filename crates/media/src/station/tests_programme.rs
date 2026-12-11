//! The programme timeline: blocks follow each other with no gap, a
//! revision takes over at a scene boundary, a restart resumes the scene on
//! air, and a wall-clock step moves only the next block's Unix second.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use station_contracts::scene::Substitution;

use super::ledger::{self, Ledger};
use super::schedule::{PUBLICATION_PATH, Schedule, WallClock};
use super::tests_takeover::{inputs, on_air_schedule, repo};
use crate::stats::Counters;

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("station-{name}-{}", std::process::id()))
}

#[test]
fn a_takeover_keeps_the_scenes_before_it_and_the_next_block_follows_the_new_end() {
    let state = temp("programme-takeover");
    let (schedule, on_air, block) = on_air_schedule(&state, 1800);
    let old = schedule.get(block).unwrap();
    let next = schedule.get(block + 1).unwrap();
    assert_eq!(next.start_frame, old.end_frame(), "no gap, no overlap");
    assert_eq!(next.start_unix(), old.start_unix() + old.frames() / 30);

    let mut changed = on_air.clone();
    changed.revision += 1;
    changed.publication_id = format!("pub-{}", changed.revision);
    changed.views.news.truncate(1);
    schedule.revise(&changed);
    let taken = schedule.get(block).unwrap();
    assert_eq!(taken.takeover, Some(Substitution::RevisionTakeover));
    let (old_spans, new_spans) = (old.scene_spans(), taken.scene_spans());
    let at = new_spans
        .iter()
        .position(|s| s.0 == taken.swap_frame)
        .expect("the takeover frame is a scene start of the new plan");
    assert!(
        old_spans.iter().any(|s| s.0 == taken.swap_frame),
        "and of the old"
    );
    assert_eq!(
        old_spans[..at],
        new_spans[..at],
        "scenes before it unchanged"
    );
    assert!(taken.swap_frame > 30, "after the frame on air");
    let next = schedule.get(block + 1).unwrap();
    assert_eq!(
        next.start_frame,
        taken.end_frame(),
        "the next block follows"
    );
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn a_restart_resumes_the_scene_on_air_and_one_after_the_block_starts_the_next() {
    let state = temp("programme-restart");
    let (schedule, _, block) = on_air_schedule(&state, 1800);
    schedule.record(block);
    let before = schedule.get(block).unwrap();
    let spans = before.scene_spans();
    let fps = schedule.inputs.fps;
    drop(schedule);

    // Restart one second into the fourth scene.
    let now = before.start_unix() + spans[3].0 / fps + 1;
    let start = ledger::start(Ledger::read(&state).as_ref(), now * fps, fps);
    let again = Schedule::new(inputs(&state), None, Arc::new(Counters::default()));
    again.boot(&start);
    let (index, frame, resumed) = again.locate(start.first_frame).unwrap();
    assert_eq!(index, block);
    assert_eq!(frame, (now - before.start_unix()) * fps);
    assert_eq!(resumed.start_frame, before.start_frame);
    assert_eq!(resumed.scene_spans()[..4], spans[..4], "the scene on air");

    // Restart after the block has ended: the next block starts now.
    let now = before.start_unix() + before.frames() / fps + 5;
    let start = ledger::start(Ledger::read(&state).as_ref(), now * fps, fps);
    assert_eq!(start.block_index, block + 1);
    assert_eq!(start.first_frame, now * fps);
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn a_wall_clock_step_moves_the_next_blocks_second_never_its_frame() {
    let state = temp("programme-utc");
    let _ = std::fs::remove_dir_all(&state);
    let text =
        std::fs::read_to_string(repo().join("crates/products/tests/fixtures/live-rev2678.json"))
            .unwrap();
    let path = state.join(PUBLICATION_PATH);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    let inputs = inputs(&state);
    let fps = inputs.fps;
    let start_unix = 1_765_000_000;
    let wall_ms = Arc::new(AtomicU64::new(start_unix * 1000 + 1000));
    let wall: WallClock = {
        let wall_ms = Arc::clone(&wall_ms);
        Box::new(move || Duration::from_millis(wall_ms.load(Ordering::Relaxed)))
    };
    let counters = Arc::new(Counters::default());
    let schedule = Schedule::new(inputs, Some(wall), Arc::clone(&counters));
    let start = ledger::start(None, start_unix * fps, fps);
    schedule
        .on_air
        .store(start.first_frame + fps, Ordering::Relaxed);
    let current = schedule.boot(&start);
    let nominal = start_unix + current.frames() / fps;

    schedule.keep_next_prepared();
    let next = schedule.get(1).unwrap();
    assert_eq!(
        (next.start_frame, next.start_unix()),
        (current.end_frame(), nominal)
    );
    assert!(!next.resynced);

    // The clock steps an hour forward: the next block starts at the
    // clock's second, on the same programme frame.
    wall_ms.fetch_add(3_600_000, Ordering::Relaxed);
    schedule.keep_next_prepared();
    let next = schedule.get(1).unwrap();
    assert_eq!(next.start_frame, current.end_frame());
    assert_eq!(next.start_unix(), nominal + 3600);
    assert!(next.resynced);
    assert_eq!(counters.clock_offset_ms.load(Ordering::Relaxed), 3_600_000);
    // The block on air is untouched.
    assert!(Arc::ptr_eq(&schedule.get(0).unwrap(), &current));
    let _ = std::fs::remove_dir_all(Path::new(&state));
}
