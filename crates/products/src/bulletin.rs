//! Urgent notices (04 §5 "Urgent verified bulletin can preempt flexible
//! content with a fixed maximum budget and cooldown"; 05 "Programming
//! clock": "approved urgent notices may update the dedicated alert layer
//! immediately at a frame boundary; full bulletin takes the next eligible
//! boundary, max 30 s ... and must not cross a fixed anchor").
//!
//! Two layers carry one approved bulletin:
//! - the alert strip (z80), on the plan as `BlockPlan::alert` from the
//!   first frame at or after the compile time, with the scope always shown;
//! - the full-screen bulletin (z90), a page placed at the first page
//!   boundary at or after that frame inside a flexible slot, never in the
//!   station ID or Security on the 8s, and never running past the slot's
//!   end, so no fixed anchor moves. It re-airs only after
//!   `BULLETIN_COOLDOWN_SECONDS`; the strip carries it in between.

use station_contracts::publication::BulletinItem;
use station_contracts::scene::{AlertNotice, PageBody, Scene};

use crate::sourced::{Credits, Sourced, has_credit};
use crate::tile::SceneInfo;
use crate::{BULLETIN_MAX_SECONDS, Compiler, Draft};

/// The same bulletin takes the full screen again only after this long
/// (docs/08 "Product compiler notes"): 30 s in 900 at most, so routine
/// products keep their air while the alert strip shows the notice throughout.
pub const BULLETIN_COOLDOWN_SECONDS: i64 = 15 * 60;

/// Slots whose start is a fixed anchor of the clock; a bulletin never
/// replaces any part of them.
const ANCHORS: [&str; 2] = ["station-id", "briefing"];

impl Compiler<'_> {
    fn unix_at(&self, frame: u64) -> i64 {
        (self.rundown.block_start_unix + frame / self.fps).cast_signed()
    }

    /// The approved bulletin to show, if any: scoped (04 "Data contracts":
    /// scope accompanies every warning), credited and not expired at the
    /// first frame it could air.
    fn current_bulletin(&self) -> Option<&BulletinItem> {
        let publication = self.live?;
        let from = self.now_unix.max(self.unix_at(self.air_from_frame));
        publication
            .views
            .bulletins
            .iter()
            .find(|b| b.scope.is_some() && has_credit(publication, *b) && b.expires_unix > from)
    }

    pub(crate) fn alert_notice(&self) -> Option<AlertNotice> {
        let publication = self.live?;
        let item = self.current_bulletin()?;
        let credits = Credits::of(publication, std::slice::from_ref(item));
        let issuer = item
            .issuer
            .clone()
            .filter(|i| !i.trim().is_empty())
            .unwrap_or_else(|| credits.display.join(", "));
        Some(AlertNotice {
            bulletin_id: item.bulletin_id.clone(),
            scope: item.scope?,
            headline: item.headline.clone(),
            issuer,
            expires_unix: item.expires_unix,
            from_frame: self.air_from_frame,
            credit_ids: credits.ids,
        })
    }

    /// Put the full-screen bulletin at the first eligible page boundary.
    pub(crate) fn place_bulletin(&mut self, scenes: &mut [Scene]) {
        let (Some(publication), Some(item)) = (self.live, self.current_bulletin().cloned()) else {
            return;
        };
        let length = BULLETIN_MAX_SECONDS * self.fps;
        let credits = Credits::of(publication, std::slice::from_ref(&item));
        let key = item.evidence_id();
        for scene in scenes.iter_mut() {
            if ANCHORS.contains(&scene.product_id.as_str()) {
                continue;
            }
            let boundaries: Vec<u64> = scene
                .pages
                .iter()
                .map(|p| p.start_frame)
                .filter(|f| *f >= self.air_from_frame)
                .collect();
            for start in boundaries {
                let room = scene.end_frame - start;
                // The whole budget with a readable remainder, or the rest of
                // the slot when that is within the budget and readable.
                let end = if room == length || room >= length + self.min_frames(&scene.product_id) {
                    start + length
                } else if room < length && room >= self.min_frames("bulletin") {
                    scene.end_frame
                } else {
                    continue;
                };
                let at = self.unix_at(start);
                if item.expires_unix <= at
                    || self
                        .history
                        .last_aired(&key)
                        .is_some_and(|last| at - last < crate::bulletin::BULLETIN_COOLDOWN_SECONDS)
                {
                    continue;
                }
                if self.insert_bulletin(scene, start, end, &item, &credits) {
                    return;
                }
            }
        }
    }

    /// Replace `start..end` of `scene` with the bulletin and re-tile the
    /// pages it displaced into the rest of the slot. False, leaving the
    /// scene as it was, if either cannot be presented.
    fn insert_bulletin(
        &mut self,
        scene: &mut Scene,
        start: u64,
        end: u64,
        item: &BulletinItem,
        credits: &Credits,
    ) -> bool {
        let page = Draft::sourced(
            self.title("bulletin"),
            PageBody::Bulletin {
                item: bulletin_page_item(item),
            },
            credits.clone(),
        )
        .into_page(start, end);
        let bulletin_info = SceneInfo {
            product_id: "bulletin",
            template: "bulletin.full",
            fallback: None,
        };
        if !self.admits(bulletin_info, std::slice::from_ref(&page), 0) {
            return false;
        }
        let (before, after): (Vec<_>, Vec<_>) = scene
            .pages
            .iter()
            .cloned()
            .partition(|p| p.start_frame < start);
        let mut rest = Vec::new();
        if end < scene.end_frame {
            let product_id = scene.product_id.clone();
            let template = scene.template.clone();
            let info = SceneInfo {
                product_id: &product_id,
                template: &template,
                fallback: scene.fallback,
            };
            let drafts = after.into_iter().map(Draft::from_page).collect();
            rest = self.tile(info, end, scene.end_frame, drafts);
            if rest.is_empty() {
                return false;
            }
        }
        let mut pages = before;
        if let Some(last) = pages.last_mut() {
            last.end_frame = start;
        }
        pages.push(page);
        pages.extend(rest);
        scene.pages = pages;
        true
    }
}

/// The bulletin as the page carries it: the scope leads the headline so
/// today's bulletin layout shows it; `scope` and `issued_unix` stay set for
/// layouts that draw them as their own fields.
fn bulletin_page_item(item: &BulletinItem) -> BulletinItem {
    let mut shown = item.clone();
    if let Some(scope) = item.scope {
        shown.headline = format!("Scope: {}. {}", scope.label(), item.headline.trim());
    }
    shown
}
