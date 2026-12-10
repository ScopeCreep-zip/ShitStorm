//! Cache pins, request withdrawal and speech plans, with the fake engine.
#![cfg(unix)]

mod support;

use std::collections::BTreeSet;

use station_narration::SpeechCache;
use station_narration::tts::{
    CACHE_DIR, Outcome, PINS_PATH, SpeechPlan, cache_key, enqueue, withdraw, write_pins,
};
use support::{Rig, Setup, cue, repo};

#[test]
fn eviction_never_removes_a_clip_pinned_by_the_active_rundown() {
    // Each clip is about 86 kB; allow two.
    let rig = Rig::new(&Setup {
        max_cache_bytes: 200_000,
        ..Setup::default()
    });
    let worker = rig.worker();
    let p = worker.params();
    let texts = ["Oldest pinned.", "Middle.", "Newest."];
    let file = |t: &str| format!("{}.wav", cache_key(t, p));
    for (n, t) in texts[..2].iter().enumerate() {
        enqueue(&rig.state(), p, &cue(t, 480_000), None, 0, 16).unwrap();
        let _ = worker.run_once();
        let f = std::fs::File::options()
            .append(true)
            .open(rig.state().join(CACHE_DIR).join(file(t)))
            .unwrap();
        let ago = std::time::Duration::from_secs(500 - 100 * n as u64);
        f.set_modified(std::time::SystemTime::now() - ago).unwrap();
    }
    let pinned: BTreeSet<String> = [cache_key(texts[0], p)].into();
    write_pins(&rig.state(), &pinned).unwrap();
    assert!(rig.state().join(PINS_PATH).is_file());
    enqueue(&rig.state(), p, &cue(texts[2], 480_000), None, 0, 16).unwrap();
    let _ = worker.run_once();
    let mut want = vec![file(texts[0]), file(texts[2])];
    want.sort();
    assert_eq!(
        rig.cached_files(),
        want,
        "the older unpinned clip went, not the pinned one"
    );
}

#[test]
fn a_superseded_request_is_withdrawn_before_synthesis() {
    let rig = Rig::new(&Setup::default());
    let worker = rig.worker();
    let p = worker.params();
    enqueue(&rig.state(), p, &cue("Stale claim.", 480_000), None, 1, 16).unwrap();
    enqueue(
        &rig.state(),
        p,
        &cue("Current claim.", 480_000),
        None,
        1,
        16,
    )
    .unwrap();
    assert_eq!(rig.pending(), 2);
    assert!(withdraw(&rig.state(), &cache_key("Stale claim.", p)).unwrap());
    assert!(!withdraw(&rig.state(), &cache_key("Stale claim.", p)).unwrap());
    assert!(!withdraw(&rig.state(), "../escape").unwrap(), "not a key");
    let served: Vec<String> = worker.run_once().into_iter().map(|(k, _)| k).collect();
    assert_eq!(served, vec![cache_key("Current claim.", p)]);
}

fn plan(deadline_unix: i64, voice: &str, model: &str) -> SpeechPlan {
    SpeechPlan {
        publication_id: Some("pub-1".into()),
        revision: Some(4),
        product_id: "news".into(),
        page_index: 2,
        evidence_ids: vec!["news:story-1".into()],
        template_ids: vec!["news.story".into()],
        voice: voice.into(),
        model_sha256: model.into(),
        deadline_unix,
    }
}

#[test]
fn planned_requests_are_served_earliest_air_first_and_only_for_the_served_voice() {
    let rig = Rig::new(&Setup::default());
    let worker = rig.worker();
    let p = worker.params().clone();
    let (voice, model) = (p.voice.as_str(), p.model_sha256.as_str());
    let texts = ["Airs third.", "Airs first.", "Airs second.", "Other voice."];
    let deadlines = [300, 100, 200, 50];
    for (t, d) in texts.iter().zip(deadlines) {
        let planned = if t.starts_with("Other") {
            plan(d, "someone-else", model)
        } else {
            plan(d, voice, model)
        };
        enqueue(&rig.state(), &p, &cue(t, 480_000), Some(&planned), 1, 16).unwrap();
    }
    let request: serde_json::Value = serde_json::from_slice(
        &std::fs::read(
            rig.state()
                .join("speech/requests")
                .join(format!("{}.json", cache_key(texts[1], &p))),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(request["plan"]["evidence_ids"][0], "news:story-1");
    assert_eq!(request["plan"]["publication_id"], "pub-1");
    let outcomes = worker.run_once();
    assert!(outcomes.iter().any(|(_, o)| matches!(
        o,
        Outcome::InvalidRequest("planned voice or model is not the one served")
    )));
    let order = std::fs::read_to_string(rig.dir.join("order.log")).unwrap();
    assert_eq!(
        order.lines().collect::<Vec<_>>(),
        ["Airs first.", "Airs second.", "Airs third."]
    );
}

#[test]
fn playout_reads_the_lookahead_and_queue_bound_from_the_engine_configuration() {
    let state = std::env::temp_dir().join(format!("station-tts-load-{}", std::process::id()));
    let cache = SpeechCache::load(&repo(), &state).unwrap();
    assert_eq!(cache.lookahead_seconds, 60);
    assert_eq!(cache.max_queue, 16);
    assert_eq!(cache.max_clip_seconds, 30);
}
