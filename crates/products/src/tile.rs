//! Giving drafts frame ranges, and refusing what cannot be presented.
//!
//! A slot airs the whole pages its seconds hold at their dwell: reading
//! time at the reference speed, never under the minimum page time (docs/08
//! "Pages per slot"); `budget` chooses them, anchors first. The time left
//! over goes to the pages whose narration wants more than their dwell, in
//! proportion, so narration at the voice's natural pace keeps what time
//! there is (04 "Scene grammar"). Pages not chosen rotate to later blocks.
//!
//! Every tiled page is then shown to the presenter. A page it refuses is
//! split into two smaller pages when it holds more than one item, and is
//! dropped when it holds one; the slot is chosen again until every page
//! passes. Local Forecast pages are packed first (`pack`).

use station_contracts::Fallback;
use station_contracts::publication::{Credit, Scope, ScopeAssessment};
use station_contracts::scene::{Page, PageBody, RejectedPage};

use crate::present::PageCheck;
use crate::sourced::Credits;
use crate::{Compiler, Draft, READING_WORDS_PER_MINUTE, body_words};

/// Splitting halves a page each round, so this bounds the work for any
/// page count a ten-minute slot can hold.
const MAX_ROUNDS: usize = 64;

/// The scene a page is checked in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SceneInfo<'s> {
    pub product_id: &'s str,
    pub template: &'s str,
    pub fallback: Option<Fallback>,
}

impl Compiler<'_> {
    /// The shortest a page of `product_id` may be on screen: 10 s, the
    /// ident 8 s (`layouts.json` `rules.minimum_page_seconds` and
    /// `minimum_page_exceptions`, 04:43). Briefing parts have the fixed
    /// lengths of the flavor contract instead.
    pub(crate) fn min_frames(&self, product_id: &str) -> u64 {
        u64::from(self.design.layouts.minimum_page_seconds(product_id)) * self.fps
    }

    /// The presenter's view of page `index` of `pages` in `info`'s scene.
    /// Built from copies of the compiler's fields so the presenter can be
    /// borrowed while the view is alive.
    pub(crate) fn page_check<'p>(
        &self,
        info: SceneInfo<'p>,
        pages: &'p [Page],
        index: usize,
    ) -> PageCheck<'p>
    where
        Self: 'p,
    {
        let credits: &'p [Credit] = match self.live {
            Some(publication) => publication.credits.as_slice(),
            None => &[],
        };
        PageCheck {
            block_start_unix: self.rundown.block_start_unix,
            product_id: info.product_id,
            template: info.template,
            fallback: info.fallback,
            pages,
            page_index: index,
            correction_strip: self.strip
                && !matches!(
                    pages[index].body,
                    PageBody::Correction { .. } | PageBody::Bulletin { .. }
                ),
            credits,
        }
    }

    /// Frames each draft dwells on screen at least: its reading time at the
    /// reference speed, never under the minimum page time (docs/08 "Pages
    /// per slot"). Pages are chosen by it, so the slot holds whole pages.
    pub(crate) fn dwell(&self, info: SceneInfo<'_>, drafts: &[Draft]) -> Vec<u64> {
        drafts
            .iter()
            .map(|d| {
                let reading = body_words(&d.body) * 60 * self.fps / READING_WORDS_PER_MINUTE;
                reading.max(self.min_frames(info.product_id))
            })
            .collect()
    }

    /// Frames each draft needs: reading time, narration and the minimum.
    pub(crate) fn needs(&mut self, info: SceneInfo<'_>, drafts: &[Draft]) -> Vec<u64> {
        let preview: Vec<Page> = drafts.iter().map(|d| d.clone().into_page(0, 0)).collect();
        (0..drafts.len())
            .map(|index| {
                let check = self.page_check(info, &preview, index);
                let narration = self.presenter.narration_frames(&check);
                let reading =
                    body_words(&drafts[index].body) * 60 * self.fps / READING_WORDS_PER_MINUTE;
                reading.max(narration).max(self.min_frames(info.product_id))
            })
            .collect()
    }

    /// Fit the whole conditions board into what the slot leaves after the
    /// pages before it, each board page's need cut in proportion, never
    /// below the product's minimum page time, when the chosen pages are
    /// longer than the slot (a bulletin took part of it). The board's
    /// narration drops its supporting sentences and its opener for time
    /// before any lead (narration `Class`), so a shorter page still airs
    /// every audience, where a page pushed off the slot would take
    /// audiences off the air.
    fn share_board(&self, info: SceneInfo<'_>, drafts: &[Draft], needs: &mut [u64], slot: u64) {
        let is_board = |d: &Draft| matches!(d.body, PageBody::Conditions { .. });
        let Some(first) = drafts.iter().position(is_board) else {
            return;
        };
        let last = first + drafts[first..].iter().take_while(|d| is_board(d)).count();
        let after: u64 = needs[last..].iter().sum();
        let room = slot.saturating_sub(needs[..first].iter().sum::<u64>() + after);
        let total: u64 = needs[first..last].iter().sum();
        if total <= room {
            return;
        }
        let floor = self.min_frames(info.product_id);
        let wanted = needs[first..last].to_vec();
        // Pages whose share falls below the minimum keep the minimum; the
        // rest share what is left in proportion, until no share falls short.
        let mut floored = vec![false; wanted.len()];
        loop {
            let at_floor = floored.iter().filter(|f| **f).count() as u64;
            let left = room.saturating_sub(at_floor * floor);
            let free: u64 = wanted
                .iter()
                .zip(&floored)
                .filter(|(_, f)| !**f)
                .map(|(w, _)| *w)
                .sum();
            let share = |w: u64| {
                u64::try_from(u128::from(w) * u128::from(left) / u128::from(free.max(1)))
                    .unwrap_or(w)
            };
            let mut changed = false;
            for (w, f) in wanted.iter().zip(&mut floored) {
                if !*f && share(*w) < floor {
                    *f = true;
                    changed = true;
                }
            }
            if !changed {
                for ((need, w), f) in needs[first..last].iter_mut().zip(&wanted).zip(&floored) {
                    *need = if *f { floor } else { share(*w) };
                }
                return;
            }
        }
    }

    /// Lay the conditions board among `drafts` out again with its lone
    /// lead audience first on a shared page; `false` when there is no
    /// board, the lead shares a page already, or doing so would not save a
    /// page.
    fn merge_board(&self, drafts: &mut Vec<Draft>) -> bool {
        let is_board = |d: &Draft| matches!(d.body, PageBody::Conditions { .. });
        let Some(first) = drafts.iter().position(is_board) else {
            return false;
        };
        let last = first + drafts[first..].iter().take_while(|d| is_board(d)).count();
        let mut rows: Vec<ScopeAssessment> = drafts[first..last]
            .iter()
            .flat_map(|d| match &d.body {
                PageBody::Conditions { rows } => rows.clone(),
                _ => Vec::new(),
            })
            .collect();
        let lone = matches!(&drafts[first].body, PageBody::Conditions { rows } if rows.len() == 1);
        if !lone || rows.is_empty() {
            return false;
        }
        let lead = rows.remove(0);
        rows.sort_by_key(|r| Scope::ALL.iter().position(|s| *s == r.scope));
        let board = self.board(&drafts[first].title, lead, rows, false);
        if board.len() >= last - first {
            return false;
        }
        drafts.splice(first..last, board);
        true
    }

    /// Frames of the pages `place` keeps from `needs` in a slot of `slot`
    /// frames: those that fit in order, and always the first.
    fn kept_need(slot: u64, needs: &[u64]) -> u64 {
        let mut sum = 0;
        for (index, need) in needs.iter().enumerate() {
            if index > 0 && sum + need > slot {
                break;
            }
            sum += need;
        }
        sum
    }

    /// Give drafts frame ranges that tile `start..end`. Pages are kept in
    /// order while their dwell (`floors`) fits; each kept page gets its
    /// dwell, and the time left over is shared in proportion to what its
    /// narration and reading want beyond it (`wants`), or to the dwell
    /// when no page wants more.
    fn place(start: u64, end: u64, drafts: &[Draft], floors: &[u64], wants: &[u64]) -> Vec<Page> {
        let total = end.saturating_sub(start);
        let sum = Self::kept_need(total, floors);
        let kept = floors
            .iter()
            .scan(0u64, |acc, need| {
                *acc += need;
                Some(*acc)
            })
            .take_while(|acc| *acc <= sum)
            .count();
        let left = u128::from(total.saturating_sub(sum));
        let extra: Vec<u64> = floors
            .iter()
            .zip(wants)
            .take(kept)
            .map(|(floor, want)| want.saturating_sub(*floor))
            .collect();
        let weights: &[u64] = if extra.iter().any(|e| *e > 0) {
            &extra
        } else {
            &floors[..kept]
        };
        let weight_sum = u128::from(weights.iter().sum::<u64>().max(1));
        let mut pages = Vec::with_capacity(kept);
        let mut cursor = start;
        let (mut floor_sum, mut weight_acc) = (0u64, 0u64);
        for (index, draft) in drafts.iter().take(kept).enumerate() {
            floor_sum += floors[index];
            weight_acc += weights[index];
            #[expect(
                clippy::cast_possible_truncation,
                reason = "The shared offset is at most the time left over, which is under total"
            )]
            let shared = (left * u128::from(weight_acc) / weight_sum) as u64;
            let page_end = if index + 1 == kept {
                end
            } else {
                start + floor_sum + shared
            };
            pages.push(draft.clone().into_page(cursor, page_end));
            cursor = page_end;
        }
        pages
    }

    /// The first page the presenter refuses, with its reasons.
    fn refused(&mut self, info: SceneInfo<'_>, pages: &[Page]) -> Option<(usize, Vec<String>)> {
        (0..pages.len()).find_map(|index| {
            let check = self.page_check(info, pages, index);
            self.presenter.check(&check).err().map(|why| (index, why))
        })
    }

    /// Tile `drafts` over `start..end` with every page checked. Empty when
    /// nothing can be presented. The slot airs the whole pages `choose`
    /// picks; a page the presenter refuses is split and the slot chosen
    /// again.
    pub(crate) fn tile(
        &mut self,
        info: SceneInfo<'_>,
        start: u64,
        end: u64,
        drafts: Vec<Draft>,
    ) -> Vec<Page> {
        let mut drafts = self.pack(info, drafts);
        let slot = end.saturating_sub(start);
        let mut merged = false;
        for _ in 0..MAX_ROUNDS {
            if drafts.is_empty() {
                return Vec::new();
            }
            let dwell = self.dwell(info, &drafts);
            let mut order = self.choose(&drafts, &dwell, slot);
            order.sort_unstable();
            let mut chosen: Vec<Draft> = order.iter().map(|&i| drafts[i].clone()).collect();
            let mut floors: Vec<u64> = order.iter().map(|&i| dwell[i]).collect();
            let shortest: u64 = chosen
                .iter()
                .zip(&floors)
                .map(|(d, f)| match d.body {
                    PageBody::Conditions { .. } => self.min_frames(info.product_id),
                    _ => *f,
                })
                .sum();
            if shortest > slot && !merged && self.merge_board(&mut drafts) {
                // Even the board at its minimum page times does not fit (a
                // bulletin took part of the slot): the board's lead shares
                // a page, once.
                merged = true;
                continue;
            }
            self.share_board(info, &chosen, &mut floors, slot);
            // Still too long (a bulletin took most of the slot): the
            // forecast page gives way to the board, whose audiences do not
            // rotate, and its lines are logged by name.
            while floors.iter().sum::<u64>() > slot
                && let Some(at) = chosen.iter().rposition(crate::pack::is_forecast)
            {
                let draft = chosen.remove(at);
                floors.remove(at);
                order.remove(at);
                self.log_unplaced(info, &draft);
            }
            let wants = self.needs(info, &chosen);
            let pages = Self::place(start, end, &chosen, &floors, &wants);
            let Some((index, reasons)) = self.refused(info, &pages) else {
                // Chosen pages past the slot are anchors (`choose` adds
                // queue pages only while they fit).
                for draft in chosen.drain(pages.len()..) {
                    self.log_unplaced(info, &draft);
                }
                self.log_shortfall(info, &drafts, &order[..pages.len()]);
                return pages;
            };
            let draft = drafts.remove(order[index]);
            match self.split(&draft) {
                Some((first, second)) => {
                    drafts.insert(order[index], second);
                    drafts.insert(order[index], first);
                }
                None => self.rejected.push(RejectedPage {
                    product_id: info.product_id.to_string(),
                    title: draft.title,
                    evidence_ids: draft.credits.evidence,
                    reasons,
                }),
            }
        }
        Vec::new()
    }

    /// Whether one page with a fixed frame range can be presented, as part
    /// `index` of `pages`; a refusal is logged.
    pub(crate) fn admits(&mut self, info: SceneInfo<'_>, pages: &[Page], index: usize) -> bool {
        let check = self.page_check(info, pages, index);
        match self.presenter.check(&check) {
            Ok(()) => true,
            Err(reasons) => {
                self.rejected.push(RejectedPage {
                    product_id: info.product_id.to_string(),
                    title: pages[index].title.clone(),
                    evidence_ids: pages[index].evidence_ids.clone(),
                    reasons,
                });
                false
            }
        }
    }

    /// Two pages holding the first and second half of a draft's items, each
    /// with its own credits; `None` for a page of one item.
    pub(crate) fn split(&self, draft: &Draft) -> Option<(Draft, Draft)> {
        let sourced = |items_a, items_b, credits_a: Credits, credits_b: Credits| {
            Some((
                Draft::sourced(&draft.title, items_a, credits_a),
                Draft::sourced(&draft.title, items_b, credits_b),
            ))
        };
        let publication = self.live;
        macro_rules! halves {
            ($items:expr, $variant:ident, $field:ident) => {{
                let items = $items;
                if items.len() < 2 {
                    return None;
                }
                let (a, b) = items.split_at(items.len().div_ceil(2));
                let credits = |part: &[_]| match publication {
                    Some(p) if !draft.credits.display.is_empty() => Credits::of(p, part),
                    _ => draft.credits.clone(),
                };
                sourced(
                    PageBody::$variant { $field: a.to_vec() },
                    PageBody::$variant { $field: b.to_vec() },
                    credits(a),
                    credits(b),
                )
            }};
        }
        match &draft.body {
            PageBody::Conditions { rows } => halves!(rows, Conditions, rows),
            PageBody::Incidents { items } => halves!(items, Incidents, items),
            PageBody::Outages { items } => halves!(items, Outages, items),
            PageBody::Vulnerabilities { cards } => halves!(cards, Vulnerabilities, cards),
            PageBody::Patches { items } => halves!(items, Patches, items),
            PageBody::Advisories { items } => halves!(items, Advisories, items),
            PageBody::ConsumerAdvisories { items } => halves!(items, ConsumerAdvisories, items),
            PageBody::News { items } => halves!(items, News, items),
            PageBody::Media { items } => halves!(items, Media, items),
            PageBody::UpNext { entries } => {
                if entries.len() < 2 {
                    return None;
                }
                let (a, b) = entries.split_at(entries.len().div_ceil(2));
                sourced(
                    PageBody::UpNext {
                        entries: a.to_vec(),
                    },
                    PageBody::UpNext {
                        entries: b.to_vec(),
                    },
                    draft.credits.clone(),
                    draft.credits.clone(),
                )
            }
            PageBody::SourceStatus {
                product_title,
                sources,
            } => {
                if sources.len() < 2 {
                    return None;
                }
                let (a, b) = sources.split_at(sources.len().div_ceil(2));
                let page = |part: &[_]| PageBody::SourceStatus {
                    product_title: product_title.clone(),
                    sources: part.to_vec(),
                };
                sourced(
                    page(a),
                    page(b),
                    draft.credits.clone(),
                    draft.credits.clone(),
                )
            }
            PageBody::LocalForecast { forecast } => {
                let lines = crate::views::lines_of(forecast);
                if lines.len() < 2 {
                    return None;
                }
                // Break between periods when one is near the middle, else
                // between lines; a line is never cut.
                let middle = lines.len().div_ceil(2);
                let cut = (1..lines.len())
                    .filter(|&k| lines[k].0 != lines[k - 1].0)
                    .min_by_key(|k| k.abs_diff(middle))
                    .unwrap_or(middle);
                let (a, b) = lines.split_at(cut);
                Some((
                    self.forecast_draft(draft, a, forecast),
                    self.forecast_draft(draft, b, &crate::pack::without_banner(forecast)),
                ))
            }
            PageBody::Ident { .. }
            | PageBody::ExtendedForecast { .. }
            | PageBody::Trend { .. }
            | PageBody::History { .. }
            | PageBody::Tip { .. }
            | PageBody::Bulletin { .. }
            | PageBody::Recap { .. }
            | PageBody::Correction { .. } => None,
        }
    }
}
