//! Takeovers, page expiry, the drawn-items as-aired record, speech
//! withdrawal, the ticker credit and the speech lookahead.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use station_audio::{SpeechBus, SpeechClip};
use station_contracts::publication::{NewsItem, Publication};
use station_contracts::scene::{AiredVariant, PageBody, Substitution};
use station_narration::SpeechCache;
use station_narration::tts::KeyParams;

use super::aired::{FrameNotes, PageTracker, record};
use super::drawn::{DrawnPlan, Timeline};
use super::plan::{Prepared, Variant, expired_pages};
use super::schedule::{Inputs, PUBLICATION_PATH, Schedule};
use super::tests::{BLOCK, BLOCK_SAMPLES, SPF, START_FRAME, cue, plan, prepared, variant};

fn records(
    p: &Arc<Prepared>,
    frames: std::ops::Range<u64>,
) -> Vec<station_contracts::scene::AiredPage> {
    let mut tracker = PageTracker::default();
    let mut ended = Vec::new();
    for frame in frames {
        let layer = Arc::clone(p.layer(frame));
        let (_, kind) = layer.variant(frame, false);
        ended.extend(tracker.observe(BLOCK, frame, &layer, kind, (1, 1), &FrameNotes::default()));
    }
    ended.extend(tracker.finish((1, 1)));
    ended
        .iter()
        .map(|e| record(e, 30, &BTreeMap::new()).unwrap())
        .collect()
}

#[test]
fn a_takeover_cuts_the_old_page_and_is_logged_on_the_first_new_page() {
    let old = Arc::new(prepared(Some(1), &[&[0, 900, 1800]], vec![], u64::MAX));
    let mut new = prepared(Some(2), &[&[0, 600, 1200, 1800]], vec![], u64::MAX);
    new.swap_frame = 1200;
    new.before = Some(Arc::clone(&old));
    new.takeover = Some(Substitution::UrgentTakeover);
    let pages = records(&Arc::new(new), 0..1800);
    let spans: Vec<_> = pages
        .iter()
        .map(|p| (p.start_frame, p.end_frame, p.publication_revision))
        .collect();
    assert_eq!(
        spans,
        vec![
            (0, 900, Some(1)),
            (900, 1200, Some(1)),
            (1200, 1800, Some(2))
        ]
    );
    assert_eq!(pages[2].substitutions, vec![Substitution::UrgentTakeover]);
    assert_eq!(pages[1].substitutions, []);
}

#[test]
fn an_expired_page_airs_its_fallback_from_its_own_boundary() {
    let mut live = plan(Some(1), &[&[0, 300, 600, 900]]);
    // Starts at 4,210: expired by then. The page after it is still valid.
    live.scenes[0].pages[1].expires_unix = Some(4_210);
    live.scenes[0].pages[2].expires_unix = Some(4_300);
    let ranges = expired_pages(&live, 30);
    assert_eq!(ranges, vec![(300, 600)]);
    let mut p = Prepared::new(
        variant(live, vec![]),
        variant(plan(None, &[&[0, 900]]), vec![]),
        u64::MAX,
        (START_FRAME, SPF),
    );
    p.expired_pages = ranges;
    assert_eq!(p.variant(299, false).1, AiredVariant::Live);
    assert_eq!(p.variant(300, false).1, AiredVariant::ExpiredFallback);
    assert_eq!(p.variant(600, false).1, AiredVariant::Live);
    let pages = records(&Arc::new(p), 0..900);
    let expired: Vec<_> = pages
        .iter()
        .filter(|r| r.substitutions.contains(&Substitution::PageExpired))
        .map(|r| (r.start_frame, r.end_frame, r.publication_id.is_none()))
        .collect();
    assert_eq!(expired, vec![(300, 600, true)]);
}

fn news(n: usize) -> PageBody {
    let items: Vec<NewsItem> = (0..n)
        .map(|i| {
            serde_json::from_value(serde_json::json!({
                "story_id": format!("s{i}"), "title": format!("Story {i}"),
                "cve_ids": [], "published_unix": null, "credit_ids": ["c"],
            }))
            .unwrap()
        })
        .collect();
    PageBody::News { items }
}

#[test]
fn only_the_items_a_page_actually_drew_are_logged_as_aired() {
    let mut live = plan(Some(1), &[&[0, 600]]);
    live.scenes[0].pages[0].body = news(8);
    live.scenes[0].pages[0].evidence_ids = (0..8).map(|i| format!("news:s{i}")).collect();
    // The template draws six; two show as "+2 MORE".
    let p = Arc::new(Prepared::new(
        Variant::new(live, vec![], |_, _| 6),
        variant(plan(None, &[&[0, 600]]), vec![]),
        u64::MAX,
        (START_FRAME, SPF),
    ));
    let page = &records(&p, 0..600)[0];
    assert_eq!((page.items, page.items_drawn), (8, 6));
    assert_eq!(page.evidence_ids.len(), 6);
    assert_eq!(
        page.evidence_ids.last().map(String::as_str),
        Some("news:s5")
    );
    let mut history = station_products::AiredHistory::default();
    history.add_as_aired(&serde_json::to_string(page).unwrap());
    assert!(history.last_aired("news:s5").is_some());
    assert_eq!(
        history.last_aired("news:s6"),
        None,
        "not drawn, not cooling down"
    );
    let next = p.live.drawn_plan();
    assert_eq!(next.scenes[0].pages[0].evidence_ids.len(), 6);
}

#[test]
fn the_record_carries_versions_speech_music_and_substitutions() {
    let cues = vec![
        cue(10, 30, "news.story", "Voiced"),
        cue(100, 30, "news.story", "Silent"),
    ];
    let p = prepared(Some(3), &[&[0, 300]], cues, u64::MAX);
    *p.test_loaded() = vec![
        Some(SpeechClip {
            start: BLOCK * BLOCK_SAMPLES + 10 * SPF,
            samples: Arc::from(vec![0.1f32; 100]),
        }),
        None,
    ];
    p.publish_clips();
    let p = Arc::new(p);
    let mut tracker = PageTracker::default();
    for frame in 0..300 {
        let notes = FrameNotes {
            music: Some((
                4,
                "local-forecast",
                "Music: \"Local Forecast\" by Kevin MacLeod",
            )),
            credit_in_ticker: true,
        };
        assert!(
            tracker
                .observe(BLOCK, frame, &p, AiredVariant::Live, (1, 1), &notes)
                .is_none()
        );
    }
    let manifests = BTreeMap::from([("assets/manifest.json".to_string(), "ab".repeat(32))]);
    let page = record(&tracker.finish((1, 1)).unwrap(), 30, &manifests).unwrap();
    assert_eq!(page.spoken, vec!["Voiced"]);
    assert_eq!(page.captions, vec!["Voiced", "Silent"]);
    assert_eq!(page.speech_template_ids, vec!["news.story"]);
    assert_eq!(page.substitutions, vec![Substitution::SpeechMissing]);
    assert_eq!(page.template, "t");
    assert_eq!(page.scene_sha256.len(), 64);
    assert_eq!(page.manifest_sha256, manifests);
    assert_eq!(page.music.len(), 1);
    let music = &page.music[0];
    assert_eq!(music.track_id, "local-forecast");
    assert!(music.credit_in_ticker);
}

#[test]
fn speech_still_sounding_at_a_takeover_fades_out_to_end_there() {
    let base = BLOCK * BLOCK_SAMPLES;
    let old = prepared(Some(1), &[&[0, 600], &[600, 1200]], vec![], u64::MAX);
    *old.test_loaded() = vec![Some(SpeechClip {
        start: base + 590 * SPF,
        samples: Arc::from(vec![0.5f32; usize::try_from(30 * SPF).unwrap()]),
    })];
    old.publish_clips();
    let mut new = prepared(Some(2), &[&[0, 600], &[600, 1200]], vec![], u64::MAX);
    new.swap_frame = 600;
    new.before = Some(Arc::new(old));
    new.publish_clips();
    let clips = new.clips();
    assert_eq!(clips.len(), 1);
    let faded = &clips[0];
    assert_eq!(faded.start + faded.samples.len() as u64, base + 600 * SPF);
    assert!((faded.samples[0] - 0.5).abs() < 1e-6);
    assert!(faded.samples.last().unwrap().abs() < 0.001);
}

#[test]
fn the_ticker_carries_the_music_credit_and_is_rebuilt_only_on_change() {
    let p = Arc::new(prepared(Some(1), &[&[0, 600]], vec![], u64::MAX));
    let timeline = Timeline {
        on_air: &p,
        next: None,
        forced: false,
        fps: 30,
    };
    let mut drawn = DrawnPlan::default();
    let (plan, on) = drawn.plan(&p, AiredVariant::Live, None, &timeline);
    assert!(!on && plan.ticker.is_empty());
    let music = Some((1, "t", "Music: \"T\" by A (CC0)"));
    let (plan, on) = drawn.plan(&p, AiredVariant::Live, music, &timeline);
    assert!(on);
    assert_eq!(plan.ticker, vec!["Music: \"T\" by A (CC0)"]);
    let first = std::ptr::from_ref(plan);
    let (again, _) = drawn.plan(&p, AiredVariant::Live, music, &timeline);
    assert_eq!(
        std::ptr::from_ref(again),
        first,
        "same plan and track: reused"
    );
    let (fallback, _) = drawn.plan(&p, AiredVariant::ForcedFallback, music, &timeline);
    assert!(fallback.publication_id.is_none());
}

pub(super) fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Planner inputs on the repository's configuration with a scratch state.
pub(super) fn inputs(state: &Path) -> Inputs {
    let config = repo();
    let design = station_contracts::Design::load(&config).unwrap();
    let fps = u64::from(design.flavor.fps);
    Inputs {
        station: station_products::Station::load(&config).unwrap(),
        speaker: station_narration::Station::load(&config.join(station_narration::STATION_PATH))
            .unwrap(),
        catalog: station_narration::Catalog::load(&config.join(station_narration::CATALOG_PATH))
            .unwrap(),
        lexicon: station_narration::Lexicon::load(&config.join(station_narration::LEXICON_PATH))
            .unwrap(),
        timebase: station_narration::Timebase {
            sample_rate: 48_000,
            fps_num: 30,
            fps_den: 1,
        },
        speech: Some(SpeechCache::new(state, KeyParams::load(&config).unwrap())),
        state: state.to_path_buf(),
        fps,
        layout: Mutex::new(station_renderer::Layout::new(&config).unwrap()),
        manifests: BTreeMap::new(),
        bus: Mutex::new(SpeechBus::new(-18.0)),
        design,
    }
}

#[test]
fn sentences_are_queued_only_within_the_lookahead_with_their_speech_plan() {
    let state = std::env::temp_dir().join(format!("station-lookahead-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let inputs = inputs(&state);
    let cues = vec![
        cue(10 * 30, 60, "news.story", "Soon on air."),
        cue(100 * 30, 60, "news.story", "Later on air."),
    ];
    let p = prepared(Some(9), &[&[0, 1800, 18_000]], cues, u64::MAX);
    let lookahead = 60 * 48_000;
    inputs.enqueue_speech(&p, 0, lookahead);
    let requests: Vec<serde_json::Value> = std::fs::read_dir(state.join("speech/requests"))
        .unwrap()
        .flatten()
        .map(|e| serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap())
        .collect();
    assert_eq!(requests.len(), 1, "only the sentence inside 60 s");
    let request = &requests[0];
    assert_eq!(request["spoken"], "Soon on air.");
    let plan = &request["plan"];
    assert_eq!(plan["publication_id"], "pub");
    assert_eq!(plan["product_id"], "p0");
    assert_eq!(plan["page_index"], 0);
    assert_eq!(plan["evidence_ids"][0], "news:0-0");
    assert_eq!(plan["deadline_unix"], 4_200 + 10);
    assert_eq!(plan["template_ids"][0], "news.story");
    // As air moves on, the later sentence comes inside the window.
    inputs.enqueue_speech(&p, 50 * 48_000, 50 * 48_000 + lookahead);
    assert_eq!(
        std::fs::read_dir(state.join("speech/requests"))
            .unwrap()
            .count(),
        2
    );
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn caption_parts_follow_the_measured_clip_once_it_loads() {
    let state = std::env::temp_dir().join(format!("station-retime-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let inputs = inputs(&state);
    let mut spoken = cue(30, 600, "news.story", "First part of a long sentence.");
    spoken.caption_parts = vec![station_contracts::scene::CaptionPart {
        start_sample: spoken.start_sample + 48_000 * 2,
        text: "Second part of it.".into(),
    }];
    let compiled_switch = spoken.caption_parts[0].start_sample;
    let p = prepared(Some(1), &[&[0, 1800]], vec![spoken.clone()], u64::MAX);
    let live = &p.live;
    let first = spoken.caption.clone();
    let second = "Second part of it.".to_string();
    assert_eq!(p.caption_at(live, compiled_switch).as_ref(), Some(&second));

    // A 12-second clip: the parts spread across the speech actually heard.
    let cache = inputs.speech.as_ref().unwrap();
    std::fs::create_dir_all(&cache.dir).unwrap();
    let clip = vec![0.1f32; 12 * 48_000];
    let wav = station_audio::pcm::wav16_bytes(48_000, 1, &clip);
    std::fs::write(
        cache.dir.join(format!("{}.wav", cache.key_for(&spoken))),
        wav,
    )
    .unwrap();
    inputs.load_clips(&p);
    let switch = (spoken.start_sample..spoken.end_sample)
        .step_by(480)
        .find(|s| p.caption_at(live, *s).as_ref() == Some(&second))
        .unwrap();
    assert!(
        switch > compiled_switch + 48_000,
        "{switch} vs {compiled_switch}"
    );
    assert_eq!(p.caption_at(live, compiled_switch).as_ref(), Some(&first));
    // The fallback variant's captions are never re-timed.
    assert_eq!(p.caption_at(&p.fallback, compiled_switch), None);
    let _ = std::fs::remove_dir_all(&state);
}

/// A schedule over the pod's revision 2678 (`live-rev2678.json`), with
/// `valid_for` seconds of validity from the start of the block on air (the
/// first block, a minute after the revision) and that block and the next
/// prepared. Returns the block on air.
pub(super) fn on_air_schedule(state: &Path, valid_for: i64) -> (Schedule, Publication, u64) {
    let _ = std::fs::remove_dir_all(state);
    let text =
        std::fs::read_to_string(repo().join("crates/products/tests/fixtures/live-rev2678.json"))
            .unwrap();
    let mut publication: Publication = serde_json::from_str(&text).unwrap();
    let inputs = inputs(state);
    let start_unix = publication.created_unix.cast_unsigned() + 60;
    publication.valid_until_unix = start_unix.cast_signed() + valid_for;
    let path = state.join(PUBLICATION_PATH);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&publication).unwrap()).unwrap();
    let start = super::ledger::start(None, start_unix * inputs.fps, inputs.fps);
    let schedule = Schedule::new(inputs, None, Arc::new(crate::stats::Counters::default()));
    schedule
        .on_air
        .store(start.first_frame + 30, std::sync::atomic::Ordering::Relaxed);
    schedule.boot(&start);
    schedule.ensure_next(start.block_index);
    (schedule, publication, start.block_index)
}

/// The next revision of `p`, twenty seconds later: new stamps, a later
/// last success for one source, the same content.
fn refreshed(p: &Publication) -> Publication {
    let mut next = p.clone();
    next.revision += 1;
    next.publication_id = format!("pub-{}", next.revision);
    next.created_unix += 20;
    next.valid_until_unix += 20;
    let health = &mut next.views.source_health[0];
    health.last_success_unix = Some(health.last_success_unix.unwrap_or(0) + 20);
    next
}

#[test]
fn a_revision_that_airs_nothing_new_keeps_the_plan_and_a_changed_one_takes_over() {
    let state = std::env::temp_dir().join(format!("station-kept-{}", std::process::id()));
    // Valid through both blocks, about 17 minutes each.
    let (schedule, on_air, block) = on_air_schedule(&state, 3600);
    let (current, next) = (
        schedule.get(block).unwrap(),
        schedule.get(block + 1).unwrap(),
    );

    let same = refreshed(&on_air);
    schedule.revise(&same);
    assert!(Arc::ptr_eq(&schedule.get(block).unwrap(), &current));
    assert!(Arc::ptr_eq(&schedule.get(block + 1).unwrap(), &next));

    let mut changed = refreshed(&same);
    changed.views.news.clear();
    schedule.revise(&changed);
    let taken = schedule.get(block).unwrap();
    assert!(!Arc::ptr_eq(&taken, &current));
    assert_eq!(taken.takeover, Some(Substitution::RevisionTakeover));
    assert_eq!(taken.live.plan.publication_revision, Some(changed.revision));
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn a_plan_that_lapses_inside_its_block_is_compiled_again_from_the_same_content() {
    let state = std::env::temp_dir().join(format!("station-lapse-{}", std::process::id()));
    let (schedule, on_air, block) = on_air_schedule(&state, 300);
    let current = schedule.get(block).unwrap();
    let same = refreshed(&on_air);
    schedule.revise(&same);
    let taken = schedule.get(block).unwrap();
    assert!(!Arc::ptr_eq(&taken, &current));
    assert_eq!(taken.live.plan.publication_revision, Some(same.revision));
    let _ = std::fs::remove_dir_all(&state);
}
