//! The music credit on screen (05 "Sources and rights": periodic on-air
//! credits). The audio thread publishes the track on air; the frame source
//! shows its credit in the caption band when a track starts and every five
//! minutes while no speech caption is up, and on the lower display line
//! (the ticker) for as long as the track plays, so it appears periodically
//! whatever the captions are doing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use station_contracts::scene::{AiredVariant, BlockPlan};

use super::plan::Prepared;

/// The caption-band credit is shown for this long when a track starts and
/// again every `CREDIT_EVERY_SECONDS` while it plays.
pub(super) const CREDIT_FOR_SECONDS: u64 = 10;
pub(super) const CREDIT_EVERY_SECONDS: u64 = 300;

/// The track on air, published by the audio thread.
#[derive(Default)]
pub(super) struct MusicCredit {
    pub version: AtomicU64,
    pub start: AtomicU64,
    /// Track id and on-air credit (`Music: "title" by artist (licence)`).
    pub track: Mutex<(String, String)>,
}

impl MusicCredit {
    /// Publish a new track (audio thread; once per track).
    pub fn publish(&self, start: u64, id: &str, credit: &str) {
        let mut held = self.track.lock().unwrap();
        held.0.clear();
        held.0.push_str(id);
        held.1.clear();
        held.1.push_str("Music: ");
        held.1.push_str(credit);
        drop(held);
        self.start.store(start, Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Release);
    }
}

/// The frame source's copy of the music credit, refreshed only when the
/// audio thread publishes a new track.
pub(super) struct CreditView {
    credit: Arc<MusicCredit>,
    seen: u64,
    start: u64,
    track_id: String,
    text: String,
    samples_per_second: u64,
}

impl CreditView {
    pub fn new(credit: Arc<MusicCredit>, samples_per_second: u64) -> Self {
        Self {
            credit,
            seen: 0,
            start: 0,
            track_id: String::new(),
            text: String::new(),
            samples_per_second,
        }
    }

    /// Pick up a newly published track; returns the current version.
    pub fn refresh(&mut self) -> u64 {
        let version = self.credit.version.load(Ordering::Acquire);
        if version != self.seen {
            self.seen = version;
            self.start = self.credit.start.load(Ordering::Relaxed);
            let held = self.credit.track.lock().unwrap();
            self.track_id.clone_from(&held.0);
            self.text.clone_from(&held.1);
        }
        self.seen
    }

    /// The track on air: version, id and credit.
    pub fn track(&self) -> Option<(u64, &str, &str)> {
        (!self.text.is_empty()).then_some((self.seen, self.track_id.as_str(), self.text.as_str()))
    }

    /// Whether the caption-band credit is due at absolute sample `at`.
    pub fn due(&mut self, at: u64) -> bool {
        self.refresh();
        at.checked_sub(self.start).is_some_and(|since| {
            !self.text.is_empty()
                && since / self.samples_per_second.max(1) % CREDIT_EVERY_SECONDS
                    < CREDIT_FOR_SECONDS
        })
    }
}

/// A plan with the music credit on its lower display line, rebuilt only
/// when the prepared block, its variant or the track changes. The block it
/// was built from is held, so its address cannot be reused meanwhile.
#[derive(Default)]
pub(super) struct TickerCredit {
    built_from: Option<(Arc<Prepared>, AiredVariant, u64)>,
    plan: Option<BlockPlan>,
}

impl TickerCredit {
    /// The plan to draw for `prepared`'s `kind` variant: its plan with the
    /// credit appended to the ticker, or the plan itself with no music.
    /// The flag says whether the credit is on.
    pub fn plan<'a>(
        &'a mut self,
        prepared: &'a Arc<Prepared>,
        kind: AiredVariant,
        music: Option<(u64, &str, &str)>,
    ) -> (&'a BlockPlan, bool) {
        let own = if kind == AiredVariant::Live {
            &prepared.live.plan
        } else {
            &prepared.fallback.plan
        };
        let Some((version, _, credit)) = music else {
            return (own, false);
        };
        let same = self
            .built_from
            .as_ref()
            .is_some_and(|(p, k, v)| Arc::ptr_eq(p, prepared) && *k == kind && *v == version);
        if !same {
            let mut credited = own.clone();
            credited.ticker.push(credit.to_string());
            self.plan = Some(credited);
            self.built_from = Some((Arc::clone(prepared), kind, version));
        }
        match &self.plan {
            Some(credited) => (credited, true),
            None => (own, false),
        }
    }
}
