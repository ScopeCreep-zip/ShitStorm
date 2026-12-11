//! The history view of the trends product (docs/08 "History pages"): the
//! past week, month, quarter and year as rolling windows of completed UTC
//! days, each beside a prior window of equal length, plus the catalog's
//! records and the station's own condition record.
//!
//! Every count names what it counts (a vendor, an audience, a calendar
//! unit). A figure the station does not hold is absent, never zero.

use serde::{Deserialize, Serialize};

use super::{CurrentCondition, Scope};

/// A history window: rolling, of completed UTC days. 91 and 364 days are
/// whole weeks, so the quarter and year charts have whole weekly bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Week,
    Month,
    Quarter,
    Year,
}

impl Period {
    /// Tie order of the least-recently-aired choice.
    pub const ALL: [Period; 4] = [Period::Week, Period::Month, Period::Quarter, Period::Year];

    #[must_use]
    pub fn days(self) -> i64 {
        match self {
            Period::Week => 7,
            Period::Month => 30,
            Period::Quarter => 91,
            Period::Year => 364,
        }
    }

    /// The page's context line, over the product title.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Period::Week => "Past Week",
            Period::Month => "Past Month",
            Period::Quarter => "Past Quarter",
            Period::Year => "Past Year",
        }
    }

    /// The period as narration names it ("the past month").
    #[must_use]
    pub fn noun(self) -> &'static str {
        match self {
            Period::Week => "week",
            Period::Month => "month",
            Period::Quarter => "quarter",
            Period::Year => "year",
        }
    }

    /// The calendar unit of the period's records page, if it has one: the
    /// quarter airs its weekly chart instead (docs/08 "History pages").
    #[must_use]
    pub fn records(self) -> &'static [RecordUnit] {
        match self {
            Period::Week => &[RecordUnit::Week],
            Period::Month => &[RecordUnit::Month],
            Period::Quarter => &[],
            Period::Year => &[RecordUnit::Week, RecordUnit::Year],
        }
    }

    /// Whether the period airs a weekly chart (13 or 52 bars).
    #[must_use]
    pub fn charted(self) -> bool {
        matches!(self, Period::Quarter | Period::Year)
    }
}

/// A named count in this window and the prior one. `prior` is `None` when
/// the prior window is not wholly covered: shown as N/A, never as zero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub name: String,
    pub current: u32,
    pub prior: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryView {
    pub periods: Vec<PeriodHistory>,
    pub records: Vec<KevRecord>,
    /// The first UTC day of the station's own record (ISO date). Nothing
    /// before it can be recorded, and nothing is reconstructed.
    pub station_from: String,
    /// Members of the complete catalog the windows were counted from.
    pub catalog_total: u32,
    /// The catalog retrieval every KEV figure is counted from.
    pub credit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeriodHistory {
    pub period: Period,
    /// First and last completed UTC day of the window (ISO dates).
    pub from: String,
    pub to: String,
    pub prior_from: String,
    pub prior_to: String,
    pub kev: KevHistory,
    pub due: DueHistory,
    /// Listings per week, oldest first, for a charted period; empty
    /// otherwise.
    #[serde(default)]
    pub weekly: Vec<WeekPoint>,
    pub conditions: ConditionHistory,
}

/// Catalog listings whose `dateAdded` falls in the window (M1, M2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KevHistory {
    pub total: u32,
    /// `None` when the catalog does not wholly cover the prior window.
    pub prior_total: Option<u32>,
    /// The leading vendors by count this window, ties by name.
    pub vendors: Vec<Named>,
    /// Of `total`, those today's catalog flags as used in ransomware
    /// campaigns: shown as "k OF n", never compared across windows.
    pub ransomware: u32,
}

/// Listings whose US agency due date falls in the window (M3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DueHistory {
    pub total: u32,
    pub prior_total: Option<u32>,
    pub vendors: Vec<Named>,
}

/// One bar of a weekly chart: the week's first day and its listings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeekPoint {
    pub at: String,
    pub value: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordUnit {
    /// ISO week, Monday first.
    Week,
    Month,
    Year,
}

impl RecordUnit {
    #[must_use]
    pub fn noun(self) -> &'static str {
        match self {
            RecordUnit::Week => "week",
            RecordUnit::Month => "month",
            RecordUnit::Year => "year",
        }
    }
}

/// The completed calendar unit with the most catalog listings since the
/// records start (M8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KevRecord {
    pub unit: RecordUnit,
    /// First day of the first whole unit after the catalog's launch batch.
    pub records_from: String,
    /// The day the catalog opened, whose launch batch records leave out.
    pub launch: String,
    /// First day of the record unit.
    pub start: String,
    pub count: u32,
}

/// The station's own current-condition record per audience (M6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionHistory {
    /// Completed days of the window the station has recorded.
    pub recorded_days: u32,
    pub audiences: Vec<AudienceRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudienceRecord {
    pub scope: Scope,
    /// Longest held first; only conditions held for some time.
    pub held: Vec<ConditionTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConditionTime {
    /// `None`: no valid publication held (the station down, paused or
    /// expired). Never merged into `Unknown`.
    pub condition: Option<CurrentCondition>,
    /// Tenths of a day (one tenth is 2.4 hours), rounded.
    pub tenths: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_round_trips_and_unknown_fields_are_refused() {
        let period = PeriodHistory {
            period: Period::Month,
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
                total: 6,
                prior_total: Some(18),
                vendors: Vec::new(),
            },
            weekly: Vec::new(),
            conditions: ConditionHistory {
                recorded_days: 0,
                audiences: Vec::new(),
            },
        };
        let text = serde_json::to_string(&period).unwrap();
        assert_eq!(
            serde_json::from_str::<PeriodHistory>(&text).unwrap(),
            period
        );
        let extra = text.replacen('{', "{\"normal\":3,", 1);
        assert!(serde_json::from_str::<PeriodHistory>(&extra).is_err());
    }

    #[test]
    fn quarter_and_year_are_whole_weeks() {
        assert_eq!(Period::Quarter.days() % 7, 0);
        assert_eq!(Period::Year.days() % 7, 0);
    }
}
