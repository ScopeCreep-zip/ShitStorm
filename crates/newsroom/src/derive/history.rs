//! The catalog's own dated history and the station's own record: the
//! 14-day trend chart, and the week, month, quarter and year windows of
//! the history pages (docs/08 "History pages").
//!
//! Windows are rolling, of completed UTC days, ending the day before the
//! catalog retrieval they are counted from, each beside a prior window of
//! equal length. Catalog counts come only from a fresh, complete catalog.
//! The station's record comes from its daily aggregates and is never
//! reconstructed for days it did not publish.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use station_contracts::observation::{Payload, RansomwareUse};
use station_contracts::publication::{
    AudienceRecord, ConditionHistory, ConditionTime, CurrentCondition, DueHistory, HistoryView,
    KevDay, KevHistory, KevRecord, KevTrend, Named, Period, PeriodHistory, RecordUnit, Scope,
    WeekPoint,
};

use super::{Deriver, KevState};
use crate::claims::{ClaimDraft, ClaimKind};
use crate::lineage::Lineage;
use crate::resolver::credit_for_source;
use crate::rules;
use crate::store::StationRecord;
use crate::timeutil::{DAY, day_of, format_day, month_start, parse_date, year_month};

/// Vendors a history table names under its total.
const VENDOR_ROWS: usize = 4;
/// The history figures' calculation version, carried in each claim.
const CALC_VERSION: u32 = 1;

/// A catalog listing as the history counts it, in UTC days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Listing<'s> {
    pub added: i64,
    pub due: Option<i64>,
    pub vendor: &'s str,
    pub ransomware: bool,
}

/// A window and its prior window, inclusive UTC days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    pub from: i64,
    pub to: i64,
    pub prior_from: i64,
    pub prior_to: i64,
}

/// The `period` ending the day before `today`, and the equal window before.
pub(crate) fn window(today: i64, period: Period) -> Window {
    let n = period.days();
    Window {
        from: today - n,
        to: today - 1,
        prior_from: today - 2 * n,
        prior_to: today - n - 1,
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The window total, the prior total when the catalog covers the prior
/// window wholly (it starts after the launch day), and the leading vendors
/// by count, ties by name. `day` picks the listing's date to count.
fn by_vendor(
    listings: &[Listing<'_>],
    day: impl Fn(&Listing<'_>) -> Option<i64>,
    w: Window,
    launch: i64,
) -> (u32, Option<u32>, Vec<Named>) {
    let covered = w.prior_from > launch;
    let mut rows: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    let (mut total, mut prior) = (0, 0);
    for l in listings {
        let Some(d) = day(l) else { continue };
        if (w.from..=w.to).contains(&d) {
            total += 1;
            rows.entry(l.vendor).or_default().0 += 1;
        } else if (w.prior_from..=w.prior_to).contains(&d) {
            prior += 1;
            rows.entry(l.vendor).or_default().1 += 1;
        }
    }
    let mut named: Vec<Named> = rows
        .into_iter()
        .filter(|(_, (current, _))| *current > 0)
        .map(|(name, (current, before))| Named {
            name: name.to_string(),
            current,
            prior: covered.then_some(before),
        })
        .collect();
    // Stable: names stay in order inside a count.
    named.sort_by_key(|n| std::cmp::Reverse(n.current));
    named.truncate(VENDOR_ROWS);
    (total, covered.then_some(prior), named)
}

/// Listings per week of a charted window, oldest first.
fn weekly(added: &[i64], w: Window) -> Vec<WeekPoint> {
    (w.from..=w.to)
        .step_by(7)
        .map(|start| WeekPoint {
            at: format_day(start),
            value: Some(in_range(added, start, start + 7)),
        })
        .collect()
}

/// Listings added in `[from, until)`; `added` is sorted.
fn in_range(added: &[i64], from: i64, until: i64) -> u32 {
    count(added.partition_point(|d| *d < until) - added.partition_point(|d| *d < from))
}

/// The first day of the unit after the one holding `day`.
fn next_unit(unit: RecordUnit, day: i64) -> Option<i64> {
    match unit {
        // 1 Jan 1970 was a Thursday: day + 3 counts from a Monday.
        RecordUnit::Week => Some(day + 7 - (day + 3).rem_euclid(7)),
        RecordUnit::Month => {
            let (y, m) = year_month(day)?;
            if m == 12 {
                month_start(y + 1, 1)
            } else {
                month_start(y, m + 1)
            }
        }
        RecordUnit::Year => month_start(year_month(day)?.0 + 1, 1),
    }
}

/// The completed unit with the most listings since the first whole unit
/// after the launch batch; ties go to the earliest. `None` before a unit
/// completes.
pub(crate) fn record(
    added: &[i64],
    launch: i64,
    today: i64,
    unit: RecordUnit,
) -> Option<KevRecord> {
    let records_from = next_unit(unit, launch)?;
    let mut best: Option<(i64, u32)> = None;
    let mut start = records_from;
    while let Some(end) = next_unit(unit, start).filter(|end| *end <= today) {
        let n = in_range(added, start, end);
        if best.is_none_or(|(_, top)| n > top) {
            best = Some((start, n));
        }
        start = end;
    }
    let (start, count) = best?;
    Some(KevRecord {
        unit,
        records_from: format_day(records_from),
        launch: format_day(launch),
        start: format_day(start),
        count,
    })
}

/// Each audience's held conditions over the window's recorded days.
pub(crate) fn conditions(record: &StationRecord, w: Window) -> ConditionHistory {
    let days: Vec<_> = record.days.range(w.from..=w.to).map(|(_, v)| v).collect();
    let mut audiences = Vec::new();
    for scope in Scope::ALL {
        let mut by: Vec<(Option<CurrentCondition>, i64)> = Vec::new();
        for (s, c, seconds) in days.iter().copied().flatten() {
            if *s != scope {
                continue;
            }
            match by.iter_mut().find(|(k, _)| k == c) {
                Some(entry) => entry.1 += seconds,
                None => by.push((*c, *seconds)),
            }
        }
        by.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
        let held: Vec<ConditionTime> = by
            .into_iter()
            .filter_map(|(condition, seconds)| {
                let tenths = u32::try_from((seconds * 10 + DAY / 2) / DAY).ok()?;
                (tenths > 0).then_some(ConditionTime { condition, tenths })
            })
            .collect();
        if !held.is_empty() {
            audiences.push(AudienceRecord { scope, held });
        }
    }
    ConditionHistory {
        recorded_days: count(days.len()),
        audiences,
    }
}

impl<'a> Deriver<'a> {
    pub(super) fn kev_trend(&mut self, kev: &KevState<'a>) -> Option<KevTrend> {
        let source_id = kev.source_id.as_deref()?;
        if !kev.fresh || !kev.complete || kev.members.is_empty() {
            return None;
        }
        let today = day_of(self.as_of);
        let first = today - rules::KEV_TREND_DAYS;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The KEV trend has a fixed window of 14 days"
        )]
        let mut counts = [0u32; rules::KEV_TREND_DAYS as usize];
        let mut counted = BTreeSet::new();
        for o in kev.members.values() {
            if let Payload::Kev(k) = &o.obs.payload
                && let Some(d) = parse_date(&k.date_added)
                && d >= first
                && d < today
            {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "The date is inside the 14-day trend window, so the offset is in 0 through 13"
                )]
                let index = (d - first) as usize;
                counts[index] += 1;
                self.evidence.insert(o.id);
                counted.insert(o.public_evidence_id());
            }
        }
        // The catalog as retrieved is the measurement; credit its issuer.
        let credit = credit_for_source(self.cfg, source_id, kev.snapshot_unix)?;
        let credit_evidence = counted
            .first()
            .map_or_default(|e: &String| BTreeMap::from([(credit.id.clone(), e.clone())]));
        let credit_ids = self.keep(vec![credit]);
        // The additions counted are the evidence; a window without
        // additions rests on the catalog retrieval alone (the credit).
        self.lineage.insert(
            "kev_trend".into(),
            Lineage {
                evidence_ids: counted,
                evidence_unix: kev.snapshot_unix,
                expires_unix: None,
                origins: 1,
                authoritative: self.cfg.authority_rank("known_exploitation", source_id)
                    != usize::MAX,
                credit_evidence,
            },
        );
        let half = counts.len() / 2;
        // A day's count is complete once a complete catalog was retrieved
        // after the day ended.
        let snapshot = kev.snapshot_unix.unwrap_or(i64::MIN);
        Some(KevTrend {
            days: (first..today)
                .zip(counts)
                .map(|(day, additions)| KevDay {
                    date: format_day(day),
                    additions,
                    complete: snapshot >= (day + 1) * DAY,
                })
                .collect(),
            previous_7_days: counts[..half].iter().sum(),
            last_7_days: counts[half..].iter().sum(),
            catalog_total: u32::try_from(kev.members.len()).unwrap_or(u32::MAX),
            credit_ids,
        })
    }

    /// The history view, under the same conditions as the trend chart: a
    /// fresh, complete catalog. Windows end the day before the retrieval.
    pub(super) fn history(
        &mut self,
        kev: &KevState<'a>,
        station: &StationRecord,
    ) -> Option<HistoryView> {
        let source_id = kev.source_id.as_deref()?;
        if !kev.fresh || !kev.complete || kev.members.is_empty() {
            return None;
        }
        let today = day_of(kev.snapshot_unix?);
        let mut listings = Vec::new();
        let mut held = Vec::new();
        for o in kev.members.values() {
            if let Payload::Kev(k) = &o.obs.payload
                && let Some(added) = parse_date(&k.date_added)
            {
                listings.push(Listing {
                    added,
                    due: k.due_date.as_deref().and_then(parse_date),
                    vendor: k.vendor.as_str(),
                    ransomware: k.ransomware_use == RansomwareUse::Known,
                });
                held.push((added, *o));
            }
        }
        let mut added: Vec<i64> = listings.iter().map(|l| l.added).collect();
        added.sort_unstable();
        let launch = *added.first()?;
        let credit = credit_for_source(self.cfg, source_id, kev.snapshot_unix)?;
        let (display, credit_id) = (credit.display_name.clone(), credit.id.clone());
        let credit_ids = self.keep(vec![credit]);
        let mut periods = Vec::new();
        for period in Period::ALL {
            let w = window(today, period);
            if w.from <= launch {
                continue;
            }
            let (total, prior_total, vendors) = by_vendor(&listings, |l| Some(l.added), w, launch);
            let (due_total, due_prior, due_vendors) = by_vendor(&listings, |l| l.due, w, launch);
            let ransomware = count(
                listings
                    .iter()
                    .filter(|l| l.ransomware && (w.from..=w.to).contains(&l.added))
                    .count(),
            );
            let history = PeriodHistory {
                period,
                from: format_day(w.from),
                to: format_day(w.to),
                prior_from: format_day(w.prior_from),
                prior_to: format_day(w.prior_to),
                kev: KevHistory {
                    total,
                    prior_total,
                    vendors,
                    ransomware,
                },
                due: DueHistory {
                    total: due_total,
                    prior_total: due_prior,
                    vendors: due_vendors,
                },
                weekly: if period.charted() {
                    weekly(&added, w)
                } else {
                    Vec::new()
                },
                conditions: conditions(station, w),
            };
            let counted: BTreeSet<String> = held
                .iter()
                .filter(|(d, _)| (w.from..=w.to).contains(d))
                .map(|(_, o)| {
                    self.evidence.insert(o.id);
                    o.public_evidence_id()
                })
                .collect();
            self.history_claim(&history, &display, (&credit_id, &credit_ids), counted, kev);
            periods.push(history);
        }
        let records = [RecordUnit::Week, RecordUnit::Month, RecordUnit::Year]
            .into_iter()
            .filter_map(|unit| record(&added, launch, today, unit))
            .collect();
        Some(HistoryView {
            periods,
            records,
            station_from: format_day(station.first_day.unwrap_or_else(|| day_of(self.as_of))),
            catalog_total: count(listings.len()),
            credit_ids,
        })
    }

    /// The period's claim (02:167 for derived metrics: calculation version,
    /// denominator, units, window and input evidence), with its lineage.
    fn history_claim(
        &mut self,
        h: &PeriodHistory,
        display: &str,
        (credit_id, credit_ids): (&str, &[String]),
        counted: BTreeSet<String>,
        kev: &KevState<'_>,
    ) {
        let key = format!("history:{}", h.period.noun());
        let prior = h
            .kev
            .prior_total
            .map_or_else(|| "not covered".to_string(), |n| n.to_string());
        let text = format!(
            "Known Exploited Vulnerabilities catalog listings from {display}: {} added from {} to {}, against {prior} in the {} days before; {} of the {} flagged as used in ransomware campaigns in today's catalog.",
            h.kev.total,
            h.from,
            h.to,
            h.period.days(),
            h.kev.ransomware,
            h.kev.total,
        );
        let value = json!({
            "calc_version": CALC_VERSION, "unit": "listings",
            "denominator": "catalog listings by dateAdded",
            "window": [h.from, h.to], "prior_window": [h.prior_from, h.prior_to],
            "kev": h.kev, "due": h.due, "weekly": h.weekly,
            "station_conditions": h.conditions,
        });
        let credit_evidence = counted
            .first()
            .map_or_default(|e| BTreeMap::from([(credit_id.to_string(), e.clone())]));
        let source = kev.source_id.as_deref().unwrap_or_default();
        self.lineage.insert(
            key.clone(),
            Lineage {
                evidence_ids: counted,
                evidence_unix: kev.snapshot_unix,
                expires_unix: None,
                origins: 1,
                authoritative: self.cfg.authority_rank("known_exploitation", source) != usize::MAX,
                credit_evidence,
            },
        );
        self.drafts.push(ClaimDraft {
            key: key.clone(),
            lineage_key: key,
            predicate: "kev_listings_history",
            text,
            value,
            credit_ids: credit_ids.to_vec(),
            kind: ClaimKind::Derived,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 Dec 2026, 3 Nov 2021 (a Wednesday) and 8 Nov 2021 (the Monday after).
    const TODAY: i64 = 20_797;
    const LAUNCH: i64 = 18_934;

    fn day(iso: &str) -> i64 {
        parse_date(iso).unwrap()
    }

    #[test]
    fn windows_are_completed_days_beside_an_equal_prior_window() {
        let w = window(TODAY, Period::Month);
        assert_eq!(format_day(w.to), "2026-12-09");
        assert_eq!(format_day(w.from), "2026-11-10");
        assert_eq!(format_day(w.prior_to), "2026-11-09");
        assert_eq!(format_day(w.prior_from), "2026-10-11");
        for period in Period::ALL {
            let w = window(TODAY, period);
            assert_eq!(w.to - w.from + 1, period.days());
            assert_eq!(w.prior_to - w.prior_from + 1, period.days());
            assert_eq!(w.prior_to + 1, w.from);
        }
        let year = window(TODAY, Period::Year);
        assert_eq!(weekly(&[], year).len(), 52);
        assert_eq!(weekly(&[], window(TODAY, Period::Quarter)).len(), 13);
    }

    #[test]
    fn vendors_rank_by_count_then_name_and_the_prior_window_is_counted_apart() {
        let l = |added: &str, vendor| Listing {
            added: day(added),
            due: None,
            vendor,
            ransomware: false,
        };
        let listings = [
            l("2026-12-09", "Mitel"),
            l("2026-12-08", "Mitel"),
            l("2026-12-07", "Cisco"),
            l("2026-12-03", "Apple"),
            l("2026-12-02", "Cisco"),
            // Today is not a completed day; the prior week counts apart.
            l("2026-12-10", "Mitel"),
            l("2026-12-01", "Apple"),
            l("2026-11-26", "Apple"),
        ];
        let (total, prior, rows) = by_vendor(
            &listings,
            |l| Some(l.added),
            window(TODAY, Period::Week),
            LAUNCH,
        );
        assert_eq!((total, prior), (4, Some(3)));
        let shown: Vec<(&str, u32, Option<u32>)> = rows
            .iter()
            .map(|n| (n.name.as_str(), n.current, n.prior))
            .collect();
        assert_eq!(
            shown,
            [
                ("Mitel", 2, Some(0)),
                ("Apple", 1, Some(2)),
                ("Cisco", 1, Some(1))
            ]
        );
    }

    #[test]
    fn a_prior_window_reaching_the_launch_batch_is_not_compared() {
        let launch = TODAY - 400;
        let l = Listing {
            added: launch,
            due: None,
            vendor: "Microsoft",
            ransomware: false,
        };
        let (_, prior, _) = by_vendor(&[l], |l| Some(l.added), window(TODAY, Period::Year), launch);
        assert_eq!(prior, None);
    }

    #[test]
    fn records_start_after_the_launch_batch_and_count_completed_units_only() {
        let mut added = vec![LAUNCH; 287];
        // 95 in the week of 28 Feb 2022, 3 in the week of 7 Mar 2022.
        added.extend(std::iter::repeat_n(day("2022-03-02"), 95));
        added.extend(std::iter::repeat_n(day("2022-03-08"), 3));
        // This week is not complete: 200 listings since Monday 7 Dec 2026
        // do not make a record.
        added.extend(std::iter::repeat_n(day("2026-12-08"), 200));
        added.sort_unstable();
        let week = record(&added, LAUNCH, TODAY, RecordUnit::Week).unwrap();
        assert_eq!(week.records_from, "2021-11-08");
        assert_eq!((week.start.as_str(), week.count), ("2022-02-28", 95));
        let month = record(&added, LAUNCH, TODAY, RecordUnit::Month).unwrap();
        assert_eq!(month.records_from, "2021-12-01");
        assert_eq!((month.start.as_str(), month.count), ("2022-03-01", 98));
        let year = record(&added, LAUNCH, TODAY, RecordUnit::Year).unwrap();
        assert_eq!((year.start.as_str(), year.count), ("2022-01-01", 98));
        // No year has completed a month after launch.
        assert_eq!(record(&added, LAUNCH, LAUNCH + 40, RecordUnit::Year), None);
    }

    #[test]
    fn station_time_counts_only_recorded_days_and_keeps_not_published_apart() {
        let mut record = StationRecord::default();
        let consumer = |c, s| (Scope::Consumer, c, s);
        record.days.insert(
            TODAY - 1,
            vec![
                consumer(Some(CurrentCondition::NoNewReports), 20 * 3600),
                consumer(None, 4 * 3600),
            ],
        );
        let week = conditions(&record, window(TODAY, Period::Week));
        assert_eq!(week.recorded_days, 1);
        let held = &week.audiences[0].held;
        assert_eq!(
            held,
            &[
                ConditionTime {
                    condition: Some(CurrentCondition::NoNewReports),
                    tenths: 8
                },
                ConditionTime {
                    condition: None,
                    tenths: 2
                },
            ]
        );
        // Nothing recorded yet: no audience, no zero rows.
        let empty = conditions(&StationRecord::default(), window(TODAY, Period::Week));
        assert_eq!(empty.recorded_days, 0);
        assert_eq!(empty.audiences.len(), 0);
    }
}
