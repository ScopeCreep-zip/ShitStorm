//! Giving drafts frame ranges, and refusing what cannot be presented.
//!
//! A page is sized by the larger of its reading time at the reference speed
//! and its narration at the voice's natural pace, never under the minimum
//! page time (04 "Scene grammar": measured reading speed and narration
//! duration choose page count within the slot). Pages are kept in order
//! while they fit the slot; the rest rotate to later blocks.
//!
//! Every tiled page is then shown to the presenter. A page it refuses is
//! split into two smaller pages when it holds more than one item, and is
//! dropped when it holds one; the slot is re-tiled until every page passes.
//! Local Forecast pages are packed first and yield their last lines, each
//! refused by name, to the product's own pages (`pack`).

use station_contracts::Fallback;
use station_contracts::publication::{Credit, PatchItem, Scope, ScopeAssessment};
use station_contracts::scene::{Page, PageBody, RejectedPage};

use crate::pack::is_forecast;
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
    /// below the product's minimum page time. The board's narration drops
    /// its supporting sentences and its opener for time before any lead
    /// (narration `Class`), so a shorter page still airs every audience,
    /// where a page pushed off the slot would take audiences off the air.
    ///
    /// When even the minimum page times do not fit (a bulletin took part
    /// of the slot) and the lead audience has a page of its own, the board
    /// is laid out again with the lead first on a shared page, and `true`
    /// asks for the needs to be measured again.
    fn share_board(
        &self,
        info: SceneInfo<'_>,
        drafts: &mut Vec<Draft>,
        needs: &mut [u64],
        (slot, may_merge): (u64, bool),
    ) -> bool {
        let is_board = |d: &Draft| matches!(d.body, PageBody::Conditions { .. });
        let Some(first) = drafts.iter().position(is_board) else {
            return false;
        };
        let last = first + drafts[first..].iter().take_while(|d| is_board(d)).count();
        let room = slot.saturating_sub(needs[..first].iter().sum());
        let total: u64 = needs[first..last].iter().sum();
        if total <= room {
            return false;
        }
        let floor = self.min_frames(info.product_id);
        if may_merge && (last - first) as u64 * floor > room && self.merge_lead(drafts, first, last)
        {
            return true;
        }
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
                return false;
            }
        }
    }

    /// Lay the board in `drafts[first..last]` out again with its lone lead
    /// audience first on a shared page; `false` when the lead shares a
    /// page already, or doing so would not save a page.
    fn merge_lead(&self, drafts: &mut Vec<Draft>, first: usize, last: usize) -> bool {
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
    /// order while they fit; time left over is shared in proportion to each
    /// page's need, so no kept page gets less than it requires.
    fn place(start: u64, end: u64, drafts: &[Draft], needs: &[u64]) -> Vec<Page> {
        let total = end.saturating_sub(start);
        let sum = Self::kept_need(total, needs);
        let kept = needs
            .iter()
            .scan(0u64, |acc, need| {
                *acc += need;
                Some(*acc)
            })
            .take_while(|acc| *acc <= sum)
            .count();
        let mut pages = Vec::with_capacity(kept);
        let mut cursor = start;
        let mut cumulative = 0u64;
        for (index, (draft, need)) in drafts.iter().zip(needs).take(kept).enumerate() {
            cumulative += need;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "The proportional offset is at most total because cumulative is at most sum"
            )]
            let page_end = if index + 1 == kept {
                end
            } else {
                start + (u128::from(total) * u128::from(cumulative) / u128::from(sum.max(1))) as u64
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
    /// nothing can be presented.
    pub(crate) fn tile(
        &mut self,
        info: SceneInfo<'_>,
        start: u64,
        end: u64,
        drafts: Vec<Draft>,
    ) -> Vec<Page> {
        let mut drafts = self.pack(info, drafts);
        let mut merged = false;
        for _ in 0..MAX_ROUNDS {
            if drafts.is_empty() {
                return Vec::new();
            }
            let mut needs = self.needs(info, &drafts);
            let slot = end.saturating_sub(start);
            // Leading forecast pages leave room for the product's lead page
            // (the first that is not a forecast) and the whole conditions
            // board (its audiences do not rotate to a later block as
            // records do): while they push one of those off the slot,
            // forecast lines are refused in turn (docs/08 "Local Forecast
            // by axis", "Every forecast line airs"). One page of due lines
            // holds its time when the lead page and the board at its
            // shortest still fit beside it.
            let lead =
                |d: &Draft| is_forecast(d) || matches!(d.body, PageBody::ExtendedForecast { .. });
            if let Some(own) = drafts.iter().position(|d| !lead(d))
                && drafts[..own].iter().any(is_forecast)
            {
                let board = board_pages(&drafts, own);
                let before = needs[..own].iter().sum::<u64>();
                // The whole board, not only the pages that fit: a board
                // page pushed off the slot is an audience off the air.
                let kept = needs[own..=own + board].iter().sum::<u64>();
                // Board pages share down to the minimum page time
                // (`share_board`); a record page does not.
                let floor = self.min_frames(info.product_id);
                let shortest = (own..=own + board)
                    .map(|i| match drafts[i].body {
                        PageBody::Conditions { .. } => floor,
                        _ if i == own => needs[i],
                        _ => 0,
                    })
                    .sum::<u64>();
                // An Extended Forecast still here is due: it and its
                // board come first (`yield_extended`).
                let extended = drafts[..own]
                    .iter()
                    .any(|d| matches!(d.body, PageBody::ExtendedForecast { .. }));
                let hold = !extended && before + shortest.min(kept) <= slot;
                if before + kept > slot
                    && (self.yield_extended(info, &mut drafts, own)
                        || self.yield_line(info, &mut drafts, own, hold))
                {
                    continue;
                }
            }
            // Once only: a page the presenter then splits must not undo it.
            if self.share_board(info, &mut drafts, &mut needs, (slot, !merged)) {
                merged = true;
                continue;
            }
            let pages = Self::place(start, end, &drafts, &needs);
            let Some((index, reasons)) = self.refused(info, &pages) else {
                self.refuse_unplaced(info, &drafts[pages.len()..]);
                self.log_rotated(info, &pages, &drafts[pages.len()..]);
                return pages;
            };
            let draft = drafts.remove(index);
            match self.split(&draft) {
                Some((first, second)) => {
                    drafts.insert(index, second);
                    drafts.insert(index, first);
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

/// The pages after the product's own page (`drafts[own]`) kept with it:
/// the whole conditions board, and the patch outlook up to the page that
/// brings the last product due on a day the Extended Forecast marks "US
/// deadlines", since the panel names none of them and leaves every one to
/// the outlook (docs/08 "Names, not counts").
fn board_pages(drafts: &[Draft], own: usize) -> usize {
    let marked: Vec<&str> = drafts[..own]
        .iter()
        .filter_map(|d| match &d.body {
            PageBody::ExtendedForecast { forecast } => Some(&forecast.panels),
            _ => None,
        })
        .flatten()
        .filter(|p| {
            p.figures
                .iter()
                .any(|f| f == crate::forecast::DEADLINES_FIGURE)
        })
        .map(|p| p.date.as_str())
        .collect();
    let due = |i: &PatchItem| i.deadline.as_deref().is_some_and(|d| marked.contains(&d));
    let mut aired: Vec<&str> = match &drafts[own].body {
        PageBody::Patches { items } => items.iter().map(|i| i.product.as_str()).collect(),
        _ => Vec::new(),
    };
    let mut board = 0;
    for (index, draft) in drafts[own + 1..].iter().enumerate() {
        match &draft.body {
            PageBody::Conditions { .. } => board = index + 1,
            PageBody::Patches { items } => {
                for item in items {
                    if due(item) && !aired.contains(&item.product.as_str()) {
                        board = index + 1;
                        aired.push(&item.product);
                    }
                }
            }
            _ => break,
        }
    }
    board
}
