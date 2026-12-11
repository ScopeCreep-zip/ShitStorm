//! What the planner compiles from (`Inputs`) and the prepared blocks shared
//! by the planner and the two sources (`Schedule`): where each block starts
//! on the programme timeline, how a new revision takes over the block on
//! air, and how a wall-clock step is absorbed at the next block.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use station_audio::SpeechBus;
use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::Substitution;
use station_narration::{Catalog, Lexicon, SpeechCache};
use station_products::AiredHistory;
use station_renderer::Layout;

use crate::stats::Counters;

use super::aired;
use super::ledger::{Ledger, Opening};
use super::plan::{
    Prepared, Variant, expired_pages, live_until, next_page_start, takeover_frame, urgent_ids,
};

pub(super) const PUBLICATION_PATH: &str = "publication/current.json";
/// Publications larger than this are ignored rather than parsed.
const MAX_PUBLICATION_BYTES: u64 = 8 * 1024 * 1024;
/// Prepared blocks kept in memory (previous, current, next).
const KEEP_BLOCKS: usize = 3;

/// Reads the wall clock, as time since the Unix epoch.
pub(super) type WallClock = Box<dyn Fn() -> Duration + Send + Sync>;

/// `publication`'s content digest; `None`, logged, when it cannot be
/// computed, so the revision is compiled as if it changed.
fn content_digest(publication: &Publication) -> Option<String> {
    publication
        .content_digest()
        .inspect_err(|err| {
            eprintln!(
                "station: revision {}: no content digest ({err}); compiling it",
                publication.revision
            );
        })
        .ok()
}

/// Everything the planner needs to compile and voice a block.
pub(super) struct Inputs {
    pub design: Design,
    pub station: station_products::Station,
    pub speaker: station_narration::Station,
    pub catalog: Catalog,
    pub lexicon: Lexicon,
    pub timebase: station_narration::Timebase,
    pub speech: Option<SpeechCache>,
    pub state: PathBuf,
    pub fps: u64,
    /// A renderer used only to measure: the product compiler's presenter,
    /// narration's caption fit, and `page_capacity` for the as-aired log.
    pub layout: Mutex<Layout>,
    /// SHA-256 of each asset manifest, for the as-aired log.
    pub manifests: BTreeMap<String, String>,
    /// Measured speech level and the bus gain derived from it.
    pub bus: Mutex<SpeechBus>,
}

impl Inputs {
    /// `kind` names the variant in the log ("live" or "fallback"), so a
    /// page the fallback cannot fit is not read as one missing from air.
    fn variant(
        &self,
        kind: &str,
        rundown: &station_playout::Rundown,
        publication: Option<&Publication>,
        history: &AiredHistory,
        now_unix: i64,
    ) -> Variant {
        let block_index = rundown.block_index;
        let mut layout = self.layout.lock().unwrap();
        let plan = station_products::compile_with_history(
            &self.design,
            &self.station,
            rundown,
            publication,
            now_unix,
            history,
            &mut *layout,
        );
        for page in &plan.rejected {
            eprintln!(
                "station: block {block_index}: {kind} page `{}` of {} not aired: {}",
                page.title,
                page.product_id,
                page.reasons.join("; ")
            );
        }
        let credits: &[_] = publication.map_or(&[], |p| p.credits.as_slice());
        let cues = station_narration::compile_speech_with_credits(
            &plan,
            credits,
            &self.speaker,
            &self.catalog,
            &self.lexicon,
            &self.timebase,
            &mut *layout,
        );
        Variant::new(plan, cues, |template, page| {
            layout.renderer().page_capacity(template, page)
        })
    }

    /// Modification time and size of the publication file: a change means a
    /// new revision may be waiting.
    pub fn publication_stamp(&self) -> Option<(SystemTime, u64)> {
        let meta = std::fs::metadata(self.state.join(PUBLICATION_PATH)).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    }

    pub fn read_publication(&self) -> Option<Publication> {
        let path = self.state.join(PUBLICATION_PATH);
        let size = std::fs::metadata(&path).ok()?.len();
        if size > MAX_PUBLICATION_BYTES {
            eprintln!(
                "station: ignoring {} ({size} bytes is over the limit)",
                path.display()
            );
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        match serde_json::from_slice(&bytes) {
            Ok(publication) => Some(publication),
            Err(err) => {
                eprintln!("station: ignoring unreadable publication: {err}");
                None
            }
        }
    }

    /// Compile block `block_index`, starting at programme frame and Unix
    /// second `start`, as it airs from `now_unix` (the block start, or the
    /// moment a revision takes over the block on air). The first
    /// `held.len()` scenes keep the given frames; the rest are paced. The
    /// fallback variant airs on the live variant's frames.
    pub fn prepare(
        &self,
        block_index: u64,
        start: (u64, u64),
        held: &[(u64, u64)],
        publication: Option<&Publication>,
        history: &AiredHistory,
        now_unix: i64,
    ) -> Prepared {
        let (start_frame, start_unix) = start;
        let rundown = station_playout::compile_block(&self.design, block_index, start_unix);
        let live = self.variant(
            "live",
            &rundown.clone().hold(held),
            publication,
            history,
            now_unix,
        );
        let spans: Vec<(u64, u64)> = live
            .plan
            .scenes
            .iter()
            .map(|s| (s.start_frame, s.end_frame))
            .collect();
        let fallback = self.variant(
            "fallback",
            &rundown.hold(&spans),
            None,
            &AiredHistory::default(),
            start_unix.cast_signed(),
        );
        let valid_until = live
            .plan
            .publication_id
            .as_ref()
            .and(publication)
            .map(|p| p.valid_until_unix);
        let until = live_until(start_unix, valid_until, self.fps);
        let expired = expired_pages(&live.plan, self.fps);
        let spf = u64::from(self.timebase.sample_rate) / self.fps.max(1);
        let mut prepared = Prepared::new(live, fallback, until, (start_frame, spf));
        prepared.expired_pages = expired;
        prepared.urgent = urgent_ids(publication);
        prepared.content = publication.and_then(content_digest);
        if let Some(cache) = &self.speech {
            prepared.keys = prepared
                .live
                .cues
                .iter()
                .map(|c| cache.key_for(c))
                .collect();
        }
        self.load_clips(&prepared);
        prepared
    }

    /// What has aired lately, plus `planned` (the block before the one being
    /// compiled; only its drawn items), for least-recently-aired rotation.
    pub fn history(&self, planned: Option<&Prepared>) -> AiredHistory {
        let mut history = AiredHistory::default();
        history.add_as_aired(&aired::tail(&self.state));
        if let Some(p) = planned {
            history.add_plan(&p.live.drawn_plan(), self.fps);
        }
        history
    }
}

/// Prepared blocks shared by the planner and the two sources.
pub(super) struct Schedule {
    pub inputs: Inputs,
    blocks: Mutex<BTreeMap<u64, Arc<Prepared>>>,
    /// Bumped whenever a prepared block is added or replaced; the sources
    /// look again.
    pub version: AtomicU64,
    /// Programme frame most recently drawn.
    pub on_air: AtomicU64,
    /// The speech-bus gain (f32 bits), published with the clips.
    pub speech_gain: AtomicU32,
    /// Cache keys last written to the pin file.
    pub(super) pinned: Mutex<BTreeSet<String>>,
    /// The wall clock, in a real-time run without a requested start: a
    /// step in it moves the next block's start (`next_start`).
    wall: Option<WallClock>,
    /// Health counters: the measured wall-clock offset.
    counters: Arc<Counters>,
}

impl Schedule {
    pub fn new(inputs: Inputs, wall: Option<WallClock>, counters: Arc<Counters>) -> Self {
        Self {
            inputs,
            blocks: Mutex::new(BTreeMap::new()),
            version: AtomicU64::new(0),
            on_air: AtomicU64::new(0),
            speech_gain: AtomicU32::new(1.0f32.to_bits()),
            pinned: Mutex::new(BTreeSet::new()),
            wall,
            counters,
        }
    }

    pub fn get(&self, block_index: u64) -> Option<Arc<Prepared>> {
        self.blocks.lock().unwrap().get(&block_index).cloned()
    }

    pub fn samples_per_frame(&self) -> u64 {
        u64::from(self.inputs.timebase.sample_rate) / self.inputs.fps.max(1)
    }

    pub fn speech_gain(&self) -> f32 {
        f32::from_bits(self.speech_gain.load(Ordering::Relaxed))
    }

    /// The prepared block holding programme frame `frame`, with its index
    /// and the frame's place in it. Never compiles.
    pub fn locate(&self, frame: u64) -> Option<(u64, u64, Arc<Prepared>)> {
        let blocks = self.blocks.lock().unwrap();
        blocks
            .iter()
            .rev()
            .find(|(_, p)| p.start_frame <= frame && frame < p.end_frame())
            .map(|(index, p)| (*index, frame - p.start_frame, Arc::clone(p)))
    }

    /// The first block of a run (docs/08 "Content sets the pace").
    pub fn boot(&self, start: &Opening) -> Arc<Prepared> {
        let prepared = self.compile(
            start.block_index,
            (start.start_frame, start.start_unix),
            &start.held,
        );
        if !start.held.is_empty() {
            eprintln!(
                "station: resuming block {} at frame {} of its {} scene",
                start.block_index,
                start.first_frame - start.start_frame,
                prepared
                    .live
                    .plan
                    .scenes
                    .get(start.held.len() - 1)
                    .map_or("", |s| s.product_id.as_str())
            );
        }
        self.insert(start.block_index, Arc::new(prepared), true)
    }

    /// Compile block `block_index` at `start` from the publication on disk,
    /// rotating against the block before it when that is prepared.
    fn compile(&self, block_index: u64, start: (u64, u64), held: &[(u64, u64)]) -> Prepared {
        let previous = block_index.checked_sub(1).and_then(|b| self.get(b));
        let history = self.inputs.history(previous.as_deref());
        let publication = self.inputs.read_publication();
        self.inputs.prepare(
            block_index,
            start,
            held,
            publication.as_ref(),
            &history,
            start.1.cast_signed(),
        )
    }

    /// Where the block after `current` starts: where it ends, on the
    /// programme timeline and in Unix seconds. With a wall clock, a block
    /// whose end the clock puts more than a second away from that second
    /// starts at the clock's second instead, so a step in the wall clock
    /// is absorbed at a block boundary and never cuts a scene; the flag
    /// says so.
    fn next_start(&self, current: &Prepared) -> ((u64, u64), bool) {
        let fps = self.inputs.fps.max(1);
        let nominal = current.start_unix() + current.frames() / fps;
        let start = (current.end_frame(), nominal);
        let Some(wall) = &self.wall else {
            return (start, false);
        };
        let on_air = self.on_air.load(Ordering::Relaxed);
        let left = current.end_frame().saturating_sub(on_air);
        let ends = wall() + Duration::from_nanos(left * 1_000_000_000 / fps);
        let wall_end = (ends + Duration::from_millis(500)).as_secs();
        let on_air_ms = i128::from(current.start_unix()) * 1000
            + i128::from(on_air.saturating_sub(current.start_frame)) * 1000 / i128::from(fps);
        let offset_ms = i128::try_from(wall().as_millis()).unwrap_or(i128::MAX) - on_air_ms;
        self.counters.clock_offset_ms.store(
            i64::try_from(offset_ms).unwrap_or(i64::MAX),
            Ordering::Relaxed,
        );
        if wall_end.abs_diff(nominal) > 1 {
            ((current.end_frame(), wall_end), true)
        } else {
            (start, false)
        }
    }

    /// Prepare the block after `current` unless it is prepared at the
    /// start `next_start` gives (a revision changed the length of
    /// `current`, or the wall clock stepped).
    pub fn ensure_next(&self, current: u64) {
        let Some(on) = self.get(current) else { return };
        let (start, resynced) = self.next_start(&on);
        let next = self.get(current + 1);
        if next.is_some_and(|n| (n.start_frame, n.start_unix()) == start) {
            return;
        }
        let mut prepared = self.compile(current + 1, start, &[]);
        prepared.resynced = resynced;
        if resynced {
            eprintln!(
                "station: the wall clock is {} ms from the programme; block {} starts at {} instead of {}",
                self.counters.clock_offset_ms.load(Ordering::Relaxed),
                current + 1,
                start.1,
                on.start_unix() + on.frames() / self.inputs.fps.max(1)
            );
        }
        self.insert(current + 1, Arc::new(prepared), true);
    }

    /// The block holding programme frame `frame`, preparing the blocks up
    /// to it when the clock has run past the last one (start-up, a long
    /// stall). A frame past a whole block that was never on air starts a
    /// block of its own there, logged.
    pub fn ensure_at(&self, frame: u64) -> Option<(u64, u64, Arc<Prepared>)> {
        if let Some(found) = self.locate(frame) {
            return Some(found);
        }
        let (last, last_block) = {
            let blocks = self.blocks.lock().unwrap();
            let (index, p) = blocks.last_key_value()?;
            (*index, Arc::clone(p))
        };
        if frame < last_block.start_frame {
            return None;
        }
        self.ensure_next(last);
        if let Some(found) = self.locate(frame) {
            return Some(found);
        }
        let skipped = self.get(last + 1)?;
        let fps = self.inputs.fps.max(1);
        let gap = frame - skipped.start_frame;
        eprintln!(
            "station: the programme ran {gap} frames past the start of block {}; it starts at frame {frame}",
            last + 1
        );
        let start = (frame, skipped.start_unix() + gap / fps);
        let prepared = self.compile(last + 1, start, &[]);
        self.insert(last + 1, Arc::new(prepared), true);
        self.locate(frame)
    }

    /// Write the ledger for the block on air.
    pub fn record(&self, block_index: u64) {
        let Some(on) = self.get(block_index) else {
            return;
        };
        let ledger = Ledger {
            block_index,
            start_frame: on.start_frame,
            start_unix: on.start_unix(),
            scenes: on.scene_spans(),
        };
        if let Err(err) = ledger.write(&self.inputs.state) {
            eprintln!("station: programme ledger not written: {err}");
        }
    }

    fn insert(&self, block_index: u64, prepared: Arc<Prepared>, replace: bool) -> Arc<Prepared> {
        let mut blocks = self.blocks.lock().unwrap();
        let entry = if replace {
            blocks.insert(block_index, Arc::clone(&prepared));
            prepared
        } else {
            blocks.entry(block_index).or_insert(prepared).clone()
        };
        self.version.fetch_add(1, Ordering::Relaxed);
        while blocks.len() > KEEP_BLOCKS {
            let oldest = *blocks.keys().next().unwrap();
            if oldest >= block_index {
                break;
            }
            blocks.remove(&oldest);
        }
        entry
    }

    /// Compile `publication` into the block on air and the next one.
    ///
    /// The block on air changes over at the next scene start at least a
    /// second ahead: the scenes that have begun two seconds ahead are held
    /// to the old plan's frames, so the new plan's next scene starts where
    /// the old one's does. A new correction re-paces the scene on air and
    /// takes the new plan's next page boundary at once; a new urgent
    /// bulletin re-paces it too and takes over from the frame its alert
    /// starts (the product compiler inserts the full-screen bulletin at the
    /// next eligible boundary after it). The next block is replaced whole,
    /// starting where the block on air now ends. Old-revision speech after
    /// the takeover is faded or dropped and its queued requests withdrawn.
    ///
    /// A revision that airs what the block's plan was compiled from
    /// (`Publication::content_digest`), while that plan stays valid to the
    /// block's end, is not compiled: the plan airs on, and the as-aired log
    /// keeps naming the revision it was compiled from (docs/08 "Revision
    /// churn").
    pub fn revise(&self, publication: &Publication) {
        let fps = self.inputs.fps;
        let Some((current, _, _)) = self.locate(self.on_air.load(Ordering::Relaxed)) else {
            return;
        };
        let content = content_digest(publication);
        let fresh_urgent = urgent_ids(Some(publication));
        for block_index in [current, current + 1] {
            let Some(old) = self.get(block_index) else {
                continue;
            };
            let top = old.layer(u64::MAX);
            if top.live.plan.publication_id.as_deref() == Some(publication.publication_id.as_str())
                && top.live.plan.publication_revision == Some(publication.revision)
            {
                continue;
            }
            // A plan compiled without its publication (one already
            // expired) is never kept for a revision that is current.
            if let Some(kept) = top.live.plan.publication_revision
                && content.is_some()
                && top.content == content
                && top.live_until >= top.frames()
            {
                eprintln!(
                    "station: revision {}: nothing on air changes, kept plan of revision {kept} in block {block_index}",
                    publication.revision
                );
                continue;
            }
            let urgent = fresh_urgent.iter().any(|id| !top.urgent.contains(id));
            let (start, held, from_unix) = if block_index == current {
                let frame = self
                    .on_air
                    .load(Ordering::Relaxed)
                    .saturating_sub(old.start_frame);
                // Whole seconds: the compiler's clock is Unix seconds.
                let from = (frame + 2 * fps).div_ceil(fps) * fps;
                let held: Vec<(u64, u64)> = old
                    .scene_spans()
                    .into_iter()
                    .take_while(|(s, e)| if urgent { *e <= from } else { *s <= from })
                    .collect();
                let start = (old.start_frame, old.start_unix());
                (start, held, (old.start_unix() + from / fps).cast_signed())
            } else {
                let Some(on) = self.get(current) else {
                    continue;
                };
                let (start, _) = self.next_start(&on);
                (start, Vec::new(), start.1.cast_signed())
            };
            let previous = block_index.checked_sub(1).and_then(|b| self.get(b));
            let history = self.inputs.history(previous.as_deref());
            let mut fresh = self.inputs.prepare(
                block_index,
                start,
                &held,
                Some(publication),
                &history,
                from_unix,
            );
            // Read the position again: compiling took time.
            let on_air = self.on_air.load(Ordering::Relaxed);
            if on_air >= old.end_frame() {
                continue;
            }
            if block_index == current {
                let frame = on_air.saturating_sub(old.start_frame);
                let alert = fresh
                    .live
                    .plan
                    .alert
                    .as_ref()
                    .filter(|a| {
                        fresh_urgent
                            .iter()
                            .filter(|id| !top.urgent.contains(id))
                            .any(|id| *id == format!("bulletin:{}", a.bulletin_id))
                    })
                    .map(|a| a.from_frame.max(frame + 2));
                let correction = fresh_urgent
                    .iter()
                    .any(|id| id.starts_with("correction:") && !top.urgent.contains(id));
                let (swap, why) = match alert {
                    Some(at) => (Some(at), Substitution::UrgentTakeover),
                    None if correction => (
                        next_page_start(&fresh.live.plan, frame + fps).or(Some(frame + fps)),
                        Substitution::UrgentTakeover,
                    ),
                    None => (
                        takeover_frame(&top.live.plan, &fresh.live.plan, frame + fps),
                        Substitution::RevisionTakeover,
                    ),
                };
                let ends = top.frames().min(fresh.frames());
                let Some(swap) = swap.filter(|s| *s < ends) else {
                    eprintln!(
                        "station: revision {} arrived with no scene boundary left in block {block_index}; \
                         it airs from the next block",
                        publication.revision
                    );
                    continue;
                };
                // An alert already on air stays up across the takeover.
                if let (Some(new), Some(was)) = (&mut fresh.live.plan.alert, &top.live.plan.alert)
                    && new.bulletin_id == was.bulletin_id
                {
                    new.from_frame = new.from_frame.min(was.from_frame);
                }
                fresh.swap_frame = swap;
                fresh.before = Some(Arc::clone(&old));
                fresh.takeover = Some(why);
                eprintln!(
                    "station: revision {} takes over block {block_index} at frame {swap} ({why:?})",
                    publication.revision
                );
            }
            fresh.publish_clips();
            let fresh = Arc::new(fresh);
            self.withdraw_superseded(&old, &fresh);
            self.insert(block_index, fresh, true);
            if block_index == current {
                self.record(current);
            }
        }
        // The block on air may now end elsewhere: the next one follows it.
        self.ensure_next(current);
    }

    /// Measure the wall clock against the programme on air and, when it
    /// has stepped, move the next block's start (`ensure_next`).
    pub fn follow_wall_clock(&self) {
        if self.wall.is_none() {
            return;
        }
        if let Some((current, ..)) = self.locate(self.on_air.load(Ordering::Relaxed)) {
            self.ensure_next(current);
        }
    }
}
