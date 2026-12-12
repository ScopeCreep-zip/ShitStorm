//! The plan the frame source draws: the prepared variant's plan with each
//! Up next row's start read from the station's timeline (docs/08 "Up next
//! times") and the music credit on its lower display line (docs/08 "Music
//! credit").

use std::sync::Arc;

use station_contracts::scene::{AiredVariant, BlockPlan, PageBody};

use station_products::{scene_starts_unix, time_up_next};

use super::plan::Prepared;

/// The programme timeline an Up next row's start is read from.
pub(super) struct Timeline<'a> {
    /// The block on air, as its newest revision has it.
    pub on_air: &'a Arc<Prepared>,
    /// The block prepared after it.
    pub next: Option<&'a Arc<Prepared>>,
    /// Whether the operator forces the fallback variant.
    pub forced: bool,
    pub fps: u64,
}

impl Timeline<'_> {
    /// The Unix second the scene of `slot_index` in block `block_index`
    /// starts airing (`station_products::scene_starts_unix`), in the
    /// revision and variant that air at the scene's start. `None` when the
    /// block is not on the timeline: the next block is not prepared, or no
    /// longer starts where the block on air ends.
    pub fn starts_unix(&self, block_index: u64, slot_index: usize) -> Option<i64> {
        let on_air = self.on_air.live.plan.block_index;
        let block = if block_index == on_air {
            self.on_air
        } else {
            self.next.filter(|next| {
                block_index == on_air + 1
                    && next.live.plan.block_index == block_index
                    && next.start_frame == self.on_air.end_frame()
            })?
        };
        let scene_start = block
            .live
            .plan
            .scenes
            .iter()
            .find(|s| s.slot_index == slot_index)?
            .start_frame;
        let (variant, _) = block.layer(scene_start).variant(scene_start, self.forced);
        scene_starts_unix(&variant.plan, slot_index, self.fps)
    }

    /// `plan` with every Up next row's start filled in; `None` when it has
    /// no Up next page. A row whose start cannot be read is drawn without
    /// a time and logged, except a row of the next block while that block
    /// is not prepared yet: at a block's first frame the planner has not
    /// prepared the one after it, and the plan is rebuilt with the times
    /// once it has, long before the Up next scene airs.
    fn timed(&self, plan: &BlockPlan) -> Option<BlockPlan> {
        let listed = plan
            .scenes
            .iter()
            .flat_map(|s| &s.pages)
            .any(|p| matches!(p.body, PageBody::UpNext { .. }));
        if !listed {
            return None;
        }
        let mut timed = plan.clone();
        let unknown = time_up_next(&mut timed, |block, slot| self.starts_unix(block, slot));
        let on_air = self.on_air.live.plan.block_index;
        let pending = |block: u64| block == on_air + 1 && self.next.is_none();
        for (block, slot, title) in unknown.into_iter().filter(|(b, ..)| !pending(*b)) {
            eprintln!(
                "station: block {}: Up next row `{title}` (block {block}, slot {slot}) has no start on the timeline",
                plan.block_index
            );
        }
        Some(timed)
    }
}

/// What the drawn plan was built from; the blocks are held, so their
/// addresses cannot be reused meanwhile.
struct Built {
    prepared: Arc<Prepared>,
    kind: AiredVariant,
    music: Option<u64>,
    on_air: Arc<Prepared>,
    next: Option<Arc<Prepared>>,
    forced: bool,
}

impl Built {
    fn matches(
        &self,
        prepared: &Arc<Prepared>,
        kind: AiredVariant,
        music: Option<u64>,
        timeline: &Timeline<'_>,
    ) -> bool {
        let same_next = match (&self.next, timeline.next) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        Arc::ptr_eq(&self.prepared, prepared)
            && self.kind == kind
            && self.music == music
            && Arc::ptr_eq(&self.on_air, timeline.on_air)
            && same_next
            && self.forced == timeline.forced
    }
}

/// The plan to draw, rebuilt only when the prepared block, its variant,
/// the timeline or the track changes. Whenever the timeline changes (a
/// takeover, a re-prepared next block, a wall-clock step), the Up next
/// rows are read again, and the renderer, whose page cache is keyed on
/// the page, redraws the page on air.
#[derive(Default)]
pub(super) struct DrawnPlan {
    built_from: Option<Built>,
    plan: Option<BlockPlan>,
}

impl DrawnPlan {
    /// The plan to draw for `prepared`'s `kind` variant: its plan with the
    /// Up next times from `timeline` and the credit appended to the
    /// ticker, or the plan itself when neither applies. The flag says
    /// whether the credit is on.
    pub fn plan<'a>(
        &'a mut self,
        prepared: &'a Arc<Prepared>,
        kind: AiredVariant,
        music: Option<(u64, &str, &str)>,
        timeline: &Timeline<'_>,
    ) -> (&'a BlockPlan, bool) {
        let own = if kind == AiredVariant::Live {
            &prepared.live.plan
        } else {
            &prepared.fallback.plan
        };
        let version = music.map(|(version, ..)| version);
        let same = self
            .built_from
            .as_ref()
            .is_some_and(|b| b.matches(prepared, kind, version, timeline));
        if !same {
            let mut drawn = timeline.timed(own);
            if let Some((_, _, credit)) = music {
                drawn
                    .get_or_insert_with(|| own.clone())
                    .ticker
                    .push(credit.to_string());
            }
            self.plan = drawn;
            self.built_from = Some(Built {
                prepared: Arc::clone(prepared),
                kind,
                music: version,
                on_air: Arc::clone(timeline.on_air),
                next: timeline.next.cloned(),
                forced: timeline.forced,
            });
        }
        (self.plan.as_ref().unwrap_or(own), music.is_some())
    }
}
