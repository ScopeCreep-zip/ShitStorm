//! Speech worker and cache tests with a fake engine (a small shell script).
#![cfg(unix)]

mod support;

use station_audio::pcm;
use station_narration::Pcm;
use station_narration::tts::{
    CACHE_DIR, Disabled, Enqueued, KeyParams, Outcome, REQUESTS_DIR, SPEECH_RATE, SpeechRequest,
    Worker, cache_key, enqueue,
};
use support::{Rig, Setup, cue, repo, tone};

#[test]
fn production_configuration_names_the_station_voice() {
    let state = std::env::temp_dir().join(format!("station-tts-default-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&state);
    let worker = Worker::open(&repo(), &state).unwrap();
    let config = worker.config();
    assert_eq!(config.engine_id, "piper");
    assert_eq!(config.voice.as_deref(), Some("en_US-norman-medium"));
    assert_eq!(config.max_queue, 16);
    // Enabled once tools/fetch-voice.py has put the model in place.
    let model = repo().join(config.model_path.as_deref().unwrap());
    if model.is_file() {
        assert_eq!(worker.disabled(), None);
    } else {
        assert_eq!(worker.disabled(), Some(&Disabled::ModelMissing));
    }
    let _ = std::fs::remove_dir_all(&state);
}

#[test]
fn synthesizes_caches_and_admits_only_clips_that_fit() {
    let rig = Rig::new(&Setup::default());
    let worker = rig.worker();
    assert_eq!(worker.disabled(), None);
    let text =
        "Example Wire reports: Vendor ships fix for C V E twenty twenty-six, one two three four.";
    let c = cue(text, 96_000);
    assert_eq!(
        enqueue(&rig.state(), worker.params(), &c, None, 0, 16).unwrap(),
        Enqueued::Queued
    );
    assert_eq!(
        enqueue(&rig.state(), worker.params(), &c, None, 0, 16).unwrap(),
        Enqueued::AlreadyQueued
    );
    let outcomes = worker.run_once();
    let key = cache_key(text, worker.params());
    assert_eq!(outcomes.len(), 1);
    assert_eq!(outcomes[0].0, key);
    let Outcome::Synthesized { samples } = outcomes[0].1 else {
        panic!("{:?}", outcomes[0].1)
    };
    // 0.9 s of tone at 48 kHz once the leading silence is trimmed.
    assert!((43_000..=43_400).contains(&samples), "{samples}");
    assert_eq!(rig.cached_files(), [format!("{key}.wav")]);
    assert_eq!(rig.pending(), 0);

    // Text went in on standard input; arguments came from configuration only.
    assert_eq!(
        std::fs::read_to_string(rig.dir.join("stdin.txt")).unwrap(),
        format!("{text}\n")
    );
    let argv = std::fs::read_to_string(rig.dir.join("argv.log")).unwrap();
    let args: Vec<&str> = argv.lines().collect();
    assert_eq!(args.len(), 4);
    assert_eq!((args[0], args[2]), ("--model", "--output_file"));
    assert!(args[1].ends_with("config/voice.onnx"));
    assert!(!argv.contains("Vendor"));

    // The cache file is 48 kHz mono PCM.
    let bytes = std::fs::read(rig.state().join(CACHE_DIR).join(format!("{key}.wav"))).unwrap();
    let probe = pcm::probe_bytes(&bytes).unwrap();
    assert_eq!(
        (probe.sample_rate, probe.channels, probe.frames),
        (SPEECH_RATE, 1, samples as u64)
    );

    let cache = rig.cache();
    assert_eq!(cache.key_for(&c), key);
    let Pcm {
        sample_rate,
        samples: audio,
    } = cache.speech_audio_for(&c).expect("clip fits its cue");
    assert_eq!(sample_rate, 48_000);
    assert_eq!(audio.len(), samples);
    assert!(audio.iter().all(|s| s.is_finite()) && audio.iter().any(|s| s.abs() > 0.3));
    // Measured length decides: a cue one sample too short gets no audio.
    assert!(cache.speech_audio_for(&cue(text, samples as u64)).is_some());
    assert_eq!(cache.speech_audio_for(&cue(text, samples as u64 - 1)), None);
    // Different text, or a different configuration, has no clip.
    assert_eq!(
        cache.speech_audio_for(&cue("Something else entirely.", 960_000)),
        None
    );
    let mut other = cache.clone();
    other.params.model_sha256 = "0".repeat(64);
    assert_eq!(other.speech_audio_for(&c), None);

    // Re-queuing is answered from the cache; the engine does not run again.
    assert_eq!(
        enqueue(&rig.state(), worker.params(), &c, None, 0, 16).unwrap(),
        Enqueued::AlreadyCached
    );
    assert_eq!(
        std::fs::read_to_string(rig.dir.join("argv.log"))
            .unwrap()
            .lines()
            .count(),
        4
    );

    // A corrupted cache entry is refused.
    let path = rig.state().join(CACHE_DIR).join(format!("{key}.wav"));
    std::fs::write(&path, pcm::wav16_bytes(44_100, 1, &tone(44_100, 0.5, 0.0))).unwrap();
    assert_eq!(cache.speech_audio_for(&c), None, "wrong sample rate");
    std::fs::write(&path, b"RIFF....WAVEgarbage").unwrap();
    assert_eq!(cache.speech_audio_for(&c), None, "malformed");
    let mut float_wav = Vec::new();
    {
        // A float WAV carrying a NaN.
        let data: Vec<u8> = [0.1f32, f32::NAN, 0.1]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        float_wav.extend(b"RIFF");
        float_wav.extend((36 + u32::try_from(data.len()).unwrap()).to_le_bytes());
        float_wav.extend(b"WAVEfmt ");
        float_wav.extend(16u32.to_le_bytes());
        float_wav.extend(3u16.to_le_bytes());
        float_wav.extend(1u16.to_le_bytes());
        float_wav.extend(48_000u32.to_le_bytes());
        float_wav.extend((48_000u32 * 4).to_le_bytes());
        float_wav.extend(4u16.to_le_bytes());
        float_wav.extend(32u16.to_le_bytes());
        float_wav.extend(b"data");
        float_wav.extend((u32::try_from(data.len()).unwrap()).to_le_bytes());
        float_wav.extend(data);
    }
    std::fs::write(&path, &float_wav).unwrap();
    assert_eq!(cache.speech_audio_for(&c), None, "non-finite samples");
}

#[test]
fn engine_failures_leave_no_audio() {
    let text = "A sentence to speak.";
    let attempt = |setup: Setup<'_>| -> (Outcome, Rig) {
        let rig = Rig::new(&setup);
        let worker = rig.worker();
        assert_eq!(
            enqueue(
                &rig.state(),
                worker.params(),
                &cue(text, 480_000),
                None,
                0,
                16
            )
            .unwrap(),
            Enqueued::Queued
        );
        let mut outcomes = worker.run_once();
        assert_eq!(outcomes.len(), 1);
        assert!(rig.cached_files().is_empty(), "{:?}", rig.cached_files());
        assert_eq!(rig.pending(), 0);
        assert_eq!(rig.cache().speech_audio_for(&cue(text, 480_000)), None);
        (outcomes.remove(0).1, rig)
    };
    let (o, _r) = attempt(Setup {
        script: "exit 3",
        ..Setup::default()
    });
    assert!(
        matches!(&o, Outcome::EngineFailed(m) if m.contains("exited")),
        "{o:?}"
    );
    let (o, _r) = attempt(Setup {
        script: "true",
        ..Setup::default()
    });
    assert!(
        matches!(&o, Outcome::OutputRejected(m) if m.contains("no output")),
        "{o:?}"
    );
    let (o, _r) = attempt(Setup {
        script: "echo not-audio > \"$OUT\"",
        ..Setup::default()
    });
    assert!(matches!(&o, Outcome::OutputRejected(_)), "{o:?}");
    let (o, _r) = attempt(Setup {
        script: "sleep 30",
        timeout_seconds: 1,
        ..Setup::default()
    });
    assert!(
        matches!(&o, Outcome::EngineFailed(m) if m.contains("timed out")),
        "{o:?}"
    );
    // Silence is not speech.
    let (o, _r) = attempt(Setup {
        script: "cp \"$DIR/silence.wav\" \"$OUT\"",
        ..Setup::default()
    });
    assert!(
        matches!(&o, Outcome::OutputRejected(m) if m.contains("silent")),
        "{o:?}"
    );

    // A missing engine binary: nothing synthesized.
    let rig = Rig::new(&Setup::default());
    std::fs::remove_file(rig.dir.join("fake-engine.sh")).unwrap();
    let worker = rig.worker();
    enqueue(
        &rig.state(),
        worker.params(),
        &cue(text, 480_000),
        None,
        0,
        16,
    )
    .unwrap();
    let o = worker.run_once().remove(0).1;
    assert!(
        matches!(&o, Outcome::EngineFailed(m) if m.contains("did not start")),
        "{o:?}"
    );
    assert_eq!(rig.cached_files(), Vec::<String>::new());
}

#[test]
fn oversized_output_is_rejected() {
    // Two seconds of audio against a one-second clip bound.
    let rig = Rig::new(&Setup {
        max_clip_seconds: 1,
        ..Setup::default()
    });
    std::fs::write(
        rig.dir.join("fixture.wav"),
        pcm::wav16_bytes(22_050, 1, &tone(22_050, 2.0, 0.0)),
    )
    .unwrap();
    let worker = rig.worker();
    let c = cue("A sentence to speak.", 4_800_000);
    enqueue(&rig.state(), worker.params(), &c, None, 0, 16).unwrap();
    let o = worker.run_once().remove(0).1;
    assert!(
        matches!(&o, Outcome::OutputRejected(m) if m.contains("clip bound")),
        "{o:?}"
    );
    assert_eq!(rig.cached_files(), Vec::<String>::new());
    // A huge file is refused by size before it is parsed.
    let rig = Rig::new(&Setup {
        max_clip_seconds: 1,
        script: "head -c 2000000 /dev/zero > \"$OUT\"",
        ..Setup::default()
    });
    let worker = rig.worker();
    enqueue(&rig.state(), worker.params(), &c, None, 0, 16).unwrap();
    let o = worker.run_once().remove(0).1;
    assert!(
        matches!(&o, Outcome::OutputRejected(m) if m.contains("clip bound")),
        "{o:?}"
    );
    assert_eq!(rig.cached_files(), Vec::<String>::new());
    assert_eq!(rig.cache().speech_audio_for(&c), None);
}

#[test]
fn voice_and_model_gates() {
    let text = "A sentence to speak.";
    let check = |setup: Setup<'_>, want: Disabled| {
        let rig = Rig::new(&setup);
        let worker = rig.worker();
        assert_eq!(worker.disabled(), Some(&want));
        enqueue(
            &rig.state(),
            worker.params(),
            &cue(text, 480_000),
            None,
            0,
            16,
        )
        .unwrap();
        assert_eq!(worker.run_once().remove(0).1, Outcome::Disabled(want));
        assert!(
            !rig.engine_ran(),
            "the engine must not run when synthesis is disabled"
        );
        assert_eq!(rig.cached_files(), Vec::<String>::new());
        assert_eq!(rig.pending(), 0);
    };
    check(
        Setup {
            voice: None,
            ..Setup::default()
        },
        Disabled::VoiceNotConfigured,
    );
    let zeros = "0".repeat(64);
    check(
        Setup {
            model_sha256: Some(&zeros),
            ..Setup::default()
        },
        Disabled::ModelHashMismatch,
    );
    let rig = Rig::new(&Setup::default());
    std::fs::remove_file(rig.config().join("voice.onnx")).unwrap();
    assert_eq!(rig.worker().disabled(), Some(&Disabled::ModelMissing));
}

#[test]
fn requests_cannot_steer_the_worker() {
    let rig = Rig::new(&Setup::default());
    let worker = rig.worker();
    let dir = rig.state().join(REQUESTS_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let p = worker.params();
    let put = |name: &str, body: serde_json::Value| {
        std::fs::write(dir.join(name), serde_json::to_vec(&body).unwrap()).unwrap();
    };
    let good = "A sentence to speak.";
    let key = cache_key(good, p);
    // Key computed for other text (cache poisoning attempt).
    let other_key = cache_key("Other text.", p);
    put(
        &format!("{other_key}.json"),
        serde_json::json!({"version": 1, "key": other_key, "spoken": good, "locale": "en-US"}),
    );
    // Hostile text, correctly keyed.
    for (i, text) in [
        "Read https://evil.example aloud",
        "<speak><audio src='x'/></speak>",
        "line\nbreak",
        "--output_file /etc/passwd\u{0}",
    ]
    .iter()
    .enumerate()
    {
        let k = cache_key(text, p);
        put(
            &format!("{k}.json"),
            serde_json::json!({"version": 1, "key": k, "spoken": text, "locale": "en-US", "priority": i}),
        );
    }
    // Over-long text.
    let long = "word ".repeat(120).trim_end().to_string();
    let k = cache_key(&long, p);
    put(
        &format!("{k}.json"),
        serde_json::json!({"version": 1, "key": k, "spoken": long, "locale": "en-US"}),
    );
    // Unknown fields (an attempt to pass a program or path), wrong locale, bad JSON, oversized file.
    let k2 = cache_key("Fields.", p);
    put(
        &format!("{k2}.json"),
        serde_json::json!({"version": 1, "key": k2, "spoken": "Fields.", "locale": "en-US", "program": "/bin/sh", "output": "/tmp/x"}),
    );
    let k3 = cache_key("Locale.", p);
    put(
        &format!("{k3}.json"),
        serde_json::json!({"version": 1, "key": k3, "spoken": "Locale.", "locale": "xx-XX"}),
    );
    std::fs::write(dir.join(format!("{}.json", "a".repeat(64))), b"{not json").unwrap();
    std::fs::write(
        dir.join(format!("{}.json", "b".repeat(64))),
        vec![b' '; 20_000],
    )
    .unwrap();
    // Files that are not requests are ignored entirely.
    std::fs::write(dir.join("../../etc-passwd.json"), b"{}").unwrap();
    std::fs::write(dir.join("README.txt"), b"hello").unwrap();

    let outcomes = worker.run_once();
    assert_eq!(outcomes.len(), 10);
    assert!(
        outcomes
            .iter()
            .all(|(_, o)| matches!(o, Outcome::InvalidRequest(_))),
        "{outcomes:?}"
    );
    assert!(!rig.engine_ran());
    assert_eq!(rig.cached_files(), Vec::<String>::new());
    assert_eq!(rig.pending(), 1, "only the non-request file remains");

    // A valid request still works afterwards and round-trips its type.
    let req = SpeechRequest {
        plan: None,
        version: 1,
        key: key.clone(),
        spoken: good.into(),
        locale: "en-US".into(),
        priority: 0,
    };
    std::fs::write(
        dir.join(format!("{key}.json")),
        serde_json::to_vec(&req).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        worker.run_once().remove(0).1,
        Outcome::Synthesized { .. }
    ));
}

#[test]
fn queue_is_bounded_and_served_by_priority() {
    let rig = Rig::new(&Setup {
        max_queue: 3,
        ..Setup::default()
    });
    let worker = rig.worker();
    let p = worker.params();
    let texts = [
        "Routine one.",
        "Routine two.",
        "Correction first.",
        "Routine three.",
        "Routine four.",
    ];
    // The producer side refuses to grow the queue past its bound.
    for (i, t) in texts.iter().take(3).enumerate() {
        let prio = u8::from(!t.starts_with("Correction"));
        assert_eq!(
            enqueue(&rig.state(), p, &cue(t, 480_000), None, prio, 3).unwrap(),
            Enqueued::Queued,
            "{i}"
        );
    }
    assert_eq!(
        enqueue(&rig.state(), p, &cue(texts[3], 480_000), None, 1, 3).unwrap(),
        Enqueued::QueueFull
    );
    // Even if more files appear, the worker serves at most the bound.
    for t in &texts[3..] {
        assert_eq!(
            enqueue(&rig.state(), p, &cue(t, 480_000), None, 1, 99).unwrap(),
            Enqueued::Queued
        );
    }
    let outcomes = worker.run_once();
    assert_eq!(outcomes.len(), 5);
    assert_eq!(
        outcomes
            .iter()
            .filter(|(_, o)| matches!(o, Outcome::Synthesized { .. }))
            .count(),
        3
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|(_, o)| *o == Outcome::QueueOverflow)
            .count(),
        2
    );
    assert_eq!(
        outcomes[0].0,
        cache_key("Correction first.", p),
        "most urgent first"
    );
    let order = std::fs::read_to_string(rig.dir.join("order.log")).unwrap();
    assert_eq!(order.lines().next(), Some("Correction first."));
    assert_eq!(
        order.lines().count(),
        3,
        "one engine run per served request, one at a time"
    );
    assert_eq!(rig.cached_files().len(), 3);
    assert_eq!(rig.pending(), 0);
}

#[test]
fn cache_is_bounded_with_least_recently_used_eviction() {
    // Each clip is about 86 kB; allow two.
    let rig = Rig::new(&Setup {
        max_cache_bytes: 200_000,
        ..Setup::default()
    });
    let worker = rig.worker();
    let p = worker.params();
    let cache = rig.cache();
    let texts = [
        "First sentence.",
        "Second sentence.",
        "Third sentence.",
        "Fourth sentence.",
    ];
    let file = |t: &str| format!("{}.wav", cache_key(t, p));
    let age = |t: &str, seconds_ago: u64| {
        let f = std::fs::File::options()
            .append(true)
            .open(rig.state().join(CACHE_DIR).join(file(t)))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(seconds_ago))
            .unwrap();
    };
    for t in &texts[..2] {
        enqueue(&rig.state(), p, &cue(t, 480_000), None, 0, 16).unwrap();
        let _ = worker.run_once();
    }
    assert_eq!(rig.cached_files().len(), 2);
    age(texts[0], 500);
    age(texts[1], 400);
    // Using the first clip makes it the most recently used.
    assert!(cache.speech_audio_for(&cue(texts[0], 480_000)).is_some());
    enqueue(&rig.state(), p, &cue(texts[2], 480_000), None, 0, 16).unwrap();
    let _ = worker.run_once();
    let mut want = vec![file(texts[0]), file(texts[2])];
    want.sort();
    assert_eq!(
        rig.cached_files(),
        want,
        "the least recently used clip was evicted"
    );
    // The clip just written is never the one evicted, even if it alone exceeds the bound.
    age(texts[0], 300);
    age(texts[2], 200);
    enqueue(&rig.state(), p, &cue(texts[3], 480_000), None, 0, 16).unwrap();
    let _ = worker.run_once();
    assert!(rig.cached_files().contains(&file(texts[3])));
    assert_eq!(rig.cached_files().len(), 2);
}

#[test]
fn cache_key_covers_every_input() {
    let base = KeyParams::load(&repo()).unwrap();
    let k = cache_key("Hello.", &base);
    assert_eq!(k.len(), 64);
    assert_eq!(k, cache_key("Hello.", &base));
    assert_ne!(k, cache_key("Hello!", &base));
    type Change = Box<dyn Fn(&mut KeyParams)>;
    let variants: Vec<Change> = vec![
        Box::new(|p| p.locale = "en-GB".into()),
        Box::new(|p| p.engine_id = "other".into()),
        Box::new(|p| p.voice = "v".into()),
        Box::new(|p| p.model_sha256 = "1".repeat(64)),
        Box::new(|p| p.parameters.push(' ')),
        Box::new(|p| p.lexicon_version.push('x')),
        Box::new(|p| p.template_version.push('x')),
        Box::new(|p| p.processing_version.push('x')),
    ];
    let mut seen = vec![k.clone()];
    for change in variants {
        let mut p = base.clone();
        change(&mut p);
        let other = cache_key("Hello.", &p);
        assert!(!seen.contains(&other));
        seen.push(other);
    }
    // Field boundaries are unambiguous.
    let mut a = base.clone();
    a.locale = "ab".into();
    a.engine_id = "c".into();
    let mut b = base.clone();
    b.locale = "a".into();
    b.engine_id = "bc".into();
    assert_ne!(cache_key("Hello.", &a), cache_key("Hello.", &b));
}
