//! The station's daily aggregates (docs/08 "History pages"): per completed
//! UTC day, how long each audience's published current condition held,
//! and how long no valid publication held at all. Written once, after the
//! day ends, from the retained publications; kept `daily_aggregates_target`
//! days, so the record outlives the 90-day publication ledger.

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use station_contracts::publication::{CurrentCondition, Scope};

use super::Store;
use crate::error::Result;
use crate::timeutil::{DAY, day_of, format_day, parse_date};

const METRIC: &str = "station_condition";
/// Bumped when the day's computation changes; rows keep the version they
/// were computed with.
const CALC_VERSION: i64 = 1;
const NOT_PUBLISHED: &str = "not_published";

/// Seconds an audience held a condition on one day; `None` is time with no
/// valid publication.
pub type Held = (Scope, Option<CurrentCondition>, i64);

/// The station's own condition record as the aggregates hold it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StationRecord {
    /// The first UTC day the station published, from the aggregates or the
    /// retained publications; `None` before the first publication.
    pub first_day: Option<i64>,
    /// Completed days recorded, each with its held times.
    pub days: BTreeMap<i64, Vec<Held>>,
}

/// One publication's hold on the conditions: from its creation until the
/// next revision or its own expiry, whichever is first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub from: i64,
    pub until: i64,
    pub conditions: Vec<(Scope, CurrentCondition)>,
}

#[derive(Deserialize)]
struct Body {
    views: BodyViews,
}

#[derive(Deserialize)]
struct BodyViews {
    conditions: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    scope: Scope,
    current: CurrentCondition,
}

fn snake<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Held times of every audience on `day`. An audience a publication omits
/// is unknown for that publication (`UnknownReason::NoCoverage`); time no
/// publication covers is not published.
#[must_use]
pub fn station_day(day: i64, holds: &[Hold]) -> Vec<Held> {
    let (start, end) = (day * DAY, (day + 1) * DAY);
    let mut out = Vec::new();
    for scope in Scope::ALL {
        let mut by: Vec<(Option<CurrentCondition>, i64)> = Vec::new();
        let mut add = |c: Option<CurrentCondition>, s: i64| {
            if s <= 0 {
                return;
            }
            match by.iter_mut().find(|(k, _)| *k == c) {
                Some(entry) => entry.1 += s,
                None => by.push((c, s)),
            }
        };
        let mut covered = 0;
        for hold in holds {
            let s = hold.until.min(end) - hold.from.max(start);
            if s <= 0 {
                continue;
            }
            let current = hold
                .conditions
                .iter()
                .find(|(k, _)| *k == scope)
                .map_or(CurrentCondition::Unknown, |(_, c)| *c);
            add(Some(current), s);
            covered += s;
        }
        add(None, DAY - covered);
        out.extend(by.into_iter().map(|(c, s)| (scope, c, s)));
    }
    out
}

impl Store {
    /// Every publication's hold, oldest first, from `created_unix` until
    /// the next revision or its own `valid_until_unix`.
    fn holds(&self, before: i64) -> Result<Vec<(i64, i64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT revision, created_unix, valid_until_unix FROM publications
             WHERE created_unix < ?1 ORDER BY created_unix, revision",
        )?;
        let rows: Vec<(i64, i64, i64)> = stmt
            .query_map([before], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows
            .iter()
            .enumerate()
            .map(|(i, &(revision, created, valid))| {
                let next = rows.get(i + 1).map_or(valid, |n| n.1);
                (revision, created, valid.min(next))
            })
            .collect())
    }

    fn conditions(&self, revision: i64) -> Result<Vec<(Scope, CurrentCondition)>> {
        let body: String = self.conn.query_row(
            "SELECT body FROM publications WHERE revision = ?1",
            [revision],
            |r| r.get(0),
        )?;
        let body: Body = serde_json::from_str(&body)?;
        Ok(body
            .views
            .conditions
            .into_iter()
            .map(|r| (r.scope, r.current))
            .collect())
    }

    /// Write the station rows of every completed day not yet written, from
    /// the first publication's day (or the day after the newest written)
    /// up to the day before `as_of`. Returns how many days were written.
    pub fn write_station_days(&mut self, as_of: i64) -> Result<usize> {
        let today = day_of(as_of);
        let newest: Option<String> = self
            .conn
            .query_row(
                "SELECT max(day) FROM daily_aggregates WHERE metric = ?1",
                [METRIC],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let first_publication: Option<i64> =
            self.conn
                .query_row("SELECT min(created_unix) FROM publications", [], |r| {
                    r.get(0)
                })?;
        let start = match newest.as_deref().and_then(parse_date) {
            Some(day) => day + 1,
            None => match first_publication {
                Some(unix) => day_of(unix),
                None => return Ok(0),
            },
        };
        if start >= today {
            return Ok(0);
        }
        let spans = self.holds(today * DAY)?;
        let mut written = 0;
        for day in start..today {
            let mut holds = Vec::new();
            for &(revision, from, until) in &spans {
                if from < (day + 1) * DAY && until > day * DAY {
                    holds.push(Hold {
                        from,
                        until,
                        conditions: self.conditions(revision)?,
                    });
                }
            }
            let rows = station_day(day, &holds);
            let tx = self.conn.transaction()?;
            for (scope, condition, seconds) in rows {
                let held = condition.map_or_else(|| NOT_PUBLISHED.to_string(), |c| snake(&c));
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "seconds in a day are below 2^17, exact in f64"
                )]
                let hours = seconds as f64 / 3600.0;
                tx.execute(
                    "INSERT OR IGNORE INTO daily_aggregates
                     (day, metric, subject, value, unit, complete, origin, source_id,
                      computed_unix, calc_version)
                     VALUES (?1, ?2, ?3, ?4, 'hours', 1, 'station', NULL, ?5, ?6)",
                    params![
                        format_day(day),
                        METRIC,
                        format!("{}/{held}", snake(&scope)),
                        hours,
                        as_of,
                        CALC_VERSION
                    ],
                )?;
            }
            tx.commit()?;
            written += 1;
        }
        Ok(written)
    }

    /// The station record: every station row, and the first day the station
    /// published.
    pub fn load_station_record(&self) -> Result<StationRecord> {
        let mut record = StationRecord::default();
        let mut stmt = self.conn.prepare(
            "SELECT day, subject, value FROM daily_aggregates
             WHERE metric = ?1 ORDER BY day, subject",
        )?;
        let rows = stmt.query_map([METRIC], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?;
        for row in rows {
            let (day, subject, hours) = row?;
            let parsed =
                parse_date(&day)
                    .zip(subject.split_once('/'))
                    .and_then(|(day, (scope, held))| {
                        let scope: Scope = serde_json::from_value(scope.into()).ok()?;
                        let condition = match held {
                            NOT_PUBLISHED => None,
                            c => Some(serde_json::from_value(c.into()).ok()?),
                        };
                        Some((day, scope, condition))
                    });
            let Some((day, scope, condition)) = parsed else {
                eprintln!("history: unreadable station aggregate {day} {subject}; left out");
                continue;
            };
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a day's hours are at most 24, so the seconds fit easily"
            )]
            let seconds = (hours * 3600.0).round() as i64;
            record
                .days
                .entry(day)
                .or_default()
                .push((scope, condition, seconds));
        }
        let first_publication: Option<i64> =
            self.conn
                .query_row("SELECT min(created_unix) FROM publications", [], |r| {
                    r.get(0)
                })?;
        let first_aggregate = record.days.keys().next().copied();
        record.first_day = match (first_aggregate, first_publication.map(day_of)) {
            (Some(a), Some(p)) => Some(a.min(p)),
            (a, p) => a.or(p),
        };
        Ok(record)
    }

    /// Delete aggregates for days more than `days` before `as_of`.
    pub fn prune_aggregates(&mut self, as_of: i64, days: i64) -> Result<usize> {
        let cutoff = format_day(day_of(as_of) - days);
        Ok(self
            .conn
            .execute("DELETE FROM daily_aggregates WHERE day < ?1", [cutoff])?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY0: i64 = 20_797; // 10 Dec 2026

    fn hours(held: &[Held], scope: Scope, c: Option<CurrentCondition>) -> i64 {
        held.iter()
            .filter(|(s, k, _)| *s == scope && *k == c)
            .map(|h| h.2)
            .sum::<i64>()
            / 3600
    }

    #[test]
    fn a_hold_stops_at_its_expiry_and_the_gap_is_not_published() {
        let start = DAY0 * DAY;
        let holds = [
            Hold {
                from: start + 6 * 3600,
                until: start + 12 * 3600,
                conditions: vec![(Scope::Consumer, CurrentCondition::NoNewReports)],
            },
            Hold {
                from: start + 14 * 3600,
                until: start + 30 * 3600,
                conditions: vec![(Scope::Consumer, CurrentCondition::LocalizedIncident)],
            },
        ];
        let held = station_day(DAY0, &holds);
        let c = Scope::Consumer;
        assert_eq!(hours(&held, c, Some(CurrentCondition::NoNewReports)), 6);
        // Clipped at the day's end.
        assert_eq!(
            hours(&held, c, Some(CurrentCondition::LocalizedIncident)),
            10
        );
        // 0-6 and 12-14: never merged into unknown.
        assert_eq!(hours(&held, c, None), 8);
        assert_eq!(hours(&held, c, Some(CurrentCondition::Unknown)), 0);
        // An audience the publications omit was unknown while they held.
        let e = Scope::Enterprise;
        assert_eq!(hours(&held, e, Some(CurrentCondition::Unknown)), 16);
        assert_eq!(hours(&held, e, None), 8);
    }
}
