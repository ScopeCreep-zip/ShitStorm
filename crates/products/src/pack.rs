//! Local Forecast pages packed to the renderer's budget, and forecast
//! lines that cannot air refused by name (docs/08 "Local Forecast by
//! axis"): a forecast line is never dropped without a `RejectedPage`.
//! The pages take turns as any other page of the slot (`budget`, docs/08
//! "Pages per slot"). A patch board is packed the same way, onto
//! continuation pages each as full as the table holds (docs/08 "Names,
//! not counts").

use station_contracts::publication::PatchItem;
use station_contracts::scene::{
    ForecastAlert, ForecastLine, LocalForecast, Page, PageBody, RejectedPage,
};

use crate::sourced::Credits;
use crate::tile::SceneInfo;
use crate::views::{forecast_credits, forecast_part, lines_of};
use crate::{Compiler, Draft};

/// The rotation key the Extended Forecast airs under.
pub(crate) const EXTENDED_KEY: &str = "extended-forecast";

pub(crate) fn is_forecast(draft: &Draft) -> bool {
    matches!(draft.body, PageBody::LocalForecast { .. })
}

/// The rotation key of a forecast line, logged with the pages that show
/// it: its sentence, so a line that changes is a new line.
pub(crate) fn line_key(line: &ForecastLine) -> String {
    format!("{LINE_PREFIX}{}", line.text)
}

/// What every forecast line's rotation key starts with.
pub(crate) const LINE_PREFIX: &str = "forecast-line:";

/// `forecast` without its banner: the banner opens the first page only, as
/// the watch statement opened the R08 text it was part of.
pub(crate) fn without_banner(forecast: &LocalForecast) -> LocalForecast {
    LocalForecast {
        alert: None,
        ..forecast.clone()
    }
}

/// The longest a page of forecast lines dwells: 12 s, or the product's
/// minimum page time if longer. A denser page would hold the reserved
/// forecast page past what the slot leaves beside its board; the lines
/// take turns on pages of this size instead (docs/08 "Pages per slot";
/// research: cap dense pages at 12 s).
const DENSE_PAGE_SECONDS: u64 = 12;

impl Compiler<'_> {
    fn dense_frames(&self, info: SceneInfo<'_>) -> u64 {
        (DENSE_PAGE_SECONDS * self.fps).max(self.min_frames(info.product_id))
    }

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
            // The banner opens the first page only.
            let mut source = forecast.clone();
            let mut from = 0;
            while from < lines.len() {
                let rest = &lines[from..];
                let taken = self.longest_fit(rest.len(), |c, k| {
                    let page = c.forecast_draft(&draft, &rest[..k], &source);
                    (k == 1
                        || c.dwell(info, std::slice::from_ref(&page))[0] <= c.dense_frames(info))
                        && c.check_alone(info, &page).is_ok()
                });
                if taken == 0
                    && let Some(alert) = source.alert.take()
                {
                    // No line fits beside the banner: it opens a page alone.
                    self.banner_alone(info, &draft, &source, alert, &mut out);
                } else if taken == 0 {
                    let page = self.forecast_draft(&draft, &rest[..1], &source);
                    let reasons = self.check_alone(info, &page).err().unwrap_or_default();
                    self.refuse_line(info, rest[0].1, reasons);
                    from += 1;
                } else {
                    out.push(self.forecast_draft(&draft, &rest[..taken], &source));
                    source.alert = None;
                    from += taken;
                }
            }
        }
        out
    }

    /// The banner as a page of its own, or refused by name when even that
    /// cannot be shown.
    fn banner_alone(
        &mut self,
        info: SceneInfo<'_>,
        draft: &Draft,
        source: &LocalForecast,
        alert: ForecastAlert,
        out: &mut Vec<Draft>,
    ) {
        let banner = LocalForecast {
            alert: Some(alert.clone()),
            ..source.clone()
        };
        let page = self.forecast_draft(draft, &[], &banner);
        match self.check_alone(info, &page) {
            Ok(()) => out.push(page),
            Err(reasons) => {
                self.rejected.push(RejectedPage {
                    product_id: info.product_id.to_string(),
                    title: format!("Local Forecast: {}", alert.text),
                    evidence_ids: alert.evidence_ids,
                    reasons,
                });
            }
        }
    }

    fn refuse_line(&mut self, info: SceneInfo<'_>, line: &ForecastLine, reasons: Vec<String>) {
        self.rejected.push(RejectedPage {
            product_id: info.product_id.to_string(),
            title: format!("Local Forecast: {}", line.text),
            evidence_ids: line.evidence_ids.clone(),
            reasons,
        });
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
