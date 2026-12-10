//! The real programme: the live publication compiled into pages, drawn by the
//! renderer, captioned and mixed with speech and music.
//!
//! Everything that touches a file (publication, speech cache, as-aired log)
//! happens on the planner thread. The frame and audio sources only read
//! prepared, in-memory blocks; per frame they do integer comparisons and
//! atomic loads, and allocate only when the page, plan or track changes.

mod aired;
mod credit;
mod plan;
mod schedule;
mod speech;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_takeover;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use station_audio::{
    BedConfig, Library, MixConfig, Mixer, MusicBed, MusicPolicy, PlayHistory, SpeechBus,
};
use station_contracts::Design;
use station_contracts::media::{AudioSource, FrameSource};
use station_contracts::scene::AiredVariant;
use station_narration::{Catalog, Lexicon, SpeechCache};
use station_renderer::Renderer;

use crate::controls::Controls;
use crate::stats::Counters;
use aired::{FrameNotes, PageEnded, PageTracker};
use credit::{CreditView, MusicCredit, TickerCredit};
use plan::Prepared;
use schedule::{Inputs, Schedule};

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
                schedule.ensure(block_index);
                schedule.ensure(block_index + 1);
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
    seen_version: u64,
    tracker: PageTracker,
    credit: CreditView,
    ticker: TickerCredit,
    fps: u64,
    samples_per_frame: u64,
    block_samples: u64,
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
    fn render(&mut self, block_index: u64, frame_in_block: u64, out: &mut [u8]) {
        let version = self.schedule.version.load(Ordering::Relaxed);
        let block_changed = self.current.as_ref().map(|(index, _)| *index) != Some(block_index);
        if block_changed || version != self.seen_version {
            self.seen_version = version;
            // Normally prepared a block ahead by the planner; compiled here
            // only at start-up or after a jump.
            let prepared = self.schedule.ensure(block_index);
            if block_changed {
                let _ = self.events.send(PlannerEvent::Started(block_index));
            }
            self.current = Some((block_index, prepared));
        }
        let frames_per_block = self.schedule.frames_per_block;
        self.schedule.on_air.store(
            block_index * frames_per_block + frame_in_block,
            Ordering::Relaxed,
        );
        let Some((_, top)) = &self.current else {
            return;
        };
        // The revision on air at this frame (a reference count, no copy).
        let prepared = Arc::clone(top.layer(frame_in_block));
        let revision = |p: &Prepared| p.live.plan.publication_revision.unwrap_or(0);
        crate::stats::set(&self.counters.revision_compiled, revision(top));
        crate::stats::set(&self.counters.revision_on_air, revision(&prepared));
        let (variant, kind) = prepared.variant(frame_in_block, self.controls.force_fallback());
        let sample = frame_in_block * self.samples_per_frame;
        let speech = prepared.caption_at(variant, sample);
        let speech = speech.as_deref();
        let epochs = self.epochs();
        let credit_due =
            speech.is_none() && self.credit.due(block_index * self.block_samples + sample);
        let music = self.credit.track();
        let caption = speech.or_else(|| music.filter(|_| credit_due).map(|(.., text)| text));
        let (plan, in_ticker) = self.ticker.plan(&prepared, kind, music);
        let notes = FrameNotes {
            music,
            credit_in_caption: credit_due && music.is_some(),
            credit_in_ticker: in_ticker,
        };
        if let Some(ended) =
            self.tracker
                .observe(block_index, frame_in_block, &prepared, kind, epochs, &notes)
        {
            let _ = self.events.send(PlannerEvent::PageEnded(Box::new(ended)));
        }
        let now = (plan.block_start_unix + frame_in_block / self.fps).cast_signed();
        self.renderer.draw(plan, frame_in_block, caption, now, out);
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
    block_samples: u64,
    /// The block, its prepared revision, clip version and whether speech
    /// is on: what the mixer currently holds.
    loaded: Option<(u64, u64, u64, bool)>,
    current: Option<(u64, Arc<Prepared>)>,
    seen_version: u64,
    credit_start: Option<u64>,
}

impl AudioSource for StationAudio {
    fn fill(&mut self, first_sample: u64, out: &mut [f32]) {
        let block_index = first_sample / self.block_samples;
        let version = self.schedule.version.load(Ordering::Relaxed);
        if self.current.as_ref().map(|(b, _)| *b) != Some(block_index)
            || version != self.seen_version
        {
            self.seen_version = version;
            self.current = self.schedule.get(block_index).map(|p| (block_index, p));
        }
        let wanted = self.current.as_ref().map(|(_, top)| {
            let spf = top.samples_per_frame.max(1);
            let frame = (first_sample - block_index * self.block_samples) / spf;
            let (_, kind) = top
                .layer(frame)
                .variant(frame, self.controls.force_fallback());
            let clips = top.clips_version.load(Ordering::Relaxed);
            (
                block_index,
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
            self.credit.publish(start, &track.id, &track.on_air_credit);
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

/// Block-relative samples of the forecast cues where a signature track
/// starts: the start of the station identification slot.
fn signature_cues(design: &Design, sample_rate: u32) -> Vec<u64> {
    design
        .flavor
        .slots
        .iter()
        .filter(|slot| slot.product_id == "station-id")
        .map(|slot| u64::from(slot.start_second) * u64::from(sample_rate))
        .collect()
}

/// Build the programme sources. `first_block` is prepared before returning so
/// the first frame never waits on a file.
pub fn build(
    config: &Path,
    state: &Path,
    design: &Design,
    controls: &Arc<Controls>,
    counters: &Arc<Counters>,
    first_block: u64,
) -> Result<(StationFrames, StationAudio), String> {
    let timebase = station_playout::Timebase::of(design);
    let fps = u64::from(timebase.fps);
    let samples_per_frame = timebase.samples_per_frame();
    let block_samples = u64::from(design.flavor.block_seconds) * u64::from(timebase.sample_rate);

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
        block_samples,
        fps,
        layout: Mutex::new(layout),
        manifests: manifest_hashes(config),
        bus: Mutex::new(SpeechBus::new(policy.stream_lufs)),
    };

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
    bed_config.block_samples = block_samples;
    bed_config.history_path = Some(history_path);
    bed_config.profile.signature_cues = signature_cues(design, timebase.sample_rate);
    let bed = MusicBed::new(
        library,
        bed_config,
        history,
        first_block * block_samples,
        true,
    );
    let mixer =
        Mixer::new(bed, MixConfig::from_policy(&policy)).with_programme_level(policy.stream_lufs);

    let frames_per_block = inputs.frames_per_block();
    let schedule = Arc::new(Schedule::new(inputs, frames_per_block));
    schedule
        .on_air
        .store(first_block * frames_per_block, Ordering::Relaxed);
    schedule.ensure(first_block);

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
            seen_version: 0,
            tracker: PageTracker::default(),
            credit: CreditView::new(Arc::clone(&credit), u64::from(timebase.sample_rate)),
            ticker: TickerCredit::default(),
            fps,
            samples_per_frame,
            block_samples,
        },
        StationAudio {
            schedule,
            mixer,
            controls: Arc::clone(controls),
            counters: Arc::clone(counters),
            credit,
            block_samples,
            loaded: None,
            current: None,
            seen_version: 0,
            credit_start: None,
        },
    ))
}
