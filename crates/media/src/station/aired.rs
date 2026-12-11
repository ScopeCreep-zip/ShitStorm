//! The as-aired log: one record per page, written when the page ends, from
//! what the frame source actually drew.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;

use station_contracts::aired::{AIRED_INDEX_PATH, AiredIndex};
use station_contracts::scene::{
    AiredMusic, AiredPage, AiredVariant, PageBody, SpeechCue, Substitution,
};

use super::plan::{Prepared, listed};

pub(super) const AS_AIRED_PATH: &str = "playout/as-aired.jsonl";
/// How much of the log's end is read back for rotation. The history
/// period turns once per history airing, about hourly, so its four
/// periods need over three hours of the log; at about 1.4 kB a page and
/// 35 pages a block (the pod, 10 Dec 2026) 512 kB held 1.9 hours, and
/// the quarter and year never came round. 2 MiB holds about seven hours
/// (docs/08 "History feature").
const TAIL_BYTES: u64 = 2 * 1024 * 1024;

/// The end of the as-aired log, starting at a line boundary.
pub(super) fn tail(state: &Path) -> String {
    let Ok(mut file) = std::fs::File::open(state.join(AS_AIRED_PATH)) else {
        return String::new();
    };
    let len = file.metadata().map_or(0, |m| m.len());
    let from = len.saturating_sub(TAIL_BYTES);
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    match (from > 0, text.find('\n')) {
        (true, Some(cut)) => text[cut + 1..].to_string(),
        (true, None) => String::new(),
        (false, _) => text.into_owned(),
    }
}

/// What else was on air with a frame: the music and where its credit was.
#[derive(Default)]
pub(super) struct FrameNotes<'a> {
    /// The track sounding: a version that changes with every new track, its
    /// id and its credit.
    pub music: Option<(u64, &'a str, &'a str)>,
    pub credit_in_ticker: bool,
}

/// A page that has left the air.
pub(super) struct PageEnded {
    pub block_index: u64,
    pub prepared: Arc<Prepared>,
    pub variant: AiredVariant,
    pub scene: usize,
    pub page: usize,
    /// Half-open block frames it was drawn for, and where it was planned
    /// to end.
    pub start_frame: u64,
    pub end_frame: u64,
    pub planned_end: u64,
    pub media_epoch: u64,
    pub programme_epoch: u64,
    pub music: Vec<AiredMusic>,
}

/// The page being drawn, tracked by the frame source. Observing a frame is
/// a few integer comparisons unless the page or the music changed.
#[derive(Default)]
pub(super) struct PageTracker {
    on_air: Option<OnAir>,
}

struct OnAir {
    block_index: u64,
    prepared: Arc<Prepared>,
    variant: AiredVariant,
    scene: usize,
    page: usize,
    /// The page's planned range.
    planned: (u64, u64),
    start_frame: u64,
    last_frame: u64,
    music: Vec<AiredMusic>,
    music_version: Option<u64>,
}

impl OnAir {
    fn note(&mut self, notes: &FrameNotes<'_>) {
        let Some((version, id, credit)) = notes.music else {
            return;
        };
        if self.music_version != Some(version) {
            self.music_version = Some(version);
            self.music.push(AiredMusic {
                track_id: id.to_string(),
                credit: credit.to_string(),
                credit_in_ticker: false,
            });
        }
        if let Some(last) = self.music.last_mut() {
            last.credit_in_ticker |= notes.credit_in_ticker;
        }
    }
}

impl PageTracker {
    /// Note that `frame` of `block_index` was drawn from `prepared`'s
    /// `variant`. Returns the page that just ended, if one did.
    pub fn observe(
        &mut self,
        block_index: u64,
        frame: u64,
        prepared: &Arc<Prepared>,
        variant: AiredVariant,
        epochs: (u64, u64),
        notes: &FrameNotes<'_>,
    ) -> Option<PageEnded> {
        if let Some(on) = &mut self.on_air
            && on.block_index == block_index
            && on.variant == variant
            && Arc::ptr_eq(&on.prepared, prepared)
            && on.planned.0 <= frame
            && frame < on.planned.1
            && frame >= on.start_frame
        {
            on.last_frame = frame;
            on.note(notes);
            return None;
        }
        let ended = self.finish(epochs);
        let plan = if variant == AiredVariant::Live {
            &prepared.live
        } else {
            &prepared.fallback
        };
        self.on_air = plan.page_at(frame).map(|(scene, page)| {
            let p = &plan.plan.scenes[scene].pages[page];
            let mut on = OnAir {
                block_index,
                prepared: Arc::clone(prepared),
                variant,
                scene,
                page,
                planned: (p.start_frame, p.end_frame),
                start_frame: frame,
                last_frame: frame,
                music: Vec::new(),
                music_version: None,
            };
            on.note(notes);
            on
        });
        ended
    }

    /// End the page on air, if any.
    pub fn finish(&mut self, (media_epoch, programme_epoch): (u64, u64)) -> Option<PageEnded> {
        self.on_air.take().map(|on| PageEnded {
            block_index: on.block_index,
            prepared: on.prepared,
            variant: on.variant,
            scene: on.scene,
            page: on.page,
            start_frame: on.start_frame,
            end_frame: on.last_frame + 1,
            planned_end: on.planned.1,
            media_epoch,
            programme_epoch,
            music: on.music,
        })
    }
}

fn shown(cue: &SpeechCue) -> impl Iterator<Item = &str> {
    std::iter::once(cue.caption.as_str()).chain(cue.caption_parts.iter().map(|p| p.text.as_str()))
}

fn sha256_hex(text: &str) -> String {
    station_audio::library::sha256_hex(text.as_bytes())
}

/// Why the page differs from the plan.
fn substitutions(
    ended: &PageEnded,
    scene_fallback: bool,
    body: &PageBody,
    speech: (&[&SpeechCue], usize),
    withdrawn: bool,
) -> Vec<Substitution> {
    let prepared = &ended.prepared;
    let mut out = Vec::new();
    if scene_fallback {
        out.push(Substitution::SceneFallback);
    }
    match ended.variant {
        AiredVariant::Live => {}
        AiredVariant::ForcedFallback => out.push(Substitution::ForcedFallback),
        AiredVariant::ExpiredFallback if ended.start_frame >= prepared.live_until => {
            out.push(Substitution::PublicationExpired);
        }
        AiredVariant::ExpiredFallback => out.push(Substitution::PageExpired),
    }
    if prepared.before.is_some() && ended.start_frame == prepared.swap_frame {
        out.extend(prepared.takeover);
    }
    if prepared.before.is_some() && matches!(body, PageBody::Bulletin { .. }) {
        out.push(Substitution::BulletinInserted);
    }
    let (cues, voiced) = speech;
    if ended.variant == AiredVariant::Live && voiced < cues.len() {
        out.push(Substitution::SpeechMissing);
    }
    if withdrawn {
        out.push(Substitution::SpeechWithdrawn);
    }
    out
}

/// The record for an ended page.
pub(super) fn record(
    ended: &PageEnded,
    fps: u64,
    manifests: &BTreeMap<String, String>,
) -> Option<AiredPage> {
    let live = ended.variant == AiredVariant::Live;
    let variant = if live {
        &ended.prepared.live
    } else {
        &ended.prepared.fallback
    };
    let scene = variant.plan.scenes.get(ended.scene)?;
    let page = scene.pages.get(ended.page)?;
    let spf = ended.prepared.samples_per_frame;
    let (from, to) = (ended.start_frame * spf, ended.end_frame * spf);
    let cues: Vec<&SpeechCue> = variant
        .cues
        .iter()
        .filter(|c| c.start_sample < to && c.end_sample > from)
        .collect();
    let base = ended.prepared.block_start_sample;
    let clips = if live {
        ended.prepared.clips()
    } else {
        Arc::default()
    };
    let voiced: Vec<&SpeechCue> = cues
        .iter()
        .copied()
        .filter(|c| clips.iter().any(|clip| clip.start == base + c.start_sample))
        .collect();
    let cut = base + to;
    let withdrawn = ended.end_frame < ended.planned_end
        && clips
            .iter()
            .any(|c| c.start < cut && cut < c.start + c.samples.len() as u64);
    let mut speech_template_ids: Vec<String> = Vec::new();
    for id in cues.iter().flat_map(|c| &c.template_ids) {
        if !speech_template_ids.contains(id) {
            speech_template_ids.push(id.clone());
        }
    }
    let start = variant.plan.block_start_unix.cast_signed();
    let fps = fps.max(1).cast_signed();
    Some(AiredPage {
        block_index: ended.block_index,
        product_id: scene.product_id.clone(),
        slot_index: scene.slot_index,
        page_index: ended.page,
        title: page.title.clone(),
        start_frame: ended.start_frame,
        end_frame: ended.end_frame,
        start_unix: start + ended.start_frame.cast_signed() / fps,
        end_unix: start + ended.end_frame.cast_signed() / fps,
        variant: ended.variant,
        scene_fallback: scene.fallback,
        publication_id: variant.plan.publication_id.clone(),
        publication_revision: variant.plan.publication_revision,
        media_epoch: ended.media_epoch,
        programme_epoch: ended.programme_epoch,
        captions: cues
            .iter()
            .flat_map(|c| shown(c))
            .map(str::to_string)
            .collect(),
        speech_cues: cues.len(),
        speech_clips: voiced.len(),
        credit_ids: page.credit_ids.clone(),
        evidence_ids: variant.drawn_evidence(ended.scene, ended.page).to_vec(),
        items: listed(&page.body).unwrap_or(1),
        items_drawn: variant.drawn_items(ended.scene, ended.page),
        template: scene.template.clone(),
        scene_sha256: serde_json::to_string(scene).map_or_default(|json| sha256_hex(&json)),
        manifest_sha256: manifests.clone(),
        spoken: voiced.iter().map(|c| c.spoken.clone()).collect(),
        speech_template_ids,
        music: ended.music.clone(),
        substitutions: substitutions(
            ended,
            scene.fallback.is_some(),
            &page.body,
            (&cues, voiced.len()),
            withdrawn,
        ),
    })
}

/// Append the record for an ended page to the log.
pub(super) fn write(
    state: &Path,
    ended: &PageEnded,
    fps: u64,
    manifests: &BTreeMap<String, String>,
) {
    let Some(page) = record(ended, fps, manifests) else {
        return;
    };
    update_index(state, &page);
    let line = match serde_json::to_string(&page) {
        Ok(line) => line,
        Err(err) => {
            eprintln!("station: as-aired record not serialised: {err}");
            return;
        }
    };
    let path = state.join(AS_AIRED_PATH);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut file| writeln!(file, "{line}"));
    if let Err(err) = written {
        eprintln!("station: as-aired log: {err}");
    }
}

/// Note the page's items in the newsroom's read-only aired-items index,
/// replaced by rename so a reader never sees a partial file. An unreadable
/// index is logged and rebuilt from this page on: it is a projection of
/// the log, which stays complete.
fn update_index(state: &Path, page: &AiredPage) {
    let path = state.join(AIRED_INDEX_PATH);
    let mut index = match std::fs::read_to_string(&path) {
        Ok(text) => AiredIndex::from_json(&text).unwrap_or_else(|err| {
            eprintln!("station: aired index unreadable, rebuilding: {err}");
            AiredIndex::default()
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => AiredIndex::default(),
        Err(err) => {
            eprintln!("station: aired index not read: {err}");
            return;
        }
    };
    if !index.record(page) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("json.tmp");
    let written = serde_json::to_vec(&index)
        .map_err(std::io::Error::from)
        .and_then(|bytes| {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(err) = written {
        eprintln!("station: aired index {}: {err}", path.display());
    }
}
