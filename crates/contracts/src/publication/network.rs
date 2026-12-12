//! Where a measured network outage is: the countries its measurer relates
//! the network to (IODA's entity relations; docs/08 "Network outages
//! placed by country"). A network related to exactly one country is
//! placed there; one related to several, or to none, has no one place.

use serde::{Deserialize, Serialize};

use super::OutageItem;

/// A country by ISO 3166-1 alpha-2 code, with the name its source gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkCountry {
    pub code: String,
    pub name: String,
}

impl OutageItem {
    /// The one country a network outage's network is related to; `None`
    /// for any other outage and for a network related to several
    /// countries or to none.
    #[must_use]
    pub fn network_country(&self) -> Option<&NetworkCountry> {
        if self.entity_type != "network" {
            return None;
        }
        match self.countries.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    /// A network's registry handle, as IODA names it inside the
    /// parentheses ("Tunisie-Telecom" of "AS327934 (Tunisie-Telecom)"),
    /// else the whole name.
    #[must_use]
    pub fn network_handle(&self) -> &str {
        self.entity_name
            .split_once(" (")
            .and_then(|(_, rest)| rest.strip_suffix(')'))
            .filter(|h| !h.trim().is_empty())
            .unwrap_or(&self.entity_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(countries: &[(&str, &str)]) -> OutageItem {
        OutageItem {
            event_id: "asn:327934".into(),
            entity_type: "network".into(),
            entity_code: "AS327934".into(),
            entity_name: "AS327934 (Tunisie-Telecom)".into(),
            scope: None,
            cause: None,
            ongoing: true,
            started_unix: None,
            ended_unix: None,
            credit_ids: vec!["ioda_asn@1".into()],
            overflow_credit_ids: Vec::new(),
            coverage: None,
            units: None,
            measured_by: Some("IODA".into()),
            window_start_unix: None,
            window_end_unix: None,
            countries: countries
                .iter()
                .map(|(code, name)| NetworkCountry {
                    code: (*code).into(),
                    name: (*name).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn only_a_network_related_to_one_country_has_a_place() {
        let one = network(&[("TN", "Tunisia")]);
        assert_eq!(one.network_country().map(|c| c.code.as_str()), Some("TN"));
        assert_eq!(one.network_handle(), "Tunisie-Telecom");
        assert_eq!(
            network(&[("IT", "Italy"), ("BE", "Belgium")]).network_country(),
            None
        );
        assert_eq!(network(&[]).network_country(), None);
        let mut country = network(&[("TN", "Tunisia")]);
        country.entity_type = "country".into();
        assert_eq!(country.network_country(), None);
    }
}
