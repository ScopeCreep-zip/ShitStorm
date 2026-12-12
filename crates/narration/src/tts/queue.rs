//! The request queue between playout and the speech worker.

use std::path::Path;

use serde::{Deserialize, Serialize};
use station_contracts::scene::SpeechCue;

use super::{
    CACHE_DIR, Enqueued, KeyParams, REQUESTS_DIR, SpeechRequest, cache_key, list, write_atomic,
};

/// Corrections and bulletins (05 "Cache, resource and deployment policy").
pub const PRIORITY_URGENT: u8 = 0;
pub const PRIORITY_ROUTINE: u8 = 1;

pub(super) fn routine() -> u8 {
    PRIORITY_ROUTINE
}

/// The speech plan of one sentence (05 "Runtime integration", step 2):
/// which publication, product page and evidence it voices, with which
/// voice, and when it must be ready. The worker serves the earliest
/// deadline first within a priority and refuses a plan for another voice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeechPlan {
    pub publication_id: Option<String>,
    pub revision: Option<u64>,
    pub product_id: String,
    /// Index of the page within its scene.
    pub page_index: usize,
    pub evidence_ids: Vec<String>,
    pub template_ids: Vec<String>,
    pub voice: String,
    pub model_sha256: String,
    /// Unix time at which the sentence starts on air.
    pub deadline_unix: i64,
}

/// Queue a cue's sentence for synthesis (called by playout ahead of air).
pub fn enqueue(
    state_dir: &Path,
    params: &KeyParams,
    cue: &SpeechCue,
    plan: Option<&SpeechPlan>,
    priority: u8,
    max_queue: usize,
) -> std::io::Result<Enqueued> {
    let key = cache_key(&cue.spoken, params);
    if state_dir
        .join(CACHE_DIR)
        .join(format!("{key}.wav"))
        .is_file()
    {
        return Ok(Enqueued::AlreadyCached);
    }
    let dir = state_dir.join(REQUESTS_DIR);
    let name = format!("{key}.json");
    if dir.join(&name).is_file() {
        return Ok(Enqueued::AlreadyQueued);
    }
    if list(&dir, "json").len() >= max_queue {
        return Ok(Enqueued::QueueFull);
    }
    let req = SpeechRequest {
        version: 1,
        key,
        spoken: cue.spoken.clone(),
        locale: params.locale.clone(),
        priority,
        plan: plan.cloned(),
    };
    write_atomic(
        &dir,
        &name,
        &serde_json::to_vec(&req).map_err(std::io::Error::other)?,
    )?;
    Ok(Enqueued::Queued)
}

/// Take back a queued request that is no longer wanted (a superseded
/// revision). Returns whether a request was removed. A request the worker
/// has already picked up is unaffected.
pub fn withdraw(state_dir: &Path, key: &str) -> std::io::Result<bool> {
    if !super::is_key(key) {
        return Ok(false);
    }
    match std::fs::remove_file(state_dir.join(REQUESTS_DIR).join(format!("{key}.json"))) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}
