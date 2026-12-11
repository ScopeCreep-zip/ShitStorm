//! Pages per slot (docs/08 "Pages per slot"): a slot airs the whole pages
//! its seconds hold at their dwell, chosen before they are placed, so the
//! clock never cuts one.
//!
//! Anchor pages are reserved first: the product's lead page (for the patch
//! outlook the one the nearest deadline opens), the whole conditions
//! board, one Local Forecast page and the Extended Forecast. The rest of the slot is filled from the product's queue,
//! one page at a time: a page with an item not yet on the slot first, then
//! one never aired, then an urgent one, then the least recently aired, ties
//! in page order (04 "Programming clock"; deficit round robin, Shreedhar
//! and Varghese 1996). The queue advances only through the aired history,
//! so a page that does not air keeps its place. When the items waiting
//! exceed what six blocks of this slot air, the shortfall is logged once a
//! block with its counts.

use std::collections::BTreeSet;

use station_contracts::scene::{PageBody, RejectedPage};

use crate::pack::{LINE_PREFIX, is_forecast};
use crate::sourced::Sourced;
use crate::tile::SceneInfo;
use crate::{Compiler, Draft};

/// Blocks in an hour of the clock (`production/flavors.json`
/// `block_start_minutes`).
const BLOCKS_PER_HOUR: usize = 6;

/// What a draft's page airs, as the as-aired log keys it: its records, and
/// for a Local Forecast page its lines (its records belong to the board).
pub(crate) fn keys(draft: &Draft) -> Vec<&str> {
    let ids = draft.credits.evidence.iter().map(String::as_str);
    if is_forecast(draft) {
        ids.filter(|k| k.starts_with(LINE_PREFIX)).collect()
    } else {
        ids.collect()
    }
}

impl Compiler<'_> {
    /// Whether `draft` holds an urgent record (`Sourced::urgent`).
    fn urgent(&self, draft: &Draft) -> bool {
        let air = self.air_unix;
        match &draft.body {
            PageBody::Vulnerabilities { cards } => cards.iter().any(|c| c.urgent(air)),
            PageBody::Patches { items } => items.iter().any(|i| i.urgent(air)),
            PageBody::Incidents { items } => items.iter().any(|i| i.urgent(air)),
            PageBody::Outages { items } => items.iter().any(|i| i.urgent(air)),
            _ => false,
        }
    }

    /// Queue rank of `draft` with the keys in `chosen` already on the
    /// slot, lowest first: a page that adds an item, then one never aired,
    /// then an urgent one, then the one whose item aired longest ago.
    fn rank(&self, draft: &Draft, chosen: &BTreeSet<&str>) -> (bool, bool, bool, i64) {
        let all = keys(draft);
        let fresh: Vec<&str> = all
            .iter()
            .copied()
            .filter(|k| !chosen.contains(k))
            .collect();
        let adds = all.is_empty() || !fresh.is_empty();
        let counted = if fresh.is_empty() { &all } else { &fresh };
        let last = counted
            .iter()
            .map(|k| self.history.last_aired(k))
            .min()
            .flatten();
        let never = all.is_empty() || counted.iter().any(|k| self.history.last_aired(k).is_none());
        (!adds, !never, !self.urgent(draft), last.unwrap_or(i64::MIN))
    }

    /// Which drafts are anchors: the first that is neither a forecast page
    /// nor the Extended Forecast (the product's lead page: for the patch
    /// outlook the one the nearest deadline opens), the conditions board,
    /// the Extended Forecast and the Local Forecast page first in the
    /// queue.
    pub(crate) fn anchors(&self, drafts: &[Draft]) -> Vec<bool> {
        let lead = drafts
            .iter()
            .position(|d| !is_forecast(d) && !matches!(d.body, PageBody::ExtendedForecast { .. }));
        let forecast = (0..drafts.len())
            .filter(|&i| is_forecast(&drafts[i]))
            .min_by_key(|&i| (self.rank(&drafts[i], &BTreeSet::new()), i));
        drafts
            .iter()
            .enumerate()
            .map(|(i, d)| {
                Some(i) == lead
                    || Some(i) == forecast
                    || matches!(
                        d.body,
                        PageBody::Conditions { .. } | PageBody::ExtendedForecast { .. }
                    )
            })
            .collect()
    }

    /// The drafts a slot of `slot` frames airs, in the order they were
    /// chosen: every anchor, then queue pages while a whole page still
    /// fits.
    pub(crate) fn choose(&self, drafts: &[Draft], needs: &[u64], slot: u64) -> Vec<usize> {
        let anchors = self.anchors(drafts);
        let mut picked: Vec<usize> = Vec::new();
        let mut used = 0u64;
        // Every anchor, even past the slot: the board then shares the time
        // down to the minimum page time (`share_board`), and an anchor that
        // still does not fit is logged by name.
        for i in (0..drafts.len()).filter(|&i| anchors[i]) {
            picked.push(i);
            used += needs[i];
        }
        loop {
            let chosen: BTreeSet<&str> = picked.iter().flat_map(|&i| keys(&drafts[i])).collect();
            let next = (0..drafts.len())
                .filter(|i| !picked.contains(i) && used + needs[*i] <= slot)
                .min_by_key(|&i| (self.rank(&drafts[i], &chosen), i));
            let Some(i) = next else {
                return picked;
            };
            picked.push(i);
            used += needs[i];
        }
    }

    /// Log an anchor no whole page of the slot had time for (a bulletin
    /// took part of it), by name; a forecast page line by line.
    pub(crate) fn log_unplaced(&mut self, info: SceneInfo<'_>, draft: &Draft) {
        let reason = "the slot ends before this page".to_string();
        match &draft.body {
            PageBody::LocalForecast { forecast } => {
                for line in forecast.periods.iter().flat_map(|p| &p.lines) {
                    self.rejected.push(RejectedPage {
                        product_id: info.product_id.to_string(),
                        title: format!("Local Forecast: {}", line.text),
                        evidence_ids: line.evidence_ids.clone(),
                        reasons: vec![reason.clone()],
                    });
                }
            }
            _ => self.rejected.push(RejectedPage {
                product_id: info.product_id.to_string(),
                title: draft.title.clone(),
                evidence_ids: draft.credits.evidence.clone(),
                reasons: vec![reason],
            }),
        }
    }

    /// Log, once for the slot, items that six blocks of what this slot airs
    /// cannot all reach within the hour, with the counts.
    pub(crate) fn log_shortfall(&mut self, info: SceneInfo<'_>, drafts: &[Draft], aired: &[usize]) {
        let all: BTreeSet<&str> = drafts.iter().flat_map(keys).collect();
        let on: BTreeSet<&str> = aired.iter().flat_map(|&i| keys(&drafts[i])).collect();
        if all.len() <= on.len() * BLOCKS_PER_HOUR {
            return;
        }
        let waiting: Vec<String> = all.difference(&on).map(|k| (*k).to_string()).collect();
        self.rejected.push(RejectedPage {
            product_id: info.product_id.to_string(),
            title: drafts.first().map_or_else(String::new, |d| d.title.clone()),
            reasons: vec![format!(
                "shortfall: {} items to air, {} on this slot, at most {} an hour",
                all.len(),
                on.len(),
                on.len() * BLOCKS_PER_HOUR
            )],
            evidence_ids: waiting,
        });
    }
}
