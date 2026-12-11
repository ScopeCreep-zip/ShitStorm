//! The history pages of the trends product (docs/08 "History pages"),
//! aired on the history feature's own turn ("History feature"): one
//! period's pages each airing. The period is the one aired least recently
//! (ties: week, month, quarter, year), the rule the feature rotation uses.
//! Its catalog-by-vendor table always leads; the other subjects follow
//! least recently aired first, and those the slot has no time for rotate
//! to a later airing.

use station_contracts::publication::{HistoryView, Period, PeriodHistory, Publication, Scope};
use station_contracts::scene::{HistoryPage, HistorySubject, PageBody};

use crate::rotation::{AiredHistory, rotate_all};
use crate::sourced::Credits;
use crate::{Compiler, Draft};

/// The trends layout's recipe title (layouts.json `trends`), under the
/// period as its context line.
pub(crate) const HISTORY_TITLE: &str = "Historical Trends";

/// The prefix of every period's rotation key; only history pages carry
/// one, so the as-aired log tells a history airing from a chart airing of
/// the same product (`rotation::product_key`).
pub(crate) const PERIOD_KEY_PREFIX: &str = "trends.period.";

/// The rotation key a period airs under.
pub(crate) fn period_key(period: Period) -> String {
    format!("{PERIOD_KEY_PREFIX}{}", period.noun())
}

/// The period aired least recently; ties in `Period::ALL` order.
pub(crate) fn choose_period<'v>(
    view: &'v HistoryView,
    history: &AiredHistory,
) -> Option<&'v PeriodHistory> {
    view.periods.iter().min_by_key(|p| {
        (
            history
                .last_aired(&period_key(p.period))
                .unwrap_or(i64::MIN),
            Period::ALL.iter().position(|q| *q == p.period),
        )
    })
}

/// The period's pages in air order: the vendor table, then every other
/// subject that has something to show, least recently aired first. The
/// station record airs one audience a page, the one aired least recently.
pub(crate) fn period_pages(
    view: &HistoryView,
    h: &PeriodHistory,
    history: &AiredHistory,
) -> Vec<HistoryPage> {
    let page = |subject| HistoryPage {
        period: h.period,
        from: h.from.clone(),
        to: h.to.clone(),
        subject,
    };
    let lead = page(HistorySubject::Vendors {
        total: h.kev.total,
        prior_total: h.kev.prior_total,
        rows: h.kev.vendors.clone(),
        ransomware: h.kev.ransomware,
    });
    let mut rest = Vec::new();
    if h.due.total > 0 {
        rest.push(page(HistorySubject::Deadlines {
            total: h.due.total,
            prior_total: h.due.prior_total,
            rows: h.due.vendors.clone(),
        }));
    }
    let records: Vec<_> = view
        .records
        .iter()
        .filter(|r| h.period.records().contains(&r.unit))
        .cloned()
        .collect();
    if !records.is_empty() {
        rest.push(page(HistorySubject::Records {
            records,
            total: h.kev.total,
            leader: h.kev.vendors.first().cloned(),
        }));
    }
    if !h.weekly.is_empty() {
        rest.push(page(HistorySubject::Chart {
            points: h.weekly.clone(),
            total: h.kev.total,
            prior_total: h.kev.prior_total,
            catalog_total: view.catalog_total,
        }));
    }
    // Before a day is recorded every audience has the same "records begin"
    // page; once recorded, only audiences with time held.
    let audiences: Vec<Scope> = if h.conditions.recorded_days == 0 {
        Scope::ALL.to_vec()
    } else {
        h.conditions.audiences.iter().map(|a| a.scope).collect()
    };
    let station: Vec<HistoryPage> = audiences
        .into_iter()
        .map(|scope| {
            let held = h
                .conditions
                .audiences
                .iter()
                .find(|a| a.scope == scope)
                .map_or_default(|a| a.held.clone());
            page(HistorySubject::Station {
                scope,
                recorded_days: h.conditions.recorded_days,
                window_days: u32::try_from(h.period.days()).unwrap_or(u32::MAX),
                from: view.station_from.clone(),
                held,
            })
        })
        .collect();
    let audience_key = |p: &HistoryPage| match &p.subject {
        HistorySubject::Station { scope, .. } => format!("history:station:{}", scope.label()),
        _ => p.subject_key(),
    };
    rest.extend(
        rotate_all(station, audience_key, history)
            .into_iter()
            .take(1),
    );
    std::iter::once(lead)
        .chain(rotate_all(rest, HistoryPage::subject_key, history))
        .collect()
}

/// Words a viewer reads on the page: its header and each row's name and
/// figures.
pub(crate) fn words(page: &HistoryPage) -> u64 {
    let rows = |n: usize| 6 + 4 * n as u64;
    match &page.subject {
        HistorySubject::Vendors { rows: r, .. } => rows(r.len()) + 4,
        HistorySubject::Deadlines { rows: r, .. } => rows(r.len()),
        HistorySubject::Records { records, .. } => rows(2 * records.len()),
        HistorySubject::Chart { .. } => 20,
        HistorySubject::Station { held, .. } => rows(held.len()),
    }
}

impl Compiler<'_> {
    /// The history feature's pages; `None` when there are none to show.
    pub(crate) fn history(&self) -> Option<Vec<Draft>> {
        let drafts = self.history_drafts(self.live?);
        (!drafts.is_empty()).then_some(drafts)
    }

    /// The chosen period's drafts, credited to the catalog retrieval, or
    /// for the station record to the station alone. Empty without a
    /// history view whose credit resolves.
    fn history_drafts(&self, publication: &Publication) -> Vec<Draft> {
        let Some(view) = publication.views.history.as_ref().filter(|v| {
            v.credit_ids
                .iter()
                .any(|id| publication.credit(id).is_some())
        }) else {
            return Vec::new();
        };
        let Some(period) = choose_period(view, self.history) else {
            return Vec::new();
        };
        period_pages(view, period, self.history)
            .into_iter()
            .map(|page| {
                let mut evidence = vec![period_key(page.period), page.subject_key()];
                let credits = if let HistorySubject::Station { scope, .. } = &page.subject {
                    evidence.push(format!("history:station:{}", scope.label()));
                    Credits {
                        display: vec![self.station.name.clone()],
                        spoken: vec![self.station.name.clone()],
                        evidence,
                        expires: Some(publication.valid_until_unix),
                        ..Credits::default()
                    }
                } else {
                    let mut credits = Credits::default();
                    credits.add_ids(publication, &view.credit_ids, &evidence);
                    credits
                };
                Draft::sourced(HISTORY_TITLE, PageBody::History { page }, credits)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::publication::{
        ConditionHistory, DueHistory, KevHistory, KevRecord, Named, RecordUnit,
    };

    fn period(period: Period) -> PeriodHistory {
        PeriodHistory {
            period,
            from: "2026-11-10".into(),
            to: "2026-12-09".into(),
            prior_from: "2026-10-11".into(),
            prior_to: "2026-11-09".into(),
            kev: KevHistory {
                total: 48,
                prior_total: Some(34),
                vendors: vec![Named {
                    name: "Mitel".into(),
                    current: 5,
                    prior: Some(0),
                }],
                ransomware: 2,
            },
            due: DueHistory {
                total: 0,
                prior_total: Some(3),
                vendors: Vec::new(),
            },
            weekly: Vec::new(),
            conditions: ConditionHistory {
                recorded_days: 0,
                audiences: Vec::new(),
            },
        }
    }

    fn view() -> HistoryView {
        HistoryView {
            periods: Period::ALL.into_iter().map(period).collect(),
            records: vec![KevRecord {
                unit: RecordUnit::Week,
                records_from: "2021-11-08".into(),
                launch: "2021-11-03".into(),
                start: "2022-02-28".into(),
                count: 95,
            }],
            station_from: "2026-12-10".into(),
            catalog_total: 1821,
            credit_ids: vec!["kev".into()],
        }
    }

    /// Air `pages` at `unix` as the compiler's drafts record them.
    fn air(history: &mut AiredHistory, pages: &[HistoryPage], unix: i64) {
        for p in pages {
            history.record(&period_key(p.period), unix);
            history.record(&p.subject_key(), unix);
        }
    }

    #[test]
    fn the_period_rotates_least_recently_aired_in_week_month_quarter_year_order() {
        let view = view();
        let mut history = AiredHistory::default();
        let mut aired = Vec::new();
        for airing in 0..5 {
            let chosen = choose_period(&view, &history).unwrap();
            aired.push(chosen.period);
            let pages = period_pages(&view, chosen, &history);
            air(&mut history, &pages, 1000 * (airing + 1));
        }
        assert_eq!(
            aired,
            [
                Period::Week,
                Period::Month,
                Period::Quarter,
                Period::Year,
                Period::Week
            ]
        );
    }

    #[test]
    fn the_vendor_table_leads_and_a_subject_without_figures_is_left_out() {
        let view = view();
        let history = AiredHistory::default();
        let subjects = |p: Period| -> Vec<String> {
            let h = view.periods.iter().find(|h| h.period == p).unwrap();
            period_pages(&view, h, &history)
                .iter()
                .map(HistoryPage::subject_key)
                .collect()
        };
        // No deadline fell due: no deadlines page, never a page of zeros.
        // The week shows its record; the quarter has none, and no weekly
        // chart without its points.
        assert_eq!(
            subjects(Period::Week),
            [
                "history:week:vendors",
                "history:week:records",
                "history:week:station:Consumers"
            ]
        );
        assert_eq!(
            subjects(Period::Quarter),
            [
                "history:quarter:vendors",
                "history:quarter:station:Consumers"
            ]
        );
    }

    #[test]
    fn the_station_record_airs_one_audience_a_page_in_turn() {
        let view = view();
        let week = &view.periods[0];
        let mut history = AiredHistory::default();
        let mut seen = Vec::new();
        for airing in 0..Scope::ALL.len() {
            let pages = period_pages(&view, week, &history);
            let station: Vec<Scope> = pages
                .iter()
                .filter_map(|p| match &p.subject {
                    HistorySubject::Station { scope, .. } => Some(*scope),
                    _ => None,
                })
                .collect();
            assert_eq!(station.len(), 1);
            seen.push(station[0]);
            let key = format!("history:station:{}", station[0].label());
            history.record(&key, i64::try_from(airing).unwrap());
        }
        assert_eq!(seen, Scope::ALL);
    }
}
