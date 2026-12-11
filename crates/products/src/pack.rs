//! Local Forecast pages packed to the renderer's budget, and forecast
//! lines that cannot air refused by name (docs/08 "Local Forecast by
//! axis"): a forecast line is never dropped without a `RejectedPage`.
//! A patch board is packed the same way, onto continuation pages each as
//! full as the table holds (docs/08 "Names, not counts").

use station_contracts::publication::PatchItem;
use station_contracts::scene::{ForecastLine, LocalForecast, Page, PageBody, RejectedPage};

use crate::sourced::{Credits, Sourced};
use crate::tile::SceneInfo;
use crate::views::{forecast_credits, forecast_part, lines_of};
use crate::{Compiler, Draft};

pub(crate) fn is_forecast(draft: &Draft) -> bool {
    matches!(draft.body, PageBody::LocalForecast { .. })
}

impl Compiler<'_> {
    /// `lines` of `forecast` as a page of `draft`'s title, credited to the
    /// sources of those lines.
    pub(crate) fn forecast_draft(
        &self,
        draft: &Draft,
        lines: &[(usize, &ForecastLine)],
        forecast: &LocalForecast,
    ) -> Draft {
        let part = forecast_part(lines, forecast);
        let credits = match self.live {
            Some(publication) => forecast_credits(publication, &part),
            None => draft.credits.clone(),
        };
        Draft::sourced(
            &draft.title,
            PageBody::LocalForecast { forecast: part },
            credits,
        )
    }

    /// `items` of a patch board as a page of `draft`'s title, credited to
    /// their own sources.
    fn patch_draft(&self, draft: &Draft, items: &[PatchItem]) -> Draft {
        let credits = match self.live {
            Some(publication) if !draft.credits.display.is_empty() => {
                Credits::of(publication, items)
            }
            _ => draft.credits.clone(),
        };
        Draft::sourced(
            &draft.title,
            PageBody::Patches {
                items: items.to_vec(),
            },
            credits,
        )
    }

    /// The largest `k` up to `n` for which `fits` admits the first `k`
    /// lines; zero when not even the first fits. Admission only gets
    /// harder as lines are added, so the first refusal ends the search.
    pub(crate) fn longest_fit(
        &mut self,
        n: usize,
        mut fits: impl FnMut(&mut Self, usize) -> bool,
    ) -> usize {
        (1..=n).take_while(|&k| fits(self, k)).count()
    }

    /// Whether `draft` can be presented as a page of its own, for as long
    /// as it needs.
    fn check_alone(&mut self, info: SceneInfo<'_>, draft: &Draft) -> Result<(), Vec<String>> {
        let need = self.needs(info, std::slice::from_ref(draft))[0];
        let pages = [draft.clone().into_page(0, need)];
        let check = self.page_check(info, &pages, 0);
        self.presenter.check(&check)
    }

    /// Every Local Forecast draft as pages holding as many of its lines as
    /// the presenter admits on one page; a line that fits no page alone is
    /// refused. Other drafts pass through in place.
    pub(crate) fn pack(&mut self, info: SceneInfo<'_>, drafts: Vec<Draft>) -> Vec<Draft> {
        let mut out = Vec::with_capacity(drafts.len());
        for draft in drafts {
            if let PageBody::Patches { items } = &draft.body
                && items.len() > 1
            {
                let mut rest = items.as_slice();
                while !rest.is_empty() {
                    let taken = self
                        .longest_fit(rest.len(), |c, k| {
                            let page = c.patch_draft(&draft, &rest[..k]);
                            c.check_alone(info, &page).is_ok()
                        })
                        .max(1);
                    out.push(self.patch_draft(&draft, &rest[..taken]));
                    rest = &rest[taken..];
                }
                continue;
            }
            let PageBody::LocalForecast { forecast } = &draft.body else {
                out.push(draft);
                continue;
            };
            let lines = lines_of(forecast);
            let mut from = 0;
            while from < lines.len() {
                let rest = &lines[from..];
                let taken = self.longest_fit(rest.len(), |c, k| {
                    let page = c.forecast_draft(&draft, &rest[..k], forecast);
                    c.check_alone(info, &page).is_ok()
                });
                if taken == 0 {
                    let page = self.forecast_draft(&draft, &rest[..1], forecast);
                    let reasons = self.check_alone(info, &page).err().unwrap_or_default();
                    self.refuse_line(info, rest[0].1, reasons);
                    from += 1;
                } else {
                    out.push(self.forecast_draft(&draft, &rest[..taken], forecast));
                    from += taken;
                }
            }
        }
        out
    }

    fn refuse_line(&mut self, info: SceneInfo<'_>, line: &ForecastLine, reasons: Vec<String>) {
        self.rejected.push(RejectedPage {
            product_id: info.product_id.to_string(),
            title: format!("Local Forecast: {}", line.text),
            evidence_ids: line.evidence_ids.clone(),
            reasons,
        });
    }

    /// Refuse the last line of forecast draft `index` for want of time
    /// before the product's own pages; the draft goes when it is empty.
    pub(crate) fn refuse_last_line(
        &mut self,
        info: SceneInfo<'_>,
        drafts: &mut Vec<Draft>,
        index: usize,
    ) {
        let draft = drafts.remove(index);
        let PageBody::LocalForecast { forecast } = &draft.body else {
            drafts.insert(index, draft);
            return;
        };
        let lines = lines_of(forecast);
        let Some((last, kept)) = lines.split_last() else {
            return;
        };
        let reason = "no time in the slot before the product's own pages".to_string();
        self.refuse_line(info, last.1, vec![reason]);
        if !kept.is_empty() {
            drafts.insert(index, self.forecast_draft(&draft, kept, forecast));
        }
    }

    /// Refuse every line of the forecast drafts, and every conditions
    /// board page, the slot had no time for: neither rotates to a later
    /// block as a record does, so neither may vanish unlogged.
    pub(crate) fn refuse_unplaced(&mut self, info: SceneInfo<'_>, drafts: &[Draft]) {
        for draft in drafts {
            match &draft.body {
                PageBody::LocalForecast { forecast } => {
                    for (_, line) in lines_of(forecast) {
                        let reason = "the slot ends before this forecast line".to_string();
                        self.refuse_line(info, line, vec![reason]);
                    }
                }
                PageBody::Conditions { .. } => self.rejected.push(RejectedPage {
                    product_id: info.product_id.to_string(),
                    title: draft.title.clone(),
                    evidence_ids: draft.credits.evidence.clone(),
                    reasons: vec!["the slot ends before this board page".to_string()],
                }),
                _ => {}
            }
        }
    }

    /// Log each vulnerability card the slot had no time for and that no
    /// placed page shows: it is not dropped but rotated, and leads a later
    /// block (it is then the least recently aired).
    pub(crate) fn log_rotated(&mut self, info: SceneInfo<'_>, pages: &[Page], drafts: &[Draft]) {
        let shown: Vec<&String> = pages.iter().flat_map(|p| &p.evidence_ids).collect();
        let mut logged: Vec<String> = Vec::new();
        for draft in drafts {
            let PageBody::Vulnerabilities { cards } = &draft.body else {
                continue;
            };
            for card in cards {
                let id = card.evidence_id();
                if shown.contains(&&id) || logged.contains(&id) {
                    continue;
                }
                self.rejected.push(RejectedPage {
                    product_id: info.product_id.to_string(),
                    title: format!("{}: {}", draft.title, card.cve_id),
                    evidence_ids: vec![id.clone()],
                    reasons: vec![
                        "rotated: the slot ends before this card, which leads a later block"
                            .to_string(),
                    ],
                });
                logged.push(id);
            }
        }
    }

    /// The first lines of `draft`'s forecast that can be shown in frames
    /// `start..end` after `pages`, as one page; `None` when not even the
    /// first line can.
    pub(crate) fn forecast_page_in(
        &mut self,
        info: SceneInfo<'_>,
        pages: &[Page],
        draft: &Draft,
        (start, end): (u64, u64),
    ) -> Option<Draft> {
        let PageBody::LocalForecast { forecast } = &draft.body else {
            return None;
        };
        let lines = lines_of(forecast);
        let taken = self.longest_fit(lines.len(), |c, k| {
            let mut trial = pages.to_vec();
            trial.push(
                c.forecast_draft(draft, &lines[..k], forecast)
                    .into_page(start, end),
            );
            let check = c.page_check(info, &trial, trial.len() - 1);
            c.presenter.check(&check).is_ok()
        });
        (taken > 0).then(|| self.forecast_draft(draft, &lines[..taken], forecast))
    }
}
