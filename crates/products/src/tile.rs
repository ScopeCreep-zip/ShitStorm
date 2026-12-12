//! Giving drafts frame ranges, and refusing what cannot be presented.
//!
//! A paced scene (docs/08 "Content sets the pace") gives every page what it
//! needs: its narration at the voice's natural pace and its reading time at
//! the reference speed, never under the minimum page time, so nothing is
//! dropped or silenced for time. Only a product whose pages pass the pass
//! cap (`cap`) airs part of them, the rest rotating into the next pass. A
//! held scene (frames fixed: the fallback variant, or a scene already on
//! air) keeps its pages in order while their dwell fits and shares the time
//! left in proportion to what their narration wants (04 "Scene grammar").
//!
//! Every tiled page is then shown to the presenter. A page it refuses is
//! split into two smaller pages when it holds more than one item, and is
//! dropped when it holds one; the scene is tiled again until every page
//! passes. Local Forecast pages are packed first (`pack`).

use station_contracts::Fallback;
use station_contracts::publication::Credit;
use station_contracts::scene::{Page, PageBody, RejectedPage, Scene};

use crate::present::PageCheck;
use crate::sourced::Credits;
use crate::{Compiler, Draft, READING_WORDS_PER_MINUTE, body_words};

/// Splitting halves a page each round, so this bounds the work for any
/// page count a scene can hold.
const MAX_ROUNDS: usize = 64;

/// The frames a scene fills: from a start for as long as its pages need,
/// or a held half-open range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    Paced(u64),
    Held(u64, u64),
}

impl Span {
    pub fn start(self) -> u64 {
        match self {
            Span::Paced(start) | Span::Held(start, _) => start,
        }
    }
}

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
    /// reference speed, never under the minimum page time. A held scene
    /// keeps the pages whose dwell fits.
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

    /// Frames of the pages `place` keeps from `needs` in a span of `span`
    /// frames: those that fit in order, and always the first.
    fn kept_need(span: u64, needs: &[u64]) -> u64 {
        let mut sum = 0;
        for (index, need) in needs.iter().enumerate() {
            if index > 0 && sum + need > span {
                break;
            }
            sum += need;
        }
        sum
    }

    /// Give drafts frame ranges that tile a held `start..end`. Pages are
    /// kept in order while their dwell (`floors`) fits; each kept page gets
    /// its dwell, and the time left over is shared in proportion to what
    /// its narration and reading want beyond it (`wants`), or to the dwell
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

    /// Each draft from `start` for exactly what it needs.
    fn pace(start: u64, drafts: &[Draft], needs: &[u64]) -> Vec<Page> {
        let mut cursor = start;
        drafts
            .iter()
            .zip(needs)
            .map(|(draft, need)| {
                let page = draft.clone().into_page(cursor, cursor + need);
                cursor += need;
                page
            })
            .collect()
    }

    /// Pad the last page of a paced block to a whole second, so the next
    /// block starts on one: block starts are kept in whole Unix seconds.
    pub(crate) fn whole_seconds(&self, scenes: &mut [Scene]) {
        if self.rundown.cues.last().is_none_or(|c| c.held.is_some()) {
            return;
        }
        let Some(last) = scenes.last_mut() else {
            return;
        };
        let end = last.end_frame.next_multiple_of(self.fps);
        if let Some(page) = last.pages.last_mut() {
            page.end_frame = end;
        }
        last.end_frame = end;
    }

    /// The first page the presenter refuses, with its reasons.
    fn refused(&mut self, info: SceneInfo<'_>, pages: &[Page]) -> Option<(usize, Vec<String>)> {
        (0..pages.len()).find_map(|index| {
            let check = self.page_check(info, pages, index);
            self.presenter.check(&check).err().map(|why| (index, why))
        })
    }

    /// Tile `drafts` over `span` with every page checked. Empty when
    /// nothing can be presented. A paced span airs every page for what it
    /// needs, up to the pass cap; a held span the pages whose dwell fits
    /// (those left out are logged). A page the presenter refuses is split
    /// and the scene tiled again.
    pub(crate) fn tile(
        &mut self,
        info: SceneInfo<'_>,
        span: Span,
        drafts: Vec<Draft>,
    ) -> Vec<Page> {
        let mut drafts = self.pack(info, drafts);
        for _ in 0..MAX_ROUNDS {
            if drafts.is_empty() {
                return Vec::new();
            }
            let needs = self.needs(info, &drafts);
            let (order, pages) = match span {
                Span::Paced(start) => {
                    let order = self.within_cap(&drafts, &needs);
                    let chosen: Vec<Draft> = order.iter().map(|&i| drafts[i].clone()).collect();
                    // What a page says depends on the pages beside it (a
                    // board names the cards whose detail pages are not in
                    // the scene), so the chosen pages are sized again.
                    let wants = self.needs(info, &chosen);
                    (order, Self::pace(start, &chosen, &wants))
                }
                Span::Held(start, end) => {
                    let floors = self.dwell(info, &drafts);
                    let pages = Self::place(start, end, &drafts, &floors, &needs);
                    ((0..pages.len()).collect(), pages)
                }
            };
            let Some((index, reasons)) = self.refused(info, &pages) else {
                self.log_left_out(info, span, &drafts, &order);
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

    /// Log the drafts `order` leaves out of `span`: past the pass cap they
    /// rotate into the next pass; past a held scene's frames they wait for
    /// the scene's next airing.
    fn log_left_out(&mut self, info: SceneInfo<'_>, span: Span, drafts: &[Draft], order: &[usize]) {
        let waiting: Vec<&Draft> = (0..drafts.len())
            .filter(|i| !order.contains(i))
            .map(|i| &drafts[i])
            .collect();
        if waiting.is_empty() {
            return;
        }
        let reason = match span {
            Span::Paced(_) => format!(
                "rotated to the next pass: the product's pages pass the {}-second cap",
                crate::cap::PASS_CAP_SECONDS
            ),
            Span::Held(..) => "the scene's frames are held and end before this page".to_string(),
        };
        for draft in waiting {
            self.rejected.push(RejectedPage {
                product_id: info.product_id.to_string(),
                title: draft.title.clone(),
                evidence_ids: draft.credits.evidence.clone(),
                reasons: vec![reason.clone()],
            });
        }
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
