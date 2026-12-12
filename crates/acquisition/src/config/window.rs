//! A source's query window (registry `time_window`).

use serde::Deserialize;
use time::OffsetDateTime;

use crate::timeutil::rfc3339;

/// A query window ending at the poll, appended to `url` on each poll:
/// either `<start_param>=<now - seconds>&<end_param>=<now>` in Unix seconds
/// (IODA), or `<range_param>=<start>..<end>` in RFC 3339 UTC, the date-range
/// syntax of GitHub's REST search filters (`modified`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum TimeWindow {
    Unix {
        seconds: u64,
        start_param: String,
        end_param: String,
    },
    Range {
        seconds: u64,
        range_param: String,
    },
}

impl TimeWindow {
    pub(super) fn seconds(&self) -> u64 {
        match self {
            TimeWindow::Unix { seconds, .. } | TimeWindow::Range { seconds, .. } => *seconds,
        }
    }

    /// The query naming the window that ends at `now`.
    pub(super) fn query(&self, now: OffsetDateTime) -> String {
        // `validate` holds `seconds` to at most a week.
        let start = now.saturating_sub(time::Duration::seconds(self.seconds().cast_signed()));
        match self {
            TimeWindow::Unix {
                start_param,
                end_param,
                ..
            } => format!(
                "{start_param}={}&{end_param}={}",
                start.unix_timestamp(),
                now.unix_timestamp()
            ),
            TimeWindow::Range { range_param, .. } => {
                format!("{range_param}={}..{}", rfc3339(start), rfc3339(now))
            }
        }
    }
}
