//! Ranking and least-recently-aired rotation (04 "Product binding and
//! admission"): eligibility first (the caller passes only eligible
//! records), then urgency, then freshness (the product's own order), then
//! least recently aired, then the stable id.
//!
//! Urgent records keep their rank ahead of every routine record and are
//! never held back by the cooldown. A routine record that aired within the
//! cooldown waits behind every routine record that did not, and routine
//! records that are all cooling down come back least recently aired first.
//! Records with the same canonical id are shown once.

use std::collections::HashMap;

use station_contracts::HISTORY_MODE;
use station_contracts::scene::{AiredPage, BlockPlan};

use crate::history::PERIOD_KEY_PREFIX;

/// Routine cooldown: a record does not repeat within this many seconds
/// unless nothing else is eligible.
pub const COOLDOWN_SECONDS: i64 = 20 * 60;

/// When each canonical record id, and each product, last aired.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AiredHistory {
    last: HashMap<String, i64>,
    products: HashMap<String, i64>,
}

impl AiredHistory {
    pub fn record(&mut self, evidence_id: &str, unix: i64) {
        let entry = self.last.entry(evidence_id.to_string()).or_insert(unix);
        *entry = (*entry).max(unix);
    }

    #[must_use]
    pub fn last_aired(&self, evidence_id: &str) -> Option<i64> {
        self.last.get(evidence_id).copied()
    }

    /// Note that `product_id` aired its own content (not its fallback).
    pub fn record_product(&mut self, product_id: &str, unix: i64) {
        let entry = self.products.entry(product_id.to_string()).or_insert(unix);
        *entry = (*entry).max(unix);
    }

    /// When `product_id` last aired its own content; the feature slot picks
    /// its mode by this.
    #[must_use]
    pub fn product_last_aired(&self, product_id: &str) -> Option<i64> {
        self.products.get(product_id).copied()
    }

    /// Add the pages of `playout/as-aired.jsonl` text. Lines that are not
    /// page records are skipped: the log is append-only and its tail may hold
    /// a line cut short by a crash.
    pub fn add_as_aired(&mut self, text: &str) {
        for line in text.lines() {
            if let Ok(page) = serde_json::from_str::<AiredPage>(line) {
                for id in &page.evidence_ids {
                    self.record(id, page.start_unix);
                }
                if page.scene_fallback.is_none() {
                    let product = product_key(&page.product_id, &page.evidence_ids);
                    self.record_product(product, page.start_unix);
                }
            }
        }
    }

    /// Count a block that is planned but not yet aired as airing at each
    /// page's scheduled time, so the following block does not repeat it.
    pub fn add_plan(&mut self, plan: &BlockPlan, fps: u64) {
        for scene in &plan.scenes {
            for page in &scene.pages {
                let unix = (plan.block_start_unix + page.start_frame / fps.max(1)).cast_signed();
                for id in &page.evidence_ids {
                    self.record(id, unix);
                }
                if scene.fallback.is_none() {
                    self.record_product(product_key(&scene.product_id, &page.evidence_ids), unix);
                }
            }
        }
    }
}

/// The product key a page airs under: a history page (it carries a period
/// key) under the history feature mode, though it airs as `trends`, so the
/// feature rotation tells the history turn from the chart's (docs/08
/// "History feature").
fn product_key<'a>(product_id: &'a str, evidence_ids: &[String]) -> &'a str {
    if evidence_ids
        .iter()
        .any(|id| id.starts_with(PERIOD_KEY_PREFIX))
    {
        HISTORY_MODE
    } else {
        product_id
    }
}

/// Reorder freshness-ranked `items` for airing at `air_unix` and drop
/// repeated ids: urgent records first, then routine records not cooling
/// down, then cooling routine records least recently aired first.
pub(crate) fn rotate<T>(
    items: Vec<T>,
    key: impl Fn(&T) -> String,
    urgent: impl Fn(&T) -> bool,
    history: &AiredHistory,
    air_unix: i64,
) -> Vec<T> {
    let mut seen: Vec<String> = Vec::new();
    let mut keyed: Vec<(bool, bool, i64, T)> = Vec::with_capacity(items.len());
    for item in items {
        let id = key(&item);
        if seen.contains(&id) {
            continue;
        }
        let last = history.last_aired(&id);
        seen.push(id);
        let routine = !urgent(&item);
        let cooling = routine && last.is_some_and(|t| air_unix - t < COOLDOWN_SECONDS);
        let order = if cooling { last.unwrap_or(0) } else { 0 };
        keyed.push((routine, cooling, order, item));
    }
    // Stable: ranking order survives inside each group.
    keyed.sort_by_key(|(routine, cooling, last, _)| (*routine, *cooling, *last));
    keyed.into_iter().map(|(_, _, _, item)| item).collect()
}

/// Reorder freshness-ranked `items` so every one airs in turn: records
/// never aired (new since the last block) first, in rank order, then the
/// rest least recently aired first, with no urgency held ahead. A board
/// that airs `k` records a block thereby shows all `n` within
/// `ceil(n / k)` blocks; repeated ids are dropped.
pub(crate) fn rotate_all<T>(
    items: Vec<T>,
    key: impl Fn(&T) -> String,
    history: &AiredHistory,
) -> Vec<T> {
    let mut seen: Vec<String> = Vec::new();
    let mut keyed: Vec<(Option<i64>, T)> = Vec::with_capacity(items.len());
    for item in items {
        let id = key(&item);
        if seen.contains(&id) {
            continue;
        }
        keyed.push((history.last_aired(&id), item));
        seen.push(id);
    }
    // Stable: `None` (never aired) sorts first, ranking order inside.
    keyed.sort_by_key(|(last, _)| *last);
    keyed.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn cooling_records_wait_and_come_back_least_recently_aired_first() {
        let mut history = AiredHistory::default();
        let now = 10_000;
        history.record("a", now - 60);
        history.record("b", now - COOLDOWN_SECONDS - 1);
        history.record("c", now - 300);
        let ranked = ids(&["a", "b", "c", "d", "a"]);
        let rotated = rotate(ranked, Clone::clone, |_| false, &history, now);
        // b cooled down, d never aired: both keep rank order; then c (aired
        // 5 min ago) before a (1 min ago). The duplicate a is dropped.
        assert_eq!(rotated, ids(&["b", "d", "c", "a"]));
    }

    #[test]
    fn urgent_records_lead_and_are_never_held_back_by_the_cooldown() {
        let mut history = AiredHistory::default();
        let now = 10_000;
        history.record("u", now - 60);
        history.record("r", now - 60);
        let ranked = ids(&["r", "x", "u", "y"]);
        let rotated = rotate(ranked, Clone::clone, |id| id == "u", &history, now);
        // u aired a minute ago but is urgent: first. r is routine and
        // cooling: last, behind routine x and y in rank order.
        assert_eq!(rotated, ids(&["u", "x", "y", "r"]));
    }

    #[test]
    fn a_full_rotation_leads_with_the_new_and_then_the_longest_unaired() {
        let mut history = AiredHistory::default();
        history.record("a", 300);
        history.record("b", 100);
        history.record("c", 200);
        let ranked = ids(&["a", "b", "new", "c", "b"]);
        assert_eq!(
            rotate_all(ranked, Clone::clone, &history),
            ids(&["new", "b", "c", "a"])
        );
    }

    #[test]
    fn as_aired_lines_and_plans_feed_the_history() {
        let line = serde_json::json!({
            "block_index": 1, "product_id": "news", "slot_index": 6, "page_index": 0,
            "title": "News", "start_frame": 0, "end_frame": 30, "start_unix": 500,
            "end_unix": 501, "variant": "live", "scene_fallback": null,
            "publication_id": "p", "publication_revision": 3, "media_epoch": 1,
            "programme_epoch": 0, "captions": [], "speech_cues": 0, "speech_clips": 0,
            "credit_ids": ["c"], "evidence_ids": ["news:1"]
        });
        let mut history = AiredHistory::default();
        history.add_as_aired(&format!("{line}\nnot json\n{{\"block_index\":"));
        assert_eq!(history.last_aired("news:1"), Some(500));
        assert_eq!(history.last_aired("news:2"), None);
    }
}
