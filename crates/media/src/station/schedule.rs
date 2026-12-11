//! What the planner compiles from (`Inputs`) and the prepared blocks shared
//! by the planner and the two sources (`Schedule`), including how a new
//! revision takes over the block on air.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use station_audio::SpeechBus;
use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::Substitution;
use station_narration::{Catalog, Lexicon, SpeechCache};
use station_products::AiredHistory;
use station_renderer::Layout;

use super::aired;
use super::plan::{
    Prepared, Variant, expired_pages, live_until, next_page_start, takeover_frame, urgent_ids,
};

pub(super) const PUBLICATION_PATH: &str = "publication/current.json";
/// Publications larger than this are ignored rather than parsed.
const MAX_PUBLICATION_BYTES: u64 = 8 * 1024 * 1024;
/// Prepared blocks kept in memory (previous, current, next).
const KEEP_BLOCKS: usize = 3;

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
    pub block_samples: u64,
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
    pub fn frames_per_block(&self) -> u64 {
        u64::from(self.design.flavor.block_seconds) * self.fps
    }

    fn variant(
        &self,
        block_index: u64,
        publication: Option<&Publication>,
        history: &AiredHistory,
        now_unix: i64,
    ) -> Variant {
        let rundown = station_playout::compile_block(&self.design, block_index);
        let mut layout = self.layout.lock().unwrap();
        let plan = station_products::compile_with_history(
            &self.design,
            &self.station,
            &rundown,
            publication,
            now_unix,
            history,
            &mut *layout,
        );
        for page in &plan.rejected {
            eprintln!(
                "station: block {block_index}: page `{}` of {} not aired: {}",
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

    /// Compile a block as it airs from `now_unix` (the block start, or the
    /// moment a revision takes over the block on air).
    pub fn prepare(
        &self,
        block_index: u64,
        publication: Option<&Publication>,
        history: &AiredHistory,
        now_unix: i64,
    ) -> Prepared {
        let live = self.variant(block_index, publication, history, now_unix);
        let start = live.plan.block_start_unix.cast_signed();
        let fallback = self.variant(block_index, None, &AiredHistory::default(), start);
        let valid_until = live
            .plan
            .publication_id
            .as_ref()
            .and(publication)
            .map(|p| p.valid_until_unix);
        let until = live_until(live.plan.block_start_unix, valid_until, self.fps);
        let expired = expired_pages(&live.plan, self.fps);
        let spf = self.block_samples / (self.frames_per_block()).max(1);
        let mut prepared = Prepared::new(
            live,
            fallback,
            until,
            (block_index * self.block_samples, spf),
        );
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
    /// Bumped whenever a prepared block is replaced; the sources re-fetch.
    pub version: AtomicU64,
    /// Absolute frame most recently drawn (block * frames + frame).
    pub on_air: AtomicU64,
    pub frames_per_block: u64,
    /// The speech-bus gain (f32 bits), published with the clips.
    pub speech_gain: AtomicU32,
    /// Cache keys last written to the pin file.
    pub(super) pinned: Mutex<BTreeSet<String>>,
}

impl Schedule {
    pub fn new(inputs: Inputs, frames_per_block: u64) -> Self {
        Self {
            inputs,
            blocks: Mutex::new(BTreeMap::new()),
            version: AtomicU64::new(0),
            on_air: AtomicU64::new(0),
            frames_per_block,
            speech_gain: AtomicU32::new(1.0f32.to_bits()),
            pinned: Mutex::new(BTreeSet::new()),
        }
    }

    pub fn get(&self, block_index: u64) -> Option<Arc<Prepared>> {
        self.blocks.lock().unwrap().get(&block_index).cloned()
    }

    pub fn speech_gain(&self) -> f32 {
        f32::from_bits(self.speech_gain.load(Ordering::Relaxed))
    }

    /// Prepare a block unless it already exists. Returns it either way.
    pub fn ensure(&self, block_index: u64) -> Arc<Prepared> {
        if let Some(found) = self.get(block_index) {
            return found;
        }
        let previous = block_index.checked_sub(1).and_then(|b| self.get(b));
        let history = self.inputs.history(previous.as_deref());
        let publication = self.inputs.read_publication();
        let start = self.block_start_unix(block_index);
        let prepared =
            Arc::new(
                self.inputs
                    .prepare(block_index, publication.as_ref(), &history, start),
            );
        self.insert(block_index, prepared, false)
    }

    fn block_start_unix(&self, block_index: u64) -> i64 {
        (block_index * u64::from(self.inputs.design.flavor.block_seconds)).cast_signed()
    }

    fn insert(&self, block_index: u64, prepared: Arc<Prepared>, replace: bool) -> Arc<Prepared> {
        let mut blocks = self.blocks.lock().unwrap();
        let entry = if replace {
            blocks.insert(block_index, Arc::clone(&prepared));
            self.version.fetch_add(1, Ordering::Relaxed);
            prepared
        } else {
            blocks.entry(block_index).or_insert(prepared).clone()
        };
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
    /// The block on air changes over at the first page boundary both
    /// revisions share at least one second ahead, else at the new plan's
    /// next page boundary. A new correction takes the new plan's next page
    /// boundary at once; a new urgent bulletin takes over from the frame its
    /// alert starts (the product compiler places the full-screen bulletin at
    /// the next eligible boundary after it). The next block is replaced
    /// whole. Old-revision speech after the takeover is faded or dropped and
    /// its queued requests withdrawn.
    ///
    /// A revision that airs what the block's plan was compiled from
    /// (`Publication::content_digest`), while that plan stays valid to the
    /// block's end, is not compiled: the plan airs on, and the as-aired log
    /// keeps naming the revision it was compiled from (docs/08 "Revision
    /// churn").
    pub fn revise(&self, publication: &Publication) {
        let fps = self.inputs.fps;
        let on_air = self.on_air.load(Ordering::Relaxed);
        let current = on_air / self.frames_per_block;
        let content = content_digest(publication);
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
                && top.live_until >= self.frames_per_block
            {
                eprintln!(
                    "station: revision {}: nothing on air changes, kept plan of revision {kept} in block {block_index}",
                    publication.revision
                );
                continue;
            }
            let previous = block_index.checked_sub(1).and_then(|b| self.get(b));
            let history = self.inputs.history(previous.as_deref());
            let block_start = self.block_start_unix(block_index);
            let from_unix = if block_index == current {
                // Whole seconds: the compiler's clock is Unix seconds.
                block_start
                    + ((on_air % self.frames_per_block + 2 * fps).div_ceil(fps)).cast_signed()
            } else {
                block_start
            };
            let mut fresh =
                self.inputs
                    .prepare(block_index, Some(publication), &history, from_unix);
            // Read the position again: compiling took time.
            let on_air = self.on_air.load(Ordering::Relaxed);
            let now = on_air / self.frames_per_block;
            if block_index < now {
                continue;
            }
            let urgent: Vec<&String> = fresh
                .urgent
                .iter()
                .filter(|id| !top.urgent.contains(id))
                .collect();
            if block_index == now {
                let frame = on_air % self.frames_per_block;
                let alert = fresh
                    .live
                    .plan
                    .alert
                    .as_ref()
                    .filter(|a| {
                        urgent
                            .iter()
                            .any(|id| **id == format!("bulletin:{}", a.bulletin_id))
                    })
                    .map(|a| a.from_frame.max(frame + 2));
                let correction = urgent.iter().any(|id| id.starts_with("correction:"));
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
                let Some(swap) = swap.filter(|s| *s < self.frames_per_block) else {
                    eprintln!(
                        "station: revision {} arrived with no page boundary left in block {block_index}; \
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
        }
    }
}
