//! Local Forecast pages packed to the renderer's budget, and forecast
//! lines that cannot air refused by name (docs/08 "Local Forecast by
//! axis"): a forecast line is never dropped without a `RejectedPage`.
//! Lines without time take turns (docs/08 "Every forecast line airs").
//! A patch board is packed the same way, onto continuation pages each as
//! full as the table holds (docs/08 "Names, not counts").

use station_contracts::publication::PatchItem;
use station_contracts::scene::{
    ForecastAlert, ForecastLine, LocalForecast, Page, PageBody, RejectedPage,
};

use crate::sourced::{Credits, Sourced};
use crate::tile::SceneInfo;
use crate::views::{forecast_credits, forecast_part, lines_of};
use crate::{Compiler, Draft};

/// A forecast line not aired for this long is due: one page of due lines
/// holds its time ahead of the product's board. With the pages a slot
/// can give, every line then airs within the hour.
pub(crate) const LINE_DUE_SECONDS: i64 = 30 * 60;

/// The rotation key the Extended Forecast airs under.
pub(crate) const EXTENDED_KEY: &str = "extended-forecast";

/// The reason a forecast line waits for a later block.
const NO_TIME: &str = "no time in the slot before the product's own pages";

pub(crate) fn is_forecast(draft: &Draft) -> bool {
    matches!(draft.body, PageBody::LocalForecast { .. })
}

/// The rotation key of a forecast line, logged with the pages that show
/// it: its sentence, so a line that changes is a new line.
pub(crate) fn line_key(line: &ForecastLine) -> String {
    format!("forecast-line:{}", line.text)
}

/// `forecast` without its banner: the banner opens the first page only, as
/// the watch statement opened the R08 text it was part of.
pub(crate) fn without_banner(forecast: &LocalForecast) -> LocalForecast {
    LocalForecast {
        alert: None,
        ..forecast.clone()
    }
}

/// The forecast drafts among `drafts` as one forecast: periods in order,
/// one with the label of the period before it joined to it, the first
/// banner kept.
fn merged(drafts: &[Draft]) -> LocalForecast {
    let mut out = LocalForecast::default();
    for draft in drafts {
        let PageBody::LocalForecast { forecast } = &draft.body else {
            continue;
        };
        if out.alert.is_none() {
            out.alert.clone_from(&forecast.alert);
        }
        for period in &forecast.periods {
            match out.periods.last_mut() {
                Some(last) if last.label == period.label => {
                    last.lines.extend(period.lines.iter().cloned());
                }
                _ => out.periods.push(period.clone()),
            }
        }
    }
    out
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
            // The banner opens the first page only.
            let mut source = forecast.clone();
            let mut from = 0;
            while from < lines.len() {
                let rest = &lines[from..];
                let taken = self.longest_fit(rest.len(), |c, k| {
                    let page = c.forecast_draft(&draft, &rest[..k], &source);
                    c.check_alone(info, &page).is_ok()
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

    /// Hold the Extended Forecast among `drafts[..own]` for a later block
    /// when it aired within `LINE_DUE_SECONDS` and a Local Forecast line
    /// is due; `false` when it stays. Beside the Extended Forecast the
    /// patch board keeps every product due on a day it marks ("Names, not
    /// counts"), which leaves no page for the forecast, so the two take
    /// turns: a due Extended Forecast airs with its board and the lines
    /// yield, otherwise due lines take its time.
    pub(crate) fn yield_extended(
        &mut self,
        info: SceneInfo<'_>,
        drafts: &mut Vec<Draft>,
        own: usize,
    ) -> bool {
        let Some(at) =
            (0..own).find(|&i| matches!(drafts[i].body, PageBody::ExtendedForecast { .. }))
        else {
            return false;
        };
        let due = |key: &str| {
            self.history
                .last_aired(key)
                .is_none_or(|t| self.air_unix - t >= LINE_DUE_SECONDS)
        };
        let line_due = drafts[..own].iter().any(|d| match &d.body {
            PageBody::LocalForecast { forecast } => {
                lines_of(forecast).iter().any(|(_, l)| due(&line_key(l)))
            }
            _ => false,
        });
        if due(EXTENDED_KEY) || !line_due {
            return false;
        }
        let draft = drafts.remove(at);
        self.rejected.push(RejectedPage {
            product_id: info.product_id.to_string(),
            title: draft.title,
            evidence_ids: draft.credits.evidence,
            reasons: vec!["waits: due Local Forecast lines take its turn".to_string()],
        });
        true
    }

    /// Refuse one line of the forecast pages among `drafts[..own]` for
    /// want of time before the product's own pages, and pack the rest
    /// again; `false` when nothing was refused. The line refused is the
    /// one aired most recently, never-aired lines last and ties going to
    /// the later line, so the lines take turns where the same tail used
    /// to wait every block. With `hold`, one page of lines that are all
    /// due (`LINE_DUE_SECONDS`), and the banner opening it, keep their
    /// time ahead of the board.
    pub(crate) fn yield_line(
        &mut self,
        info: SceneInfo<'_>,
        drafts: &mut Vec<Draft>,
        own: usize,
        hold: bool,
    ) -> bool {
        let pages: Vec<usize> = (0..own).filter(|&i| is_forecast(&drafts[i])).collect();
        let (Some(&first), Some(&last)) = (pages.first(), pages.last()) else {
            return false;
        };
        let forecast = merged(&drafts[first..=last]);
        let lines = lines_of(&forecast);
        let aired = |line: &ForecastLine| self.history.last_aired(&line_key(line));
        let due =
            |line: &ForecastLine| aired(line).is_none_or(|t| self.air_unix - t >= LINE_DUE_SECONDS);
        // A banner that fits beside no line opens a page of its own, which
        // holds no line.
        let line_pages = pages
            .iter()
            .filter(|&&i| matches!(&drafts[i].body, PageBody::LocalForecast { forecast } if !forecast.periods.is_empty()))
            .count();
        if hold && line_pages == 1 && lines.iter().all(|(_, line)| due(line)) {
            return false;
        }
        let Some(victim) = (0..lines.len()).max_by_key(|&i| (aired(lines[i].1), i)) else {
            return false;
        };
        let line = lines[victim].1.clone();
        let kept: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != victim)
            .map(|(_, l)| *l)
            .collect();
        let rest = if kept.is_empty() {
            Vec::new()
        } else {
            let draft = self.forecast_draft(&drafts[first], &kept, &forecast);
            self.pack(info, vec![draft])
        };
        drafts.splice(first..=last, rest);
        self.refuse_line(info, &line, vec![NO_TIME.to_string()]);
        true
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
