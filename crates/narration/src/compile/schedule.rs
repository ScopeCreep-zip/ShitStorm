//! Placing each page's sentences on the block's sample timeline.

use station_contracts::publication::Credit;
use station_contracts::scene::{BlockPlan, Scene, SpeechCue};

use super::{Ctx, GAP_MS, GUARD_MS, TRANSITION_FRAMES, Unit, fit, page_units, total};
use crate::caption::{self, CaptionFit};
use crate::catalog::Catalog;
use crate::format::{self, Slot};
use crate::lexicon::Lexicon;
use crate::timebase::{Station, Timebase};

/// What every page of a compilation shares.
struct Shared<'a> {
    credits: Option<&'a [Credit]>,
    catalog: &'a Catalog,
    lexicon: &'a Lexicon,
    tb: Timebase,
    station: Option<Slot>,
    year: u32,
    today: i64,
}

impl<'a> Shared<'a> {
    fn new(
        credits: Option<&'a [Credit]>,
        station: &Station,
        catalog: &'a Catalog,
        lexicon: &'a Lexicon,
        tb: &Timebase,
        block_start_unix: u64,
    ) -> Self {
        let station = format::clean_text(&station.name, 60).map(|display| Slot {
            spoken: lexicon.apply(&display),
            display,
        });
        Self {
            credits,
            catalog,
            lexicon,
            tb: *tb,
            station,
            year: format::year_of_unix(block_start_unix),
            today: i64::try_from(block_start_unix / 86_400).unwrap_or(i64::MAX),
        }
    }

    /// The sentences a page says within `budget` samples.
    fn units(
        &self,
        scene: &Scene,
        index: usize,
        budget: u64,
        fit_band: &mut dyn CaptionFit,
    ) -> Vec<Unit> {
        let mut ctx = Ctx {
            catalog: self.catalog,
            lexicon: self.lexicon,
            tb: self.tb,
            station: self.station.clone(),
            credits: self.credits,
            year: self.year,
            today: self.today,
            units: Vec::new(),
            fit: fit_band,
        };
        page_units(&mut ctx, scene, index);
        let mut units = ctx.units;
        fit(&mut units, budget, self.tb.ms_to_samples(GAP_MS));
        units
    }
}

/// Compile the speech for one block, attributing per item only where the
/// page credits a single source (see `compile_speech_with_credits`). Claims
/// whose source depends on the field (vulnerability and patch details) are
/// not spoken without the credit table.
///
/// The result is ordered, non-overlapping, and every cue lies inside its
/// page with the guard on both sides. Captions that do not fit the band
/// (`fit`) are split into parts, each on screen for its reading time. It is
/// a pure function of its inputs.
#[must_use]
pub fn compile_speech(
    plan: &BlockPlan,
    station: &Station,
    catalog: &Catalog,
    lexicon: &Lexicon,
    timebase: &Timebase,
    fit: &mut dyn CaptionFit,
) -> Vec<SpeechCue> {
    compile(plan, None, station, catalog, lexicon, timebase, fit)
}

/// As `compile_speech`, resolving each item's `credit_ids` against the
/// publication's credit table so every fact names exactly its own sources.
/// An item with an unresolvable credit is not spoken.
#[must_use]
pub fn compile_speech_with_credits(
    plan: &BlockPlan,
    credits: &[Credit],
    station: &Station,
    catalog: &Catalog,
    lexicon: &Lexicon,
    timebase: &Timebase,
    fit: &mut dyn CaptionFit,
) -> Vec<SpeechCue> {
    compile(
        plan,
        Some(credits),
        station,
        catalog,
        lexicon,
        timebase,
        fit,
    )
}

/// Samples the narration of page `page` (scene index, page index) of
/// `plan` wants when time is not limited: every sentence the compiler
/// would say there (still within the sentence cap), the gaps between them,
/// the guard on both sides and the quiet transition at the page's start.
/// Zero when nothing would be said. The product compiler sizes pages with
/// it so narration is not dropped for lack of time.
#[must_use]
pub fn page_speech_samples(
    plan: &BlockPlan,
    (scene_index, page_index): (usize, usize),
    credits: Option<&[Credit]>,
    station: &Station,
    catalog: &Catalog,
    lexicon: &Lexicon,
    timebase: &Timebase,
    fit: &mut dyn CaptionFit,
) -> u64 {
    let Some(scene) = plan
        .scenes
        .get(scene_index)
        .filter(|s| page_index < s.pages.len())
    else {
        return 0;
    };
    // Dates are worded from the block's start, as `compile` words them:
    // the page's own as-of time could put a deadline on another day.
    let shared = Shared::new(
        credits,
        station,
        catalog,
        lexicon,
        timebase,
        plan.block_start_unix,
    );
    let units = shared.units(scene, page_index, u64::MAX, fit);
    if units.is_empty() {
        return 0;
    }
    total(&units, timebase.ms_to_samples(GAP_MS))
        + 2 * timebase.ms_to_samples(GUARD_MS)
        + timebase.frame_to_sample(TRANSITION_FRAMES)
}

fn compile(
    plan: &BlockPlan,
    credits: Option<&[Credit]>,
    station: &Station,
    catalog: &Catalog,
    lexicon: &Lexicon,
    tb: &Timebase,
    fit_band: &mut dyn CaptionFit,
) -> Vec<SpeechCue> {
    let shared = Shared::new(
        credits,
        station,
        catalog,
        lexicon,
        tb,
        plan.block_start_unix,
    );
    let guard = tb.ms_to_samples(GUARD_MS);
    let gap = tb.ms_to_samples(GAP_MS);
    let mut cues: Vec<SpeechCue> = Vec::new();
    let mut floor = 0u64;
    for scene in &plan.scenes {
        for (i, page) in scene.pages.iter().enumerate() {
            let start = tb
                .frame_to_sample(page.start_frame + TRANSITION_FRAMES)
                .max(floor);
            let end = tb.frame_to_sample(page.end_frame);
            floor = floor.max(end);
            let Some(budget) = end
                .checked_sub(start)
                .and_then(|d| d.checked_sub(2 * guard))
            else {
                continue;
            };
            let mut at = start + guard;
            for u in &shared.units(scene, i, budget, fit_band) {
                let s = u.sentence();
                let (caption, caption_parts) = caption::cue_parts(&s.parts, at, s.samples, tb);
                cues.push(SpeechCue {
                    start_sample: at,
                    end_sample: at + s.samples,
                    caption,
                    spoken: s.spoken.clone(),
                    template_ids: vec![s.template_id.clone()],
                    revision: plan.publication_revision,
                    caption_parts,
                });
                at += s.samples + gap;
            }
        }
    }
    cues
}
