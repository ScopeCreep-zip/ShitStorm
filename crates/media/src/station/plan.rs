//! Prepared blocks: compiled programme variants, their speech, and the
//! revision hand-over inside a block that is already on air.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use station_audio::{SPEECH_WITHDRAW_FADE, SpeechClip};
use station_contracts::publication::Publication;
use station_contracts::scene::{
    AiredVariant, BlockPlan, CaptionPart, Page, PageBody, SpeechCue, Substitution,
};
use station_narration::tts::{PRIORITY_ROUTINE, PRIORITY_URGENT};

/// One programme variant for a block: what to draw and what to say.
pub(super) struct Variant {
    pub plan: BlockPlan,
    pub cues: Vec<SpeechCue>,
    /// How many items each page's template draws, by scene then page.
    pub drawn: Vec<Vec<usize>>,
}

impl Variant {
    /// `measure` answers how many of a page's items its template draws
    /// (`Renderer::page_capacity`).
    pub fn new(
        plan: BlockPlan,
        cues: Vec<SpeechCue>,
        mut measure: impl FnMut(&str, &Page) -> usize,
    ) -> Self {
        let drawn = plan
            .scenes
            .iter()
            .map(|scene| {
                scene
                    .pages
                    .iter()
                    .map(|page| measure(&scene.template, page))
                    .collect()
            })
            .collect();
        Self { plan, cues, drawn }
    }

    /// The scene and page on air at block frame `frame`.
    pub fn page_at(&self, frame: u64) -> Option<(usize, usize)> {
        self.plan.scenes.iter().enumerate().find_map(|(si, scene)| {
            scene
                .pages
                .iter()
                .position(|p| p.start_frame <= frame && frame < p.end_frame)
                .map(|pi| (si, pi))
        })
    }

    /// The evidence ids of a page that were actually drawn. Items and their
    /// ids are in the same order (one id per item, as products dedupe by
    /// id), so the first `drawn` ids are the drawn ones.
    pub fn drawn_evidence(&self, scene: usize, page: usize) -> &[String] {
        let Some(p) = self.plan.scenes.get(scene).and_then(|s| s.pages.get(page)) else {
            return &[];
        };
        let drawn = self.drawn_items(scene, page);
        match listed(&p.body) {
            Some(n) if n == p.evidence_ids.len() => &p.evidence_ids[..drawn.min(n)],
            _ => &p.evidence_ids,
        }
    }

    /// Items drawn on a page.
    pub fn drawn_items(&self, scene: usize, page: usize) -> usize {
        self.drawn
            .get(scene)
            .and_then(|s| s.get(page))
            .copied()
            .unwrap_or(0)
    }

    /// The plan with every page's evidence cut to what is drawn, for
    /// least-recently-aired rotation of the next block.
    pub fn drawn_plan(&self) -> BlockPlan {
        let mut plan = self.plan.clone();
        for (si, scene) in plan.scenes.iter_mut().enumerate() {
            for (pi, page) in scene.pages.iter_mut().enumerate() {
                page.evidence_ids = self.drawn_evidence(si, pi).to_vec();
            }
        }
        plan
    }
}

/// Items a body lists, for bodies that are lists; `None` for single-item
/// bodies (ident, tip, trend, bulletin, correction).
pub(super) fn listed(body: &PageBody) -> Option<usize> {
    Some(match body {
        PageBody::Conditions { rows } => rows.len(),
        PageBody::Incidents { items } => items.len(),
        PageBody::Outages { items } => items.len(),
        PageBody::Vulnerabilities { cards } => cards.len(),
        PageBody::Patches { items } => items.len(),
        PageBody::Advisories { items } => items.len(),
        PageBody::ConsumerAdvisories { items } => items.len(),
        PageBody::News { items } => items.len(),
        PageBody::Media { items } => items.len(),
        PageBody::UpNext { entries } => entries.len(),
        PageBody::SourceStatus { sources, .. } => sources.len(),
        _ => return None,
    })
}

/// A block ready to air.
pub(super) struct Prepared {
    pub live: Variant,
    /// The same block compiled without any publication: for `force-fallback`
    /// and for air after the publication's `valid_until`.
    pub fallback: Variant,
    /// First block frame at which the live variant is past `valid_until`.
    pub live_until: u64,
    /// Live pages already past their own `expires_unix` when they start:
    /// half-open frame ranges that air the fallback variant instead.
    pub expired_pages: Vec<(u64, u64)>,
    /// A revision that arrived while the block was on air takes over at this
    /// frame; frames before it air `before`.
    pub swap_frame: u64,
    pub before: Option<Arc<Prepared>>,
    /// Why this revision took over (logged on its first page).
    pub takeover: Option<Substitution>,
    /// `bulletin:<id>` and `correction:<id>` of the publication compiled
    /// in, to tell a new urgent item from one already on air.
    pub urgent: Vec<String>,
    /// `Publication::content_digest` of the publication compiled in, to
    /// tell a revision that airs nothing new from one that does.
    pub content: Option<String>,
    /// Programme frame of the block's first frame.
    pub start_frame: u64,
    /// Absolute sample of the block's first frame.
    pub block_start_sample: u64,
    /// The block's start was moved to follow a wall-clock step (docs/08
    /// "Content sets the pace").
    pub resynced: bool,
    pub samples_per_frame: u64,
    /// Speech for `live.cues`, by cue, loaded as the worker delivers it.
    pub(super) loaded: Mutex<Vec<Option<SpeechClip>>>,
    /// What the mixer plays: loaded clips at or after `swap_frame`, and
    /// `before`'s clips up to it.
    clips: Mutex<Arc<Vec<SpeechClip>>>,
    pub clips_version: AtomicU64,
    /// Caption parts of each live cue re-timed to its loaded clip
    /// (`retime_caption_parts`); `None` until the clip loads.
    retimed: Mutex<Arc<Vec<Option<Vec<CaptionPart>>>>>,
    /// Live cue indices in synthesis order (priority, then air time), and
    /// which have been handed to the queue.
    pub(super) order: Vec<usize>,
    pub(super) queued: Mutex<Vec<bool>>,
    /// Speech cache key of each live cue (empty without speech).
    pub keys: Vec<String>,
}

/// Corrections and bulletins are synthesized first.
pub(super) fn priority(cue: &SpeechCue) -> u8 {
    let urgent = cue
        .template_ids
        .iter()
        .any(|id| id.starts_with("bulletin.") || id.starts_with("correction."));
    if urgent {
        PRIORITY_URGENT
    } else {
        PRIORITY_ROUTINE
    }
}

/// The urgent items of a publication.
pub(super) fn urgent_ids(publication: Option<&Publication>) -> Vec<String> {
    publication.map_or_else(Vec::new, |p| {
        let bulletins = p
            .views
            .bulletins
            .iter()
            .map(|b| format!("bulletin:{}", b.bulletin_id));
        let corrections = p
            .views
            .corrections
            .iter()
            .map(|c| format!("correction:{}", c.correction_id));
        bulletins.chain(corrections).collect()
    })
}

fn page_starts(plan: &BlockPlan, after: u64) -> impl Iterator<Item = u64> + '_ {
    plan.scenes
        .iter()
        .flat_map(|s| &s.pages)
        .map(|p| p.start_frame)
        .filter(move |f| *f > after)
}

/// The new plan's first page start after `after`.
pub(super) fn next_page_start(plan: &BlockPlan, after: u64) -> Option<u64> {
    page_starts(plan, after).min()
}

/// Where a routine revision takes over the block on air after frame
/// `after`: the next segment (scene) start both plans share; the new plan
/// is compiled with the old plan's scenes up to it held, so its later
/// scenes start where the old ones do. A segment's pages are planned together (which
/// items, in what order, "page 2 of 4"), so a takeover inside one aired an
/// advisory a second time under a new page count (docs/08 "Takeover at a
/// segment"). `None` with no segment left in the block: the revision airs
/// from the next block.
pub(super) fn takeover_frame(old: &BlockPlan, new: &BlockPlan, after: u64) -> Option<u64> {
    let starts = |plan: &BlockPlan| -> Vec<u64> {
        plan.scenes
            .iter()
            .map(|s| s.start_frame)
            .filter(|f| *f > after)
            .collect()
    };
    let theirs = starts(new);
    starts(old).into_iter().filter(|f| theirs.contains(f)).min()
}

/// First block frame at or after `valid_until_unix` (`u64::MAX` when the
/// variant does not expire).
pub(super) fn live_until(block_start_unix: u64, valid_until_unix: Option<i64>, fps: u64) -> u64 {
    match valid_until_unix {
        None => u64::MAX,
        Some(t) => t
            .checked_sub(block_start_unix.cast_signed())
            .map_or(0, |s| s.max(0).cast_unsigned().saturating_mul(fps)),
    }
}

/// Frame ranges of the pages that have expired by the time they start.
pub(super) fn expired_pages(plan: &BlockPlan, fps: u64) -> Vec<(u64, u64)> {
    let start = plan.block_start_unix.cast_signed();
    let fps = fps.max(1);
    plan.scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter(|p| {
            p.expires_unix
                .is_some_and(|t| t <= start + (p.start_frame / fps).cast_signed())
        })
        .map(|p| (p.start_frame, p.end_frame))
        .collect()
}

/// `clip` cut at absolute sample `until`, fading to silence over
/// `SPEECH_WITHDRAW_FADE` samples (or the whole clip, if shorter).
fn withdrawn(clip: &SpeechClip, until: u64) -> Option<SpeechClip> {
    let keep = usize::try_from(until.checked_sub(clip.start)?).ok()?;
    let kept = clip.samples.get(..keep)?;
    let fade = kept
        .len()
        .min(usize::try_from(SPEECH_WITHDRAW_FADE).unwrap_or(usize::MAX));
    let from = kept.len() - fade;
    let samples: Vec<f32> = kept
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i < from {
                *s
            } else {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "The fade position is below SPEECH_WITHDRAW_FADE (2,400)"
                )]
                let gain = (kept.len() - i) as f32 / fade as f32;
                s * gain
            }
        })
        .collect();
    (!samples.is_empty()).then(|| SpeechClip {
        start: clip.start,
        samples: samples.into(),
    })
}

impl Prepared {
    /// `start` is the block's first programme frame and the samples per
    /// frame.
    pub fn new(live: Variant, fallback: Variant, live_until: u64, start: (u64, u64)) -> Self {
        let mut order: Vec<usize> = (0..live.cues.len()).collect();
        order.sort_by_key(|i| (priority(&live.cues[*i]), live.cues[*i].start_sample));
        Self {
            loaded: Mutex::new(vec![None; live.cues.len()]),
            retimed: Mutex::new(Arc::new(vec![None; live.cues.len()])),
            queued: Mutex::new(vec![false; live.cues.len()]),
            live,
            fallback,
            live_until,
            expired_pages: Vec::new(),
            swap_frame: 0,
            before: None,
            takeover: None,
            urgent: Vec::new(),
            content: None,
            start_frame: start.0,
            block_start_sample: start.0 * start.1,
            resynced: false,
            samples_per_frame: start.1,
            clips: Mutex::new(Arc::new(Vec::new())),
            clips_version: AtomicU64::new(0),
            order,
            keys: Vec::new(),
        }
    }

    /// Frames in the block, as its newest revision has them.
    pub fn frames(&self) -> u64 {
        self.live.plan.frames()
    }

    /// Programme frame just after the block.
    pub fn end_frame(&self) -> u64 {
        self.start_frame + self.frames()
    }

    pub fn start_unix(&self) -> u64 {
        self.live.plan.block_start_unix
    }

    /// The scenes' frame ranges, in air order.
    pub fn scene_spans(&self) -> Vec<(u64, u64)> {
        let scenes = &self.live.plan.scenes;
        scenes
            .iter()
            .map(|s| (s.start_frame, s.end_frame))
            .collect()
    }

    /// The prepared revision on air at `frame`.
    pub fn layer(self: &Arc<Self>, frame: u64) -> &Arc<Prepared> {
        match &self.before {
            Some(before) if frame < self.swap_frame => before.layer(frame),
            _ => self,
        }
    }

    /// What airs at `frame`, and why. Integer comparisons only.
    pub fn variant(&self, frame: u64, forced: bool) -> (&Variant, AiredVariant) {
        if forced {
            (&self.fallback, AiredVariant::ForcedFallback)
        } else if frame >= self.live_until || self.page_expired(frame) {
            (&self.fallback, AiredVariant::ExpiredFallback)
        } else {
            (&self.live, AiredVariant::Live)
        }
    }

    pub fn page_expired(&self, frame: u64) -> bool {
        self.expired_pages
            .iter()
            .any(|(from, to)| *from <= frame && frame < *to)
    }

    #[cfg(test)]
    pub fn test_loaded(&self) -> std::sync::MutexGuard<'_, Vec<Option<SpeechClip>>> {
        self.loaded.lock().unwrap()
    }

    #[cfg(test)]
    pub fn test_order(&self) -> Vec<usize> {
        self.order.clone()
    }

    /// Record the caption parts of live cue `index` timed to its clip.
    pub(super) fn retime(&self, index: usize, parts: Vec<CaptionPart>) {
        let mut retimed = self.retimed.lock().unwrap();
        Arc::make_mut(&mut retimed)[index] = Some(parts);
    }

    /// The caption of `variant` (this plan's live or fallback variant) at
    /// block-relative `sample`: a live cue's parts as re-timed to its clip
    /// once loaded, otherwise as compiled.
    pub fn caption_at(&self, variant: &Variant, sample: u64) -> Option<String> {
        let (index, cue) = variant
            .cues
            .iter()
            .enumerate()
            .find(|(_, cue)| cue.start_sample <= sample && sample < cue.end_sample)?;
        let retimed = Arc::clone(&self.retimed.lock().unwrap());
        let parts = std::ptr::eq(variant, std::ptr::from_ref(&self.live))
            .then(|| retimed.get(index).and_then(Option::as_ref))
            .flatten();
        Some(match parts {
            Some(parts) => parts
                .iter()
                .rev()
                .find(|part| part.start_sample <= sample)
                .map_or(cue.caption.as_str(), |part| part.text.as_str())
                .to_string(),
            None => cue.caption_at(sample).to_string(),
        })
    }

    pub fn clips(&self) -> Arc<Vec<SpeechClip>> {
        Arc::clone(&self.clips.lock().unwrap())
    }

    /// Rebuild the mixer's clip list from what is loaded. Speech of the old
    /// revision that is still sounding at the swap is faded out to end
    /// there; later old speech is dropped.
    pub fn publish_clips(&self) {
        let swap_sample = self.block_start_sample + self.swap_frame * self.samples_per_frame;
        let mut clips: Vec<SpeechClip> = match &self.before {
            Some(before) => before
                .clips()
                .iter()
                .filter_map(|c| {
                    if c.start + c.samples.len() as u64 <= swap_sample {
                        Some(c.clone())
                    } else {
                        withdrawn(c, swap_sample)
                    }
                })
                .collect(),
            None => Vec::new(),
        };
        clips.extend(
            self.loaded
                .lock()
                .unwrap()
                .iter()
                .flatten()
                .filter(|c| c.start >= swap_sample)
                .cloned(),
        );
        *self.clips.lock().unwrap() = Arc::new(clips);
        self.clips_version.fetch_add(1, Ordering::Relaxed);
    }
}
