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

use station_contracts::Fallback;
use station_contracts::publication::Credit;
use station_contracts::scene::{Page, PageBody, RejectedPage};

use crate::present::PageCheck;
use crate::sourced::Credits;
use crate::{Compiler, Draft, MIN_PAGE_SECONDS, READING_WORDS_PER_MINUTE, body_words};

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
    pub(crate) fn min_frames(&self) -> u64 {
        MIN_PAGE_SECONDS * self.fps
    }

    /// The presenter's view of page `index` of `pages` in `info`'s scene.
    /// Built from copies of the compiler's fields so the presenter can be
    /// borrowed while the view is alive.
    fn page_check<'p>(&self, info: SceneInfo<'p>, pages: &'p [Page], index: usize) -> PageCheck<'p>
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
    fn needs(&mut self, info: SceneInfo<'_>, drafts: &[Draft]) -> Vec<u64> {
        let preview: Vec<Page> = drafts.iter().map(|d| d.clone().into_page(0, 0)).collect();
        (0..drafts.len())
            .map(|index| {
                let check = self.page_check(info, &preview, index);
                let narration = self.presenter.narration_frames(&check);
                let reading =
                    body_words(&drafts[index].body) * 60 * self.fps / READING_WORDS_PER_MINUTE;
                reading.max(narration).max(self.min_frames())
            })
            .collect()
    }

    /// Give drafts frame ranges that tile `start..end`. Pages are kept in
    /// order while they fit; time left over is shared in proportion to each
    /// page's need, so no kept page gets less than it requires.
    fn place(start: u64, end: u64, drafts: &[Draft], needs: &[u64]) -> Vec<Page> {
        let total = end.saturating_sub(start);
        let mut kept = 0;
        let mut sum = 0u64;
        for need in needs {
            if kept > 0 && sum + need > total {
                break;
            }
            sum += need;
            kept += 1;
        }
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
        mut drafts: Vec<Draft>,
    ) -> Vec<Page> {
        for _ in 0..MAX_ROUNDS {
            if drafts.is_empty() {
                return Vec::new();
            }
            let needs = self.needs(info, &drafts);
            let pages = Self::place(start, end, &drafts, &needs);
            let Some((index, reasons)) = self.refused(info, &pages) else {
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
    fn split(&self, draft: &Draft) -> Option<(Draft, Draft)> {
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
            PageBody::Ident { .. }
            | PageBody::Trend { .. }
            | PageBody::Tip { .. }
            | PageBody::Bulletin { .. }
            | PageBody::Recap { .. }
            | PageBody::Correction { .. } => None,
        }
    }
}
