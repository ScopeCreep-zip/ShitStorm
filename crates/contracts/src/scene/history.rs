//! A history page of the trends product: one subject of one period
//! (docs/08 "History pages"), in the 4000 Almanac grammar of a dated
//! header over named rows.

use serde::{Deserialize, Serialize};

use crate::publication::{ConditionTime, KevRecord, Named, Period, Scope, WeekPoint};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryPage {
    pub period: Period,
    /// First and last completed UTC day of the window (ISO dates).
    pub from: String,
    pub to: String,
    pub subject: HistorySubject,
}

impl HistoryPage {
    /// The canonical id rotation keys the subject on, within its period.
    #[must_use]
    pub fn subject_key(&self) -> String {
        let name = match &self.subject {
            HistorySubject::Vendors { .. } => "vendors".to_string(),
            HistorySubject::Deadlines { .. } => "deadlines".to_string(),
            HistorySubject::Records { .. } => "records".to_string(),
            HistorySubject::Chart { .. } => "chart".to_string(),
            HistorySubject::Station { scope, .. } => format!("station:{}", scope.label()),
        };
        format!("history:{}:{name}", self.period.noun())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HistorySubject {
    /// Catalog listings by vendor, this window and the prior one, with the
    /// ransomware-linked share as "k OF n".
    Vendors {
        total: u32,
        prior_total: Option<u32>,
        rows: Vec<Named>,
        ransomware: u32,
    },
    /// US agency due dates that fell in the window, by vendor.
    Deadlines {
        total: u32,
        prior_total: Option<u32>,
        rows: Vec<Named>,
    },
    /// Catalog records for the period's calendar units, then this window's
    /// total and its leading vendor.
    Records {
        records: Vec<KevRecord>,
        total: u32,
        leader: Option<Named>,
    },
    /// Listings per week (13 or 52 bars), with the window totals.
    Chart {
        points: Vec<WeekPoint>,
        total: u32,
        prior_total: Option<u32>,
        catalog_total: u32,
    },
    /// One audience's condition record kept by the station. `recorded_days`
    /// 0 is the "STATION RECORDS BEGIN" page.
    Station {
        scope: Scope,
        recorded_days: u32,
        window_days: u32,
        /// The first day of the station's record (ISO date).
        from: String,
        held: Vec<ConditionTime>,
    },
}
