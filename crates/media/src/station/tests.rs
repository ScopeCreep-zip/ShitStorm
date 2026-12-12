//! Revision hand-over, expiry, speech order and the per-page as-aired
//! record, without a renderer.

use std::collections::BTreeMap;
use std::sync::Arc;

use station_audio::SpeechClip;
use station_contracts::scene::{AiredVariant, BlockPlan, Page, PageBody, Scene, SpeechCue};

use super::aired::{FrameNotes, PageTracker, record};
use super::plan::{Prepared, Variant, listed, live_until, priority, takeover_frame};

pub(super) const SPF: u64 = 1_600;
pub(super) const BLOCK: u64 = 7;
pub(super) const BLOCK_SAMPLES: u64 = 600 * 48_000;
/// Programme frame of block `BLOCK`'s first frame.
pub(super) const START_FRAME: u64 = BLOCK * BLOCK_SAMPLES / SPF;

pub(super) fn page(start: u64, end: u64, title: &str) -> Page {
    Page {
        start_frame: start,
        end_frame: end,
        title: title.into(),
        body: PageBody::Tip {
            display: None,
            heading: "h".into(),
            text: "t".into(),
        },
        credits: vec![],
        spoken_credits: vec![],
        as_of_unix: None,
        credit_ids: vec!["kev".into()],
        evidence_ids: vec![format!("news:{title}")],
        expires_unix: None,
        claims: Vec::new(),
    }
}

/// One scene per entry; each scene's pages split at the given frames.
pub(super) fn plan(revision: Option<u64>, scenes: &[&[u64]]) -> BlockPlan {
    BlockPlan {
        block_index: BLOCK,
        block_start_unix: 4_200,
        station_name: "S".into(),
        publication_id: revision.map(|_| "pub".into()),
        publication_revision: revision,
        scenes: scenes
            .iter()
            .enumerate()
            .map(|(i, cuts)| Scene {
                slot_index: i,
                product_id: format!("p{i}"),
                template: "t".into(),
                start_frame: cuts[0],
                end_frame: *cuts.last().unwrap(),
                fallback: None,
                pages: cuts
                    .windows(2)
                    .map(|w| page(w[0], w[1], &format!("{i}-{}", w[0])))
                    .collect(),
            })
            .collect(),
        ticker: vec![],
        alert: None,
        rejected: vec![],
    }
}

pub(super) fn cue(start_frame: u64, frames: u64, template: &str, caption: &str) -> SpeechCue {
    SpeechCue {
        start_sample: start_frame * SPF,
        end_sample: (start_frame + frames) * SPF,
        caption: caption.into(),
        spoken: caption.into(),
        template_ids: vec![template.into()],
        ..SpeechCue::default()
    }
}

/// Every item of every page drawn.
pub(super) fn variant(plan: BlockPlan, cues: Vec<SpeechCue>) -> Variant {
    Variant::new(plan, cues, |_, page| listed(&page.body).unwrap_or(1))
}

pub(super) fn prepared(
    revision: Option<u64>,
    scenes: &[&[u64]],
    cues: Vec<SpeechCue>,
    until: u64,
) -> Prepared {
    Prepared::new(
        variant(plan(revision, scenes), cues),
        variant(plan(None, scenes), vec![]),
        until,
        (START_FRAME, SPF),
    )
}

#[test]
fn a_revision_takes_over_at_the_next_segment_never_inside_one() {
    let old = plan(Some(1), &[&[0, 300, 600], &[600, 900, 1200]]);
    let new = plan(Some(2), &[&[0, 200, 400, 600], &[600, 1000, 1200]]);
    assert_eq!(takeover_frame(&old, &new, 100), Some(600));
    // A page boundary both plans share inside a segment is not used.
    assert_eq!(takeover_frame(&old, &old, 299), Some(600));
    assert_eq!(
        takeover_frame(&old, &new, 600),
        None,
        "no segment left: no swap"
    );
}

#[test]
fn layers_air_the_old_revision_before_the_swap_and_the_new_one_after() {
    let old = Arc::new(prepared(
        Some(1),
        &[&[0, 600], &[600, 1200]],
        vec![],
        u64::MAX,
    ));
    let mut new = prepared(Some(2), &[&[0, 600], &[600, 1200]], vec![], u64::MAX);
    new.swap_frame = 600;
    new.before = Some(Arc::clone(&old));
    let new = Arc::new(new);
    let revision = |frame| new.layer(frame).live.plan.publication_revision;
    assert_eq!(revision(599), Some(1));
    assert_eq!(revision(600), Some(2));
    assert_eq!(revision(1199), Some(2));
}

#[test]
fn speech_of_the_old_revision_after_the_swap_is_dropped_or_cut_at_it() {
    let clip = |frame: u64, frames: u64| SpeechClip {
        start: BLOCK * BLOCK_SAMPLES + frame * SPF,
        samples: Arc::from(vec![0.1f32; usize::try_from(frames * SPF).unwrap()]),
    };
    let old = prepared(Some(1), &[&[0, 600], &[600, 1200]], vec![], u64::MAX);
    *old.test_loaded() = vec![Some(clip(10, 30)), Some(clip(590, 30)), Some(clip(700, 30))];
    old.publish_clips();
    let old = Arc::new(old);
    let mut new = prepared(Some(2), &[&[0, 600], &[600, 1200]], vec![], u64::MAX);
    new.swap_frame = 600;
    new.before = Some(Arc::clone(&old));
    *new.test_loaded() = vec![Some(clip(20, 10)), Some(clip(650, 30))];
    new.publish_clips();
    let starts: Vec<u64> = new
        .clips()
        .iter()
        .map(|c| (c.start - BLOCK * BLOCK_SAMPLES) / SPF)
        .collect();
    // Old clips that finish before the swap stay, the one sounding across
    // it is cut there (faded), those after it go; new clips air only from
    // the swap on.
    assert_eq!(starts, vec![10, 590, 650]);
    let crossing = &new.clips()[1];
    assert_eq!(
        crossing.start + crossing.samples.len() as u64,
        BLOCK * BLOCK_SAMPLES + 600 * SPF
    );
}

#[test]
fn the_live_variant_gives_way_to_the_fallback_at_valid_until() {
    assert_eq!(live_until(4_200, None, 30), u64::MAX);
    assert_eq!(live_until(4_200, Some(4_210), 30), 300);
    assert_eq!(live_until(4_200, Some(4_100), 30), 0);
    let p = prepared(Some(1), &[&[0, 1200]], vec![], 300);
    assert_eq!(p.variant(299, false).1, AiredVariant::Live);
    assert_eq!(p.variant(300, false).1, AiredVariant::ExpiredFallback);
    assert!(p.variant(300, false).0.plan.publication_id.is_none());
    assert_eq!(p.variant(10, true).1, AiredVariant::ForcedFallback);
}

#[test]
fn corrections_and_bulletins_are_synthesized_first() {
    assert_eq!(priority(&cue(0, 1, "correction.revised", "c")), 0);
    assert_eq!(priority(&cue(0, 1, "bulletin.issued", "b")), 0);
    assert_eq!(priority(&cue(0, 1, "news.story", "n")), 1);
    let p = prepared(
        Some(1),
        &[&[0, 1200]],
        vec![
            cue(10, 5, "news.story", "a"),
            cue(20, 5, "bulletin.issued", "b"),
            cue(5, 5, "news.cve", "c"),
        ],
        u64::MAX,
    );
    assert_eq!(p.test_order(), vec![1, 2, 0]);
}

#[test]
fn each_page_is_recorded_once_with_what_actually_aired() {
    let cues = vec![
        cue(10, 30, "news.story", "First"),
        cue(320, 30, "news.story", "Second"),
    ];
    let p = Arc::new(prepared(Some(3), &[&[0, 300, 600]], cues, u64::MAX));
    let mut tracker = PageTracker::default();
    let mut ended = Vec::new();
    for frame in 0..450 {
        let (_, kind) = p.variant(frame, frame >= 400);
        ended.extend(tracker.observe(BLOCK, frame, &p, kind, (2, 5), &FrameNotes::default()));
    }
    ended.extend(tracker.finish((3, 5)));
    let pages: Vec<_> = ended
        .iter()
        .map(|e| record(e, 30, &BTreeMap::new()).unwrap())
        .collect();
    let spans: Vec<_> = pages
        .iter()
        .map(|r| (r.start_frame, r.end_frame, r.variant))
        .collect();
    assert_eq!(
        spans,
        vec![
            (0, 300, AiredVariant::Live),
            (300, 400, AiredVariant::Live),
            (400, 450, AiredVariant::ForcedFallback),
        ]
    );
    assert_eq!(pages[0].captions, vec!["First"]);
    assert_eq!(pages[1].captions, vec!["Second"]);
    assert!(pages[2].captions.is_empty() && pages[2].publication_id.is_none());
    assert_eq!(pages[0].publication_revision, Some(3));
    assert_eq!(
        (
            pages[0].media_epoch,
            pages[2].media_epoch,
            pages[0].programme_epoch
        ),
        (2, 3, 5)
    );
    assert_eq!(pages[1].start_unix, 4_210);
    assert_eq!(pages[0].credit_ids, vec!["kev"]);
    assert_eq!(pages[0].evidence_ids, vec!["news:0-0"]);
    let line = serde_json::to_string(&pages[0]).unwrap();
    let mut history = station_products::AiredHistory::default();
    history.add_as_aired(&line);
    assert_eq!(history.last_aired("news:0-0"), Some(4_200));
}

#[test]
fn the_music_credit_follows_the_track_on_air() {
    let credit = Arc::new(super::MusicCredit::default());
    let mut view = super::CreditView::new(Arc::clone(&credit));
    assert!(view.track().is_none(), "nothing published yet");
    credit.publish("title", "\"Title\" by Artist (CC BY 4.0)");
    let (first, id, text) = view.track().unwrap();
    assert_eq!(
        (id, text),
        ("title", "Music: \"Title\" by Artist (CC BY 4.0)")
    );
    credit.publish("next", "\"Next\" by Artist (CC BY 4.0)");
    let (second, id, _) = view.track().unwrap();
    assert_eq!(id, "next");
    assert_ne!(first, second, "a new track is a new version");
}
