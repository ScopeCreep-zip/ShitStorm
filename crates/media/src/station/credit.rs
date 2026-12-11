//! The music credit on screen (05 "Sources and rights": periodic on-air
//! credits). The audio thread publishes the track on air; the frame source
//! shows its credit on the lower display line (the ticker) for as long as
//! the track plays. The caption box carries speech only (docs/08 "Music
//! credit").

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The track on air, published by the audio thread.
#[derive(Default)]
pub(super) struct MusicCredit {
    pub version: AtomicU64,
    /// Track id and on-air credit (`Music: "title" by artist (licence)`).
    pub track: Mutex<(String, String)>,
}

impl MusicCredit {
    /// Publish a new track (audio thread; once per track).
    pub fn publish(&self, id: &str, credit: &str) {
        let mut held = self.track.lock().unwrap();
        held.0.clear();
        held.0.push_str(id);
        held.1.clear();
        held.1.push_str("Music: ");
        held.1.push_str(credit);
        drop(held);
        self.version.fetch_add(1, Ordering::Release);
    }
}

/// The frame source's copy of the music credit, refreshed only when the
/// audio thread publishes a new track.
pub(super) struct CreditView {
    credit: Arc<MusicCredit>,
    seen: u64,
    track_id: String,
    text: String,
}

impl CreditView {
    pub fn new(credit: Arc<MusicCredit>) -> Self {
        Self {
            credit,
            seen: 0,
            track_id: String::new(),
            text: String::new(),
        }
    }

    /// Pick up a newly published track; returns the current version.
    pub fn refresh(&mut self) -> u64 {
        let version = self.credit.version.load(Ordering::Acquire);
        if version != self.seen {
            self.seen = version;
            let held = self.credit.track.lock().unwrap();
            self.track_id.clone_from(&held.0);
            self.text.clone_from(&held.1);
        }
        self.seen
    }

    /// The track on air: version, id and credit.
    pub fn track(&mut self) -> Option<(u64, &str, &str)> {
        self.refresh();
        (!self.text.is_empty()).then_some((self.seen, self.track_id.as_str(), self.text.as_str()))
    }
}
