//! The pass cap (docs/08 "Content sets the pace"): a product airs every
//! page in each pass unless its pages need more than `PASS_CAP_SECONDS`;
//! then the pass airs the whole pages the cap holds and the rest rotate
//! into the next pass.
//!
//! Anchor pages are kept first: the product's lead page (for the patch
//! outlook the one the nearest deadline opens), the whole conditions
//! board, one Local Forecast page and the Extended Forecast. The rest is
//! filled from the product's queue, one page at a time: a page with an
//! item not yet in the pass first, then one never aired, then an urgent
//! one, then the least recently aired, ties in page order (04 "Programming
//! clock"; deficit round robin, Shreedhar and Varghese 1996). The queue
//! advances only through the aired history, so a page that does not air
//! keeps its place and leads the next pass.

use std::collections::BTreeSet;

use station_contracts::scene::PageBody;

use crate::pack::{LINE_PREFIX, is_forecast};
use crate::sourced::Sourced;
use crate::{Compiler, Draft};

/// The longest a product airs in one pass. The WeatherSTAR 4000's local
/// segments ran 30 s to 2 min commonly and 5 min at most, every product
/// with a fixed page count, and the one product whose length followed its
/// text, the 1995 Local Update (five pages at most), overran its segment
/// until it was withdrawn; Weatherscan caps each product's pages (two of
/// current data, three to six of forecast text). Three minutes is the
/// longest regular 4000 segment (TWC Classics flavor list), so one product
/// never holds the air past it (docs/08 "Content sets the pace").
pub const PASS_CAP_SECONDS: u64 = 180;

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

    /// The drafts a pass airs, in draft order: every one when their needs
    /// fit the cap, else every anchor and then queue pages while a whole
    /// page still fits.
    pub(crate) fn within_cap(&self, drafts: &[Draft], needs: &[u64]) -> Vec<usize> {
        let cap = PASS_CAP_SECONDS * self.fps;
        if needs.iter().sum::<u64>() <= cap {
            return (0..drafts.len()).collect();
        }
        let anchors = self.anchors(drafts);
        let mut picked: Vec<usize> = (0..drafts.len()).filter(|&i| anchors[i]).collect();
        let mut used: u64 = picked.iter().map(|&i| needs[i]).sum();
        loop {
            let chosen: BTreeSet<&str> = picked.iter().flat_map(|&i| keys(&drafts[i])).collect();
            let next = (0..drafts.len())
                .filter(|i| !picked.contains(i) && used + needs[*i] <= cap)
                .min_by_key(|&i| (self.rank(&drafts[i], &chosen), i));
            let Some(i) = next else {
                picked.sort_unstable();
                return picked;
            };
            picked.push(i);
            used += needs[i];
        }
    }
}
