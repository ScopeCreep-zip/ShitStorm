//! What a measured outage (a connectivity-impact source, IODA) may carry
//! onto the air: its window, never its figures, and for a network the
//! countries IODA relates it to.

use std::collections::BTreeMap;

use station_contracts::observation::Outage;
use station_contracts::publication::{NetworkCountry, OutageItem};

use super::Snapshot;
use crate::rules;
use crate::store::{NetworkAnswer, StoredObservation};
use crate::timeutil::parse_rfc3339;
use crate::util::sanitize;

impl Snapshot {
    /// Attach IODA's answers on the countries each network is related to
    /// (docs/08 "Network outages placed by country"); answers received
    /// after `as_of` are dropped.
    #[must_use]
    pub fn with_networks(mut self, answers: BTreeMap<String, NetworkAnswer>) -> Self {
        let as_of = self.as_of;
        self.networks = answers
            .into_iter()
            .filter(|(_, a)| a.received_unix <= as_of)
            .map(|(asn, a)| (asn, a.countries))
            .collect();
        self
    }
}

/// Each network outage carries the countries IODA relates its network to,
/// as answered; a network with no answer held carries none, which is
/// unknown, never a place.
pub(super) fn place_networks(
    rows: &mut [(OutageItem, &StoredObservation)],
    networks: &BTreeMap<String, Vec<NetworkCountry>>,
) {
    for (item, _) in rows {
        if item.entity_type != "network" {
            continue;
        }
        if let Some(countries) = item
            .entity_code
            .strip_prefix("AS")
            .and_then(|asn| networks.get(asn))
        {
            item.countries.clone_from(countries);
        }
    }
}

/// A reported outage's stated impact. A measured source's figures (IODA's
/// unbounded scores, its datasource medians and window) are telemetry, not
/// a scope a viewer can read: left out, never aired (docs/08 "Corrections
/// cover aired claims").
pub(super) fn reported_scope(x: &Outage, measured: bool) -> Option<String> {
    x.observed_impact
        .as_deref()
        .filter(|_| !measured)
        .map(|s| sanitize(s, rules::MAX_TEXT_CHARS))
        .filter(|s| !s.is_empty())
}

/// The window a measured summary covers, from the statement its adapter
/// writes last ("…; window 2026-12-10T18:30:59Z to 2026-12-10T19:30:59Z",
/// `station-parsers` `ioda`). `None` when the statement has no such part
/// or either end is not a time: unknown stays unknown.
pub(super) fn window(x: &Outage) -> Option<(i64, i64)> {
    let impact = x.observed_impact.as_deref()?;
    let last = impact.rsplit("; ").next()?;
    let (from, until) = last.strip_prefix("window ")?.split_once(" to ")?;
    let (from, until) = (parse_rfc3339(from)?, parse_rfc3339(until)?);
    (from < until).then_some((from, until))
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::observation::IncidentState;

    fn ioda(impact: &str) -> Outage {
        Outage {
            incident_id: "country:TN".into(),
            provider: "IODA".into(),
            title: "Tunisia".into(),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec!["TN".into()],
            observed_impact: Some(impact.into()),
            cause: None,
            url: None,
            update_at: "2026-12-10T19:30:59Z".into(),
        }
    }

    #[test]
    fn the_window_is_read_from_the_statement_and_the_figures_never_are() {
        // As stored on 10 December 2026 (live revision 2034).
        let x = ioda(
            "IODA overall score 766646669.8234426; bgp.median 8938.83693924948; \
             ping-slash24.median 85765.81886813247; 2 outage events; \
             window 2026-12-10T18:30:59Z to 2026-12-10T19:30:59Z",
        );
        assert_eq!(window(&x), Some((1_796_927_459, 1_796_931_059)));
        assert_eq!(reported_scope(&x, true), None);
        assert_eq!(window(&ioda("IODA overall score 1; 1 outage event")), None);
        assert_eq!(window(&ioda("window soon to later")), None);
    }
}
