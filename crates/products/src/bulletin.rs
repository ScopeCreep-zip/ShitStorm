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
use station_contracts::scene::{AlertNotice, Page, PageBody, Scene};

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
        let Some(bulletin_pages) = self.bulletin_pages(start, end, item, credits) else {
            return false;
        };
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
        pages.extend(bulletin_pages);
        pages.extend(rest);
        scene.pages = pages;
        true
    }

    /// The bulletin in frames `start..end` as one page, or, when its
    /// headline and action are longer than one screen, as consecutive
    /// pages of at least the minimum page time, each holding the next
    /// words that fit (04 "paginates at word boundaries"; docs/08 "Urgent
    /// bulletin"). `None`, with the refusal logged, when even that cannot
    /// show it whole.
    fn bulletin_pages(
        &mut self,
        start: u64,
        end: u64,
        item: &BulletinItem,
        credits: &Credits,
    ) -> Option<Vec<Page>> {
        let info = SceneInfo {
            product_id: "bulletin",
            template: "bulletin.full",
            fallback: None,
        };
        let page = |c: &Self, shown: BulletinItem, (from, to): (u64, u64)| {
            Draft::sourced(
                c.title("bulletin"),
                PageBody::Bulletin {
                    item: bulletin_page_item(&shown),
                },
                credits.clone(),
            )
            .into_page(from, to)
        };
        let whole = page(self, item.clone(), (start, end));
        let check = self.page_check(info, std::slice::from_ref(&whole), 0);
        if self.presenter.check(&check).is_ok() {
            return Some(vec![whole]);
        }
        let words = words_of(item);
        let most = ((end - start) / self.min_frames("bulletin").max(1)).max(1);
        for count in 2..=most {
            let span = (end - start) / count;
            let frames = |k: u64| {
                let from = start + k * span;
                (from, if k + 1 == count { end } else { from + span })
            };
            let mut pages = Vec::new();
            let mut from = 0;
            while from < words.len() && (pages.len() as u64) < count {
                let k = pages.len() as u64;
                let rest = &words[from..];
                let taken = self.longest_fit(rest.len(), |c, n| {
                    let trial = page(c, part(item, &rest[..n]), frames(k));
                    let check = c.page_check(info, std::slice::from_ref(&trial), 0);
                    c.presenter.check(&check).is_ok()
                });
                if taken == 0 {
                    break;
                }
                pages.push(page(self, part(item, &rest[..taken]), frames(k)));
                from += taken;
            }
            if from == words.len() && pages.len() as u64 == count {
                return Some(pages);
            }
        }
        // Logged with the renderer's reasons.
        self.admits(info, std::slice::from_ref(&whole), 0);
        None
    }
}

/// The bulletin's headline words, then its action's, each marked with
/// where it belongs.
fn words_of(item: &BulletinItem) -> Vec<(bool, &str)> {
    item.headline
        .split_whitespace()
        .map(|w| (false, w))
        .chain(
            item.action
                .iter()
                .flat_map(|a| a.split_whitespace().map(|w| (true, w))),
        )
        .collect()
}

/// The bulletin as one page of it shows it: `words` of its headline and
/// action, everything else as issued.
fn part(item: &BulletinItem, words: &[(bool, &str)]) -> BulletinItem {
    let join = |action: bool| {
        words
            .iter()
            .filter(|(a, _)| *a == action)
            .map(|(_, w)| *w)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let action = join(true);
    BulletinItem {
        headline: join(false),
        action: (!action.is_empty()).then_some(action),
        ..item.clone()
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
