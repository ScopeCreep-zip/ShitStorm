//! Caption parts: the whole approved text, broken at sentence and clause
//! boundaries the band can hold, each part on screen for its reading time.

pub mod common;

use common::*;
use station_contracts::scene::*;
use station_narration::caption::{
    self, CaptionFit, MIN_CAPTION_PART_MS, READING_WPM, reading_samples, retime_caption_parts,
};
use station_narration::compile::{GUARD_MS, TRANSITION_FRAMES};
use station_narration::page_speech_samples;

/// The evergreen tip that aired cut short as "...subscribe to security
/// advisories for the".
fn dependency_tip() -> String {
    let text = std::fs::read_to_string(root().join("production/evergreen.json")).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    file["tips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "dependency-updates")
        .unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

fn tip_page(text: &str, seconds: u64) -> Scene {
    scene(
        "education",
        0,
        seconds,
        PageBody::Tip {
            display: None,
            heading: "Track your dependencies".into(),
            text: text.into(),
        },
        &[],
    )
}

fn shown(cue: &SpeechCue) -> Vec<String> {
    let mut parts = vec![cue.caption.clone()];
    parts.extend(cue.caption_parts.iter().map(|p| p.text.clone()));
    parts
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

#[test]
fn the_whole_tip_is_captioned_in_parts_the_band_holds() {
    let e = env();
    let tip = dependency_tip();
    let cues = run(&e, vec![tip_page(&tip, 60)]);
    let cue = cues
        .iter()
        .find(|c| c.template_ids == ["education.tip"])
        .expect("the tip is spoken");
    let parts = shown(cue);
    assert!(parts.len() >= 2, "{parts:?}");
    assert!(parts.iter().all(|p| TestBand.fits(p)), "{parts:?}");
    assert_eq!(words(&parts.join(" ")), words(&tip));
    assert!(
        parts
            .last()
            .unwrap()
            .ends_with("for the packages you depend on.")
    );
}

#[test]
fn parts_break_at_sentence_then_clause_boundaries() {
    let mut band = TestBand;
    // Two sentences, each fitting alone: the break is the sentence end.
    let text = "Software projects inherit flaws from the libraries they use every day. \
                Pin versions, review updates, and subscribe to advisories for packages.";
    assert!(!band.fits(text));
    assert_eq!(
        caption::split(text, &mut band),
        [
            "Software projects inherit flaws from the libraries they use every day.",
            "Pin versions, review updates, and subscribe to advisories for packages."
        ]
    );
    // No sentence end in reach: the last clause boundary that still gives
    // the fewest parts.
    let clause = format!(
        "{}, then apply the vendor fix to every affected gateway in the enterprise network today",
        "Administrators of Example Gateway 10.2.3 should first check the published advisory and the indicators"
    );
    let parts = caption::split(&clause, &mut band);
    assert_eq!(parts.len(), 2, "{parts:?}");
    assert!(parts[0].ends_with("indicators,"), "{parts:?}");
    assert!(parts.iter().all(|p| band.fits(p)));
    // A token longer than a band line is never cut.
    let token = "x".repeat(BAND_LINE_CHARS + 5);
    let parts = caption::split(&format!("see {token} now"), &mut band);
    assert!(parts.contains(&token), "{parts:?}");
}

#[test]
fn every_part_gets_its_reading_time_while_the_voice_speaks() {
    let e = env();
    let tip = dependency_tip();
    let cues = run(&e, vec![tip_page(&tip, 60)]);
    for cue in &cues {
        let parts = shown(cue);
        let mut starts = vec![cue.start_sample];
        starts.extend(cue.caption_parts.iter().map(|p| p.start_sample));
        starts.push(cue.end_sample);
        let voice_end = cue.start_sample + e.tb.estimate_samples(&cue.spoken);
        for (i, part) in parts.iter().enumerate() {
            let on_screen = starts[i + 1] - starts[i];
            assert!(
                on_screen >= reading_samples(part, &e.tb),
                "{part:?} shown {on_screen} samples"
            );
            assert!(on_screen >= e.tb.ms_to_samples(MIN_CAPTION_PART_MS));
            assert!(
                starts[i] < voice_end,
                "{part:?} starts after the voice ends"
            );
        }
    }
    // The reading rule itself: 150 words a minute, 1.5 s at the least.
    assert_eq!(READING_WPM, 150);
    assert_eq!(reading_samples("one two", &e.tb), 72_000);
    assert_eq!(
        reading_samples(&"w ".repeat(10), &e.tb),
        e.tb.ms_to_samples(4_000)
    );
}

#[test]
fn parts_are_retimed_to_the_measured_clip() {
    let e = env();
    let cue = SpeechCue {
        start_sample: 48_000,
        end_sample: 48_000 + 20 * 48_000,
        caption: "first part of the sentence".into(),
        caption_parts: vec![CaptionPart {
            start_sample: 48_000 + 10 * 48_000,
            text: "second part".into(),
        }],
        ..Default::default()
    };
    // A short clip: the parts still get their reading time (2 s, then 1.5 s).
    let short = retime_caption_parts(&cue, 48_000, &e.tb);
    assert_eq!(short.len(), 1);
    assert_eq!(short[0].text, "second part");
    assert_eq!(short[0].start_sample, 48_000 + 2 * 48_000);
    // A long clip: the rest is shared by words, 5 of 7 to the first part.
    let long = retime_caption_parts(&cue, 10 * 48_000, &e.tb);
    let extra = 10 * 48_000 - (96_000 + 72_000);
    assert_eq!(long[0].start_sample, 48_000 + 96_000 + extra * 5 / 7);
    // A clip longer than the cue is clamped inside it.
    let over = retime_caption_parts(&cue, 60 * 48_000, &e.tb);
    assert!(over[0].start_sample < cue.end_sample);
}

#[test]
fn page_speech_samples_is_the_span_the_page_speaks() {
    let e = env();
    let tip = dependency_tip();
    let page = tip_page(&tip, 120);
    let cues = run(&e, vec![page.clone()]);
    let span = cues.last().unwrap().end_sample - cues.first().unwrap().start_sample;
    let guard = e.tb.ms_to_samples(GUARD_MS);
    let wanted = page_speech_samples(
        &plan(vec![page.clone()]),
        (0, 0),
        Some(&credits()),
        &e.station,
        &e.catalog,
        &e.lexicon,
        &e.tb,
        &mut TestBand,
    );
    let quiet = e.tb.frame_to_sample(TRANSITION_FRAMES);
    assert_eq!(wanted, span + 2 * guard + quiet);
    // Nothing is said during the page's opening transition.
    assert!(cues[0].start_sample >= quiet + guard);
    // A page with nothing to say wants no time.
    let silent = scene(
        "up-next",
        0,
        30,
        PageBody::SourceStatus {
            product_title: "Radar".into(),
            sources: vec![],
        },
        &[],
    );
    let none = page_speech_samples(
        &plan(vec![silent.clone()]),
        (0, 0),
        None,
        &e.station,
        &e.catalog,
        &e.lexicon,
        &e.tb,
        &mut TestBand,
    );
    let said = run(&e, vec![silent]);
    assert_eq!(none == 0, said.is_empty());
}
