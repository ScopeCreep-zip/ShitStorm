//! The real programme: the live publication compiled into pages, drawn by the
//! renderer, captioned and mixed with speech and music.
//!
//! Everything that touches a file (publication, speech cache, as-aired log)
//! happens on the planner thread. The frame and audio sources only read
//! prepared, in-memory blocks; per frame they do integer comparisons and
//! atomic loads, and allocate only when the page, plan or track changes.

mod aired;
mod credit;
mod drawn;
mod ledger;
mod plan;
mod revise;
mod schedule;
mod speech;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_programme;
#[cfg(test)]
mod tests_takeover;
#[cfg(test)]
mod tests_up_next;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use station_audio::{
    BedConfig, Library, MixConfig, Mixer, MusicBed, MusicPolicy, PlayHistory, SpeechBus,
};
use station_contracts::Design;
use station_contracts::media::{AudioSource, FrameSource};
use station_contracts::scene::AiredVariant;
use station_narration::{Catalog, Lexicon, SpeechCache};
use station_renderer::Renderer;

use crate::controls::Controls;
use crate::stats::{self, Counters};
use aired::{FrameNotes, PageEnded, PageTracker};
use credit::{CreditView, MusicCredit};
use drawn::{DrawnPlan, Timeline};
use ledger::Ledger;
use plan::Prepared;
use schedule::{Inputs, Schedule, WallClock};

enum PlannerEvent {
    Started(u64),
    PageEnded(Box<PageEnded>),
}

/// The planner compiles revisions (seconds of CPU) beside the frame, audio
/// and encoder threads. It must not starve them: a starved encoder falls
/// behind and the clock thread drops frames. So it runs at background
/// priority: nice 10 on Linux (a thread's nice value is its own there), the
/// utility QoS class on macOS.
fn lower_planner_priority() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: gettid has no preconditions; setpriority on this
        // thread's id changes only this thread's nice value.
        let failed =
            unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::gettid().cast_unsigned(), 10) }
                != 0;
        if failed {
            eprintln!(
                "station: planner priority not lowered: {}",
                std::io::Error::last_os_error()
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: sets the QoS class of the calling thread only.
        let code =
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
        if code != 0 {
            eprintln!("station: planner priority not lowered: error {code}");
        }
    }
}

fn planner(schedule: &Schedule, events: &mpsc::Receiver<PlannerEvent>) {
    lower_planner_priority();
    let inputs = &schedule.inputs;
    let mut stamp = inputs.publication_stamp();
    let mut last_poll = Instant::now();
    loop {
        match events.recv_timeout(Duration::from_secs(1)) {
            Ok(PlannerEvent::Started(block_index)) => {
                schedule.record(block_index);
                schedule.ensure_next(block_index);
                // Synthesis starts as soon as a block is prepared, not at
                // the next poll.
                schedule.top_up_speech();
            }
            Ok(PlannerEvent::PageEnded(ended)) => {
                aired::write(&inputs.state, &ended, inputs.fps, &inputs.manifests);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if last_poll.elapsed() < Duration::from_secs(1) {
            continue;
        }
        last_poll = Instant::now();
        // A new revision is compiled into the block on air and the next.
        let now = inputs.publication_stamp();
        if now != stamp {
            stamp = now;
            if let Some(publication) = inputs.read_publication() {
                schedule.revise(&publication);
            }
        }
        schedule.keep_next_prepared();
        schedule.top_up_speech();
    }
}

pub struct StationFrames {
    schedule: Arc<Schedule>,
    renderer: Renderer,
    controls: Arc<Controls>,
    counters: Arc<Counters>,
    events: Sender<PlannerEvent>,
    current: Option<(u64, Arc<Prepared>)>,
    /// The block prepared after the one on air, looked up again whenever
    /// a prepared block is added or replaced.
    next: Option<Arc<Prepared>>,
    seen_version: u64,
    tracker: PageTracker,
    credit: CreditView,
    drawn: DrawnPlan,
    fps: u64,
    samples_per_frame: u64,
}

impl StationFrames {
    fn epochs(&self) -> (u64, u64) {
        (
            self.counters.media_epoch.load(Ordering::Relaxed),
            self.counters.programme_epoch.load(Ordering::Relaxed),
        )
    }
}

impl FrameSource for StationFrames {
    fn render(&mut self, frame: u64, out: &mut [u8]) -> bool {
        let version = self.schedule.version.load(Ordering::Relaxed);
        let cached = self.current.as_ref().filter(|(_, p)| {
            version == self.seen_version && p.start_frame <= frame && frame < p.end_frame()
        });
        let (block_index, top) = if let Some((index, p)) = cached {
            (*index, Arc::clone(p))
        } else {
            self.seen_version = version;
            // Normally prepared a block ahead by the planner; compiled
            // here only at start-up or after a long stall.
            let Some((index, _, p)) = self.schedule.ensure_at(frame) else {
                eprintln!("station: no block holds programme frame {frame}");
                return false;
            };
            if self.current.as_ref().map(|(i, _)| *i) != Some(index) {
                let _ = self.events.send(PlannerEvent::Started(index));
                if p.resynced {
                    stats::inc(&self.counters.clock_resyncs);
                    let epoch = self
                        .counters
                        .programme_epoch
                        .fetch_add(1, Ordering::Relaxed)
                        + 1;
                    eprintln!(
                        "station: block {index} starts at the wall clock's second; programme epoch {epoch}"
                    );
                }
            }
            self.current = Some((index, Arc::clone(&p)));
            self.next = self.schedule.get(index + 1);
            (index, p)
        };
        let frame_in_block = frame - top.start_frame;
        self.schedule.on_air.store(frame, Ordering::Relaxed);
        stats::set(&self.counters.block_index, block_index);
        stats::set(&self.counters.frame_in_block, frame_in_block);
        // The revision on air at this frame (a reference count, no copy).
        let prepared = Arc::clone(top.layer(frame_in_block));
        let revision = |p: &Prepared| p.live.plan.publication_revision.unwrap_or(0);
        stats::set(&self.counters.revision_compiled, revision(&top));
        stats::set(&self.counters.revision_on_air, revision(&prepared));
        let forced = self.controls.force_fallback();
        let (variant, kind) = prepared.variant(frame_in_block, forced);
        let sample = frame_in_block * self.samples_per_frame;
        let speech = prepared.caption_at(variant, sample);
        let speech = speech.as_deref();
        let epochs = self.epochs();
        let music = self.credit.track();
        let timeline = Timeline {
            on_air: &top,
            next: self.next.as_ref(),
            forced,
            fps: self.fps,
        };
        let (plan, in_ticker) = self.drawn.plan(&prepared, kind, music, &timeline);
        let notes = FrameNotes {
            music,
            credit_in_ticker: in_ticker,
        };
        if let Some(ended) =
            self.tracker
                .observe(block_index, frame_in_block, &prepared, kind, epochs, &notes)
        {
            let _ = self.events.send(PlannerEvent::PageEnded(Box::new(ended)));
        }
        let now = (plan.block_start_unix + frame_in_block / self.fps).cast_signed();
        self.renderer.draw(plan, frame_in_block, speech, now, out);
        frame_in_block == 0
    }
}

impl Drop for StationFrames {
    fn drop(&mut self) {
        let epochs = self.epochs();
        if let Some(ended) = self.tracker.finish(epochs) {
            let _ = self.events.send(PlannerEvent::PageEnded(Box::new(ended)));
        }
    }
}

pub struct StationAudio {
    schedule: Arc<Schedule>,
    mixer: Mixer,
    controls: Arc<Controls>,
    counters: Arc<Counters>,
    credit: Arc<MusicCredit>,
    /// The block, its prepared revision, clip version and whether speech
    /// is on: what the mixer currently holds.
    loaded: Option<(u64, u64, u64, bool)>,
    current: Option<(u64, Arc<Prepared>)>,
    seen_version: u64,
    credit_start: Option<u64>,
}

impl StationAudio {
    /// Tell the music bed where block `index` starts and where its station
    /// identification, the signature cue, starts.
    fn mark(&mut self, index: u64, prepared: &Prepared) {
        let spf = prepared.samples_per_frame;
        let ident = prepared
            .live
            .plan
            .scenes
            .iter()
            .find(|s| s.product_id == "station-id")
            .map(|s| prepared.block_start_sample + s.start_frame * spf);
        self.mixer
            .bed_mut()
            .mark_block(index, prepared.block_start_sample, ident);
    }
}

impl AudioSource for StationAudio {
    fn fill(&mut self, first_sample: u64, out: &mut [f32]) {
        let frame = first_sample / self.schedule.samples_per_frame();
        let version = self.schedule.version.load(Ordering::Relaxed);
        let covers = |p: &Arc<Prepared>| p.start_frame <= frame && frame < p.end_frame();
        if version != self.seen_version || !self.current.as_ref().is_some_and(|(_, p)| covers(p)) {
            self.seen_version = version;
            self.current = self.schedule.locate(frame).map(|(index, _, p)| (index, p));
            if let Some((index, p)) = self.current.clone() {
                self.mark(index, &p);
                if let Some(next) = self.schedule.get(index + 1) {
                    self.mark(index + 1, &next);
                }
            }
        }
        let wanted = self.current.as_ref().map(|(index, top)| {
            let frame = frame - top.start_frame;
            let (_, kind) = top
                .layer(frame)
                .variant(frame, self.controls.force_fallback());
            let clips = top.clips_version.load(Ordering::Relaxed);
            (
                *index,
                Arc::as_ptr(top) as u64,
                clips,
                kind == AiredVariant::Live,
            )
        });
        if wanted != self.loaded {
            let speaking = self.loaded.is_some_and(|l| l.3);
            self.loaded = wanted;
            match (&self.current, wanted) {
                (Some((_, top)), Some((.., true))) => {
                    self.mixer.set_speech(top.clips().as_ref().clone());
                    self.mixer.set_speech_gain(self.schedule.speech_gain());
                }
                // Speech that is sounding when its variant leaves the air
                // (forced fallback, expiry) fades out; nothing new starts.
                _ if speaking => self.mixer.withdraw_speech(first_sample),
                _ => self.mixer.set_speech(Vec::new()),
            }
        }
        self.mixer.fill(first_sample, out);
        self.counters
            .loudness
            .publish(&self.mixer.loudness(), self.mixer.programme_trim_db());
        if let Some((start, track)) = self.mixer.music_at(first_sample)
            && self.credit_start != Some(start)
        {
            self.credit_start = Some(start);
            self.credit.publish(&track.id, &track.on_air_credit);
        }
    }
}

/// SHA-256 of each hash-pinned asset manifest, for the as-aired log.
fn manifest_hashes(config: &Path) -> BTreeMap<String, String> {
    crate::selftest::ASSET_MANIFESTS
        .iter()
        .map(|manifest| {
            let hash = std::fs::read(config.join(manifest)).map_or_else(
                |err| format!("unreadable: {}", err.kind()),
                |bytes| station_audio::library::sha256_hex(&bytes),
            );
            ((*manifest).to_string(), hash)
        })
        .collect()
}

/// Build the programme sources for a run that starts at programme frame
/// `now_frame` (Unix time times the frame rate). The
/// first block is prepared before returning so the first frame never waits
/// on a file: the block the programme ledger has on air when the run
/// resumes inside it, otherwise the next one (docs/08 "Content sets the
/// pace"), and the block after it. With `wall_clock` a step in the wall clock moves the start of
/// the next block. Returns the sources and the run's first programme frame.
pub fn build(
    config: &Path,
    state: &Path,
    design: &Design,
    (controls, counters): (&Arc<Controls>, &Arc<Counters>),
    now_frame: u64,
    wall_clock: bool,
) -> Result<(StationFrames, StationAudio, u64), String> {
    let timebase = station_playout::Timebase::of(design);
    let fps = u64::from(timebase.fps);
    let samples_per_frame = timebase.samples_per_frame();

    let renderer = Renderer::new(config).map_err(|err| format!("renderer: {err}"))?;
    for warning in renderer.warnings() {
        eprintln!("station: renderer: {warning}");
    }
    let layout = station_renderer::Layout::new(config).map_err(|err| format!("layout: {err}"))?;

    let catalog =
        Catalog::load(&config.join(station_narration::CATALOG_PATH)).map_err(|e| e.join("; "))?;
    let lexicon = Lexicon::load(&config.join(station_narration::LEXICON_PATH))?;
    // Speech is optional: with no approved voice the station airs captions only.
    let speech = match SpeechCache::load(config, state) {
        Ok(cache) => Some(cache),
        Err(err) => {
            eprintln!("station: speech disabled: {err}");
            None
        }
    };

    let policy = MusicPolicy::load(&config.join("production/music/policy.json"))
        .map_err(|err| format!("music policy: {err}"))?;
    let inputs = Inputs {
        design: design.clone(),
        station: station_products::Station::load(config)
            .map_err(|err| format!("station: {err}"))?,
        speaker: station_narration::Station::load(&config.join(station_narration::STATION_PATH))?,
        catalog,
        lexicon,
        timebase: station_narration::Timebase {
            sample_rate: timebase.sample_rate,
            fps_num: timebase.fps,
            fps_den: 1,
        },
        speech,
        state: state.to_path_buf(),
        fps,
        layout: Mutex::new(layout),
        manifests: manifest_hashes(config),
        bus: Mutex::new(SpeechBus::new(policy.stream_lufs)),
    };

    let start = ledger::start(Ledger::read(state).as_ref(), now_frame, fps);
    let wall: Option<WallClock> = wall_clock.then(|| {
        Box::new(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
        }) as WallClock
    });
    let schedule = Arc::new(Schedule::new(inputs, wall, Arc::clone(counters)));
    schedule.on_air.store(start.first_frame, Ordering::Relaxed);
    schedule.boot(&start);
    // Up next reads its rows' times from the next block, so it is ready
    // before the first frame (docs/08 "Up next times").
    schedule.ensure_next(start.block_index);

    let library = Library::load(&config.join("production/music/catalog.json"), &policy)
        .map_err(|err| format!("music catalog: {err}"))?;
    eprintln!(
        "station: music library has {} eligible track(s), {} not eligible",
        library.tracks.len(),
        library.rejected.len()
    );
    let history_path = state.join(PlayHistory::FILE);
    let history = PlayHistory::load(&history_path).unwrap_or_else(|err| {
        eprintln!("station: music history unreadable ({err}); starting with an empty history");
        PlayHistory::default()
    });
    let mut bed_config = BedConfig::from_policy(&policy);
    bed_config.history_path = Some(history_path);
    let bed = MusicBed::new(
        library,
        bed_config,
        history,
        start.first_frame * samples_per_frame,
        true,
    );
    let mixer =
        Mixer::new(bed, MixConfig::from_policy(&policy)).with_programme_level(policy.stream_lufs);

    let (events, receiver) = mpsc::channel();
    {
        let schedule = Arc::clone(&schedule);
        thread::Builder::new()
            .name("planner".into())
            .spawn(move || planner(&schedule, &receiver))
            .map_err(|err| format!("planner thread: {err}"))?;
    }

    let credit = Arc::new(MusicCredit::default());
    counters.loudness.set_target(policy.stream_lufs);
    Ok((
        StationFrames {
            schedule: Arc::clone(&schedule),
            renderer,
            controls: Arc::clone(controls),
            counters: Arc::clone(counters),
            events,
            current: None,
            next: None,
            seen_version: 0,
            tracker: PageTracker::default(),
            credit: CreditView::new(Arc::clone(&credit)),
            drawn: DrawnPlan::default(),
            fps,
            samples_per_frame,
        },
        StationAudio {
            schedule,
            mixer,
            controls: Arc::clone(controls),
            counters: Arc::clone(counters),
            credit,
            loaded: None,
            current: None,
            seen_version: 0,
            credit_start: None,
        },
        start.first_frame,
    ))
}
