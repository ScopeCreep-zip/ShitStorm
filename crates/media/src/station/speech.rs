//! Speech for prepared blocks: loading finished clips through the speech
//! bus, queueing sentences within the lookahead, pinning the clips of the
//! active rundown and withdrawing requests a new revision superseded.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use station_audio::SpeechClip;
use station_contracts::scene::SpeechCue;
use station_narration::retime_caption_parts;
use station_narration::tts::{self, Enqueued, SpeechPlan};

use super::plan::{Prepared, Variant, priority};
use super::schedule::{Inputs, Schedule};

impl Inputs {
    /// Pick up whatever the speech worker has finished for this block. Each
    /// new clip is measured into the speech bus; the mixer applies the bus
    /// gain to all clips alike.
    pub fn load_clips(&self, prepared: &Prepared) -> Option<f32> {
        let cache = self.speech.as_ref()?;
        let mut added = false;
        {
            let mut loaded = prepared.loaded.lock().unwrap();
            for (index, (slot, cue)) in loaded.iter_mut().zip(&prepared.live.cues).enumerate() {
                if slot.is_some() {
                    continue;
                }
                let Some(pcm) = cache.speech_audio_for(cue) else {
                    continue;
                };
                self.bus.lock().unwrap().measure(&pcm.samples);
                let length = pcm.samples.len() as u64;
                prepared.retime(index, retime_caption_parts(cue, length, &self.timebase));
                *slot = SpeechClip::from_cue(prepared.block_start_sample, cue, pcm.samples.into());
                added |= slot.is_some();
            }
        }
        if added || prepared.clips_version.load(Ordering::Relaxed) == 0 {
            prepared.publish_clips();
        }
        Some(self.bus.lock().unwrap().gain())
    }

    /// The speech plan of a live cue (05 "Runtime integration", step 2).
    fn speech_plan(&self, variant: &Variant, cue: &SpeechCue, spf: u64) -> SpeechPlan {
        let plan = &variant.plan;
        let frame = cue.start_sample / spf.max(1);
        let (product_id, page_index, evidence_ids) = variant
            .page_at(frame)
            .map(|(si, pi)| {
                (
                    plan.scenes[si].product_id.clone(),
                    pi,
                    variant.drawn_evidence(si, pi).to_vec(),
                )
            })
            .unwrap_or_default();
        let (voice, model_sha256) = self
            .speech
            .as_ref()
            .map(|c| (c.params.voice.clone(), c.params.model_sha256.clone()))
            .unwrap_or_default();
        let rate = u64::from(self.timebase.sample_rate).max(1);
        SpeechPlan {
            publication_id: plan.publication_id.clone(),
            revision: cue.revision,
            product_id,
            page_index,
            evidence_ids,
            template_ids: cue.template_ids.clone(),
            voice,
            model_sha256,
            deadline_unix: (plan.block_start_unix + cue.start_sample / rate).cast_signed(),
        }
    }

    /// Queue the cues that start in the block-relative sample window
    /// `[from, until)`, most urgent first, while the queue has room.
    pub fn enqueue_speech(&self, prepared: &Prepared, from: u64, until: u64) {
        let Some(cache) = &self.speech else { return };
        let mut queued = prepared.queued.lock().unwrap();
        for &index in &prepared.order {
            let cue = &prepared.live.cues[index];
            if queued[index] || cue.start_sample < from || cue.start_sample >= until {
                continue;
            }
            let plan = self.speech_plan(&prepared.live, cue, prepared.samples_per_frame);
            match tts::enqueue(
                &self.state,
                &cache.params,
                cue,
                Some(&plan),
                priority(cue),
                cache.max_queue,
            ) {
                Ok(Enqueued::QueueFull) => return,
                Ok(_) => queued[index] = true,
                Err(err) => {
                    eprintln!("station: speech request not queued: {err}");
                    return;
                }
            }
        }
    }
}

/// Cache keys of the live cues of `prepared` and of the revision it took
/// over from.
fn rundown_keys(prepared: &Prepared, keys: &mut BTreeSet<String>) {
    keys.extend(prepared.keys.iter().cloned());
    if let Some(before) = &prepared.before {
        rundown_keys(before, keys);
    }
}

impl Schedule {
    /// Speech keeps arriving until air: load the clips that are ready, keep
    /// the active rundown's clips pinned, and queue the sentences that start
    /// within the lookahead of the frame on air (in this block and the next).
    pub fn top_up_speech(&self) {
        let inputs = &self.inputs;
        let Some(cache) = &inputs.speech else { return };
        let on_air = self.on_air.load(Ordering::Relaxed);
        let block = on_air / self.frames_per_block;
        let mut keys = BTreeSet::new();
        let lookahead = cache.lookahead_seconds * u64::from(inputs.timebase.sample_rate);
        for (index, prepared) in [block, block + 1]
            .into_iter()
            .filter_map(|i| self.get(i).map(|p| (i, p)))
        {
            if let Some(gain) = inputs.load_clips(&prepared) {
                self.speech_gain.store(gain.to_bits(), Ordering::Relaxed);
            }
            rundown_keys(&prepared, &mut keys);
            let spf = prepared.samples_per_frame;
            let now = if index == block {
                (on_air % self.frames_per_block) * spf
            } else {
                0
            };
            // How far into this block the lookahead reaches.
            let reach = if index == block {
                now + lookahead
            } else {
                ((on_air % self.frames_per_block) * spf + lookahead)
                    .saturating_sub(inputs.block_samples)
            };
            if reach > now {
                inputs.enqueue_speech(&prepared, now, reach);
            }
        }
        let mut pinned = self.pinned.lock().unwrap();
        if *pinned != keys {
            match tts::write_pins(&inputs.state, &keys) {
                Ok(()) => *pinned = keys,
                Err(err) => eprintln!("station: speech pins not written: {err}"),
            }
        }
    }

    /// Take back queued requests of `old` that `fresh` no longer needs: old
    /// cues after the takeover whose sentence the new revision does not say.
    pub(super) fn withdraw_superseded(&self, old: &Arc<Prepared>, fresh: &Prepared) {
        if self.inputs.speech.is_none() {
            return;
        }
        let swap_sample = fresh.swap_frame * fresh.samples_per_frame;
        let keep: BTreeSet<&String> = fresh.keys.iter().collect();
        let top = old.layer(u64::MAX);
        let queued = top.queued.lock().unwrap();
        for (index, key) in top.keys.iter().enumerate() {
            let after = top.live.cues[index].start_sample >= swap_sample;
            if queued[index] && after && !keep.contains(key) {
                match tts::withdraw(&self.inputs.state, key) {
                    Ok(true) => eprintln!("station: withdrew superseded speech request {key}"),
                    Ok(false) => {}
                    Err(err) => eprintln!("station: speech request {key} not withdrawn: {err}"),
                }
            }
        }
    }
}
