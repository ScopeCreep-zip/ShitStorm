//! The real programme source: compiled from a publication, drawn by the
//! renderer, mixed by the audio crate. No ffmpeg involved.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use station_contracts::Design;
use station_contracts::media::{AudioSource, FRAME_BYTES, FrameSource};
use station_media::controls::Controls;
use station_media::station;
use station_media::stats::Counters;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp_state(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("station-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The renderer's synthetic fixture publication, valid in 2099.
fn install_publication(state: &Path) -> i64 {
    let fixture = root().join("crates/renderer/tests/fixtures/publication.json");
    let bytes = std::fs::read(&fixture).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    std::fs::create_dir_all(state.join("publication")).unwrap();
    std::fs::write(state.join("publication/current.json"), &bytes).unwrap();
    value["created_unix"].as_i64().unwrap()
}

/// The sources of a run starting at the second `start_unix`, without a
/// wall clock, and the programme frame of the run's first tick.
fn sources(
    state: &Path,
    design: &Design,
    controls: &Arc<Controls>,
    counters: &Arc<Counters>,
    start_unix: u64,
) -> (station::StationFrames, station::StationAudio, u64) {
    station::build(
        &root(),
        state,
        design,
        (controls, counters),
        start_unix * 30,
        false,
    )
    .unwrap()
}

/// Frame `f` of the block that starts at programme frame `start`.
fn frame(source: &mut dyn FrameSource, start: u64, f: u64) -> Vec<u8> {
    let mut out = vec![0u8; FRAME_BYTES];
    source.render(start + f, &mut out);
    out
}

/// The programme ledger's scenes of the block on air, once the planner has
/// written it for `block`.
fn scenes(state: &Path, block: u64) -> Vec<(u64, u64)> {
    let path = state.join("playout/programme.json");
    for _ in 0..600 {
        if let Ok(bytes) = std::fs::read(&path) {
            let ledger: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if ledger["block_index"] == block {
                return serde_json::from_value(ledger["scenes"].clone()).unwrap();
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("no programme ledger for block {block}");
}

#[test]
fn renders_published_and_fallback_programme_and_logs_as_aired() {
    let design = Design::load(&root()).unwrap();
    let state = temp_state("programme");
    let created = install_publication(&state);
    let start_unix = u64::try_from(created).unwrap() + 60;
    let controls = Arc::new(Controls::new());
    let counters = Arc::new(Counters::default());
    let (mut frames, mut audio, start) = sources(&state, &design, &controls, &counters, start_unix);
    frame(&mut frames, start, 0);
    // The first run starts block 0 at its first second.
    let spans = scenes(&state, 0);

    // One frame inside every scene renders opaque and differs from fallback.
    let mut live = Vec::new();
    for (i, (from, to)) in spans.iter().enumerate() {
        let f = u64::midpoint(*from, *to);
        let image = frame(&mut frames, start, f);
        assert!(
            image.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
            "scene {i} not opaque",
        );
        live.push((f, image));
    }
    controls.set_force_fallback(true);
    let differing = live
        .iter()
        .filter(|(f, image)| frame(&mut frames, start, *f) != *image)
        .count();
    assert!(
        differing >= 3,
        "force-fallback changed only {differing} slots"
    );
    controls.set_force_fallback(false);

    // The music bed plays when the library has eligible tracks (fetched
    // into the checkout by tools/fetch-music.py, and verified by the same
    // loader the station uses); without any, and with no approved voice,
    // the programme audio is exact silence.
    let policy =
        station_audio::MusicPolicy::load(&root().join("production/music/policy.json")).unwrap();
    let fetched =
        !station_audio::Library::load(&root().join("production/music/catalog.json"), &policy)
            .unwrap()
            .tracks
            .is_empty();
    let mut buf = vec![1.0f32; 48_000 * 2];
    let first = start * 1_600 + 48_000 * 10;
    audio.fill(first, &mut buf);
    if fetched {
        // The bed's helper thread decodes ahead and the bed is silent until
        // it catches up (an underrun), so play on second by second, as the
        // transmitter would, until music is due and decoded.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        let mut second = 1;
        while buf.iter().all(|s| *s == 0.0) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(250));
            audio.fill(first + 48_000 * second, &mut buf);
            second += 1;
        }
        assert!(buf.iter().any(|s| *s != 0.0), "fetched music is silent");
        assert!(buf.iter().all(|s| s.abs() <= 1.0));
    } else {
        assert!(buf.iter().all(|s| *s == 0.0));
    }

    // Every page that left the air has one record, written by the planner.
    drop(frames);
    let records = as_aired(&state, spans.len());
    assert!(records.iter().all(|r| r["block_index"] == 0));
    assert!(
        records
            .iter()
            .any(|r| r["publication_id"].is_string() && r["variant"] == "live"),
        "publication not used"
    );
    assert!(records.iter().any(|r| r["variant"] == "forced_fallback"));
    // The newsroom's projection: each item a live page drew, with the
    // revision and time it last aired; nothing from fallback pages.
    let index = station_contracts::aired::AiredIndex::from_json(
        &std::fs::read_to_string(state.join(station_contracts::aired::AIRED_INDEX_PATH)).unwrap(),
    )
    .unwrap();
    assert!(!index.items.is_empty());
    for (item, aired) in &index.items {
        let last = records
            .iter()
            .rev()
            .find(|r| {
                r["variant"] == "live"
                    && r["evidence_ids"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|e| e == item)
            })
            .unwrap_or_else(|| panic!("{item} never aired live"));
        assert_eq!(last["publication_revision"], aired.publication_revision);
        assert_eq!(last["end_unix"], aired.aired_unix);
    }
    let _ = std::fs::remove_dir_all(&state);
}

/// Wait for at least `n` page records and return them.
fn as_aired(state: &Path, n: usize) -> Vec<serde_json::Value> {
    let log = state.join("playout/as-aired.jsonl");
    let read = || -> Vec<serde_json::Value> {
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    };
    // The planner writes records between compiles, which are slow in a
    // debug build.
    for _ in 0..600 {
        if read().len() >= n {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let records = read();
    assert!(records.len() >= n, "{} of {n} page records", records.len());
    records
}

#[test]
fn a_new_revision_takes_over_the_block_on_air_at_a_segment_boundary() {
    let design = Design::load(&root()).unwrap();
    let state = temp_state("revision");
    let created = install_publication(&state);
    let controls = Arc::new(Controls::new());
    let counters = Arc::new(Counters::default());
    let (mut frames, _audio, start) = sources(
        &state,
        &design,
        &controls,
        &counters,
        u64::try_from(created).unwrap() + 60,
    );
    frame(&mut frames, start, 0);
    let path = state.join("publication/current.json");
    let mut publication: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let revision = publication["revision"].as_u64().unwrap();
    publication["revision"] = (revision + 1).into();
    // A story leaves the news: a revision that only renumbers airs
    // nothing new and keeps the plan (`station::tests_takeover`
    // `a_revision_that_airs_nothing_new_keeps_the_plan_and_a_changed_one_takes_over`).
    publication["views"]["news"].as_array_mut().unwrap().pop();
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    std::fs::write(&path, serde_json::to_vec(&publication).unwrap()).unwrap();
    // The planner polls once a second; wait (holding the first frame on
    // air) until it has compiled the new revision into the block.
    for _ in 0..600 {
        frame(&mut frames, start, 0);
        if counters.revision_compiled.load(Ordering::Relaxed) == revision + 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert_eq!(
        counters.revision_on_air.load(Ordering::Relaxed),
        revision,
        "the old revision is on air until the takeover frame"
    );
    // The ledger is rewritten for the takeover: the new plan's scenes.
    let spans = scenes(&state, 0);
    for (from, to) in &spans {
        frame(&mut frames, start, u64::midpoint(*from, *to));
    }
    drop(frames);
    let records = as_aired(&state, spans.len());
    let revisions: Vec<u64> = records
        .iter()
        .filter_map(|r| r["publication_revision"].as_u64())
        .collect();
    assert_eq!(revisions.first(), Some(&revision), "{revisions:?}");
    assert_eq!(revisions.last(), Some(&(revision + 1)), "{revisions:?}");
    assert!(revisions.windows(2).all(|w| w[0] <= w[1]), "{revisions:?}");
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn without_a_publication_every_data_slot_uses_its_fallback() {
    let design = Design::load(&root()).unwrap();
    let state = temp_state("nopub");
    let controls = Arc::new(Controls::new());
    let counters = Arc::new(Counters::default());
    let (mut frames, _audio, start) = sources(&state, &design, &controls, &counters, 1_800_000_000);
    let mut out = vec![0u8; FRAME_BYTES];
    assert!(
        frames.render(start, &mut out),
        "the first frame opens the block"
    );
    assert!(!frames.render(start + 1, &mut out));
    let spans = scenes(&state, 0);
    for (from, to) in &spans {
        let image = frame(&mut frames, start, u64::midpoint(*from, *to));
        assert!(image.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }
    // The next block opens on the frame after this one's last.
    let end = spans.last().unwrap().1;
    assert!(!frames.render(start + end - 1, &mut out));
    assert!(frames.render(start + end, &mut out));
    drop(frames);
    let records = as_aired(&state, spans.len());
    assert!(records.iter().all(|r| r["publication_id"].is_null()));
    assert!(
        !state
            .join(station_contracts::aired::AIRED_INDEX_PATH)
            .exists()
    );
    let fallbacks = records
        .iter()
        .filter(|r| !r["scene_fallback"].is_null())
        .count();
    assert!(fallbacks >= 6, "only {fallbacks} pages on fallback");
    let _ = std::fs::remove_dir_all(&state);
}

/// Air the first frames of a block on a publication without urgent items,
/// then publish `urgent` as the next revision. Returns the frame (from the
/// block's start) mid-way through the conditions scene where it was
/// published, the conditions scene's frames, the frame from which the new
/// revision is on air, and the as-aired records.
fn urgent_takeover(
    name: &str,
    urgent: impl FnOnce(&mut serde_json::Value),
) -> (u64, (u64, u64), u64, Vec<serde_json::Value>) {
    let design = Design::load(&root()).unwrap();
    let state = temp_state(name);
    let created = install_publication(&state);
    let path = state.join("publication/current.json");
    let mut publication: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    publication["views"]["bulletins"] = serde_json::json!([]);
    publication["views"]["corrections"] = serde_json::json!([]);
    std::fs::write(&path, serde_json::to_vec(&publication).unwrap()).unwrap();
    let controls = Arc::new(Controls::new());
    let counters = Arc::new(Counters::default());
    let (mut frames, _audio, start) = sources(
        &state,
        &design,
        &controls,
        &counters,
        u64::try_from(created).unwrap() + 60,
    );
    frame(&mut frames, start, 0);
    // Mid-way through the conditions scene, the second in the order.
    let conditions = scenes(&state, 0)[1];
    let at = u64::midpoint(conditions.0, conditions.1);
    frame(&mut frames, start, at);
    let revision = publication["revision"].as_u64().unwrap();
    publication["revision"] = (revision + 1).into();
    urgent(&mut publication);
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    std::fs::write(&path, serde_json::to_vec(&publication).unwrap()).unwrap();
    for _ in 0..600 {
        frame(&mut frames, start, at);
        if counters.revision_compiled.load(Ordering::Relaxed) == revision + 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let mut first_new = None;
    for f in at + 1..conditions.1 + 3600 {
        frame(&mut frames, start, f);
        if counters.revision_on_air.load(Ordering::Relaxed) == revision + 1 {
            first_new = Some(f);
            break;
        }
    }
    let first_new = first_new.expect("the new revision never aired");
    frame(&mut frames, start, first_new + 3600);
    drop(frames);
    let records = as_aired(&state, 3);
    let _ = std::fs::remove_dir_all(&state);
    (at, conditions, first_new, records)
}

#[test]
fn a_new_urgent_bulletin_takes_over_within_a_second_not_at_the_next_page() {
    let (at, _, first_new, records) = urgent_takeover("bulletin", |p| {
        p["views"]["bulletins"] = serde_json::json!([{
            "bulletin_id": "new-bulletin", "headline": "Synthetic urgent bulletin",
            "action": null, "expires_unix": 4_071_060_000_i64, "credit_ids": ["cert"],
            "scope": "enterprise",
        }]);
    });
    // The planner compiles from two seconds ahead, in whole seconds.
    assert!(first_new < at + 4 * 30, "took over at {first_new}");
    let takeover = records
        .iter()
        .find(|r| r["start_frame"] == first_new)
        .expect("a record for the takeover");
    assert_eq!(takeover["substitutions"][0], "urgent_takeover");
}

#[test]
fn a_new_correction_takes_over_at_the_next_page_boundary() {
    let (at, conditions, first_new, records) = urgent_takeover("correction", |p| {
        p["views"]["corrections"] = serde_json::json!([{
            "correction_id": "new-correction", "withdrawn": "An earlier report was wrong.",
            "replacement": "The corrected report.", "issued_unix": 4_071_037_200_i64,
            "credit_ids": ["wire"],
        }]);
    });
    // Not mid-page: at the next page boundary inside the conditions
    // scene (the Local Forecast page leads it), which the record below
    // confirms is a page start.
    assert!(
        first_new > at && first_new <= conditions.1,
        "took over at {first_new} ({conditions:?})"
    );
    let boundary = records
        .iter()
        .any(|r| r["start_frame"] == first_new && r["substitutions"][0] == "urgent_takeover");
    assert!(boundary, "{records:?}");
}
