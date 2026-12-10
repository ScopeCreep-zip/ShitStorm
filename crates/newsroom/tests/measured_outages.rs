//! Measured signals from a connectivity-impact source (IODA): one country
//! per record, placed on the map as a country, and never an audience's
//! evidence on their own.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::{CurrentCondition, Scope};
use station_newsroom::timeutil::{MINUTE, format_rfc3339};

fn summary(code: &str, name: &str, received: i64) -> Observation {
    outage("ioda", code, name, received)
}

fn outage(source: &str, code: &str, name: &str, received: i64) -> Observation {
    let mut o = obs(
        source,
        &format!("country:{code}"),
        received,
        Payload::Outage(Outage {
            incident_id: format!("country:{code}"),
            provider: source.into(),
            title: name.into(),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec![code.into()],
            observed_impact: Some("IODA overall score 16810.1; 1 outage event".into()),
            cause: None,
            url: None,
            update_at: format_rfc3339(received - MINUTE),
        }),
    );
    o.observed_at = Some(format_rfc3339(received - MINUTE));
    seal(o)
}

#[test]
fn an_ioda_country_summary_is_a_country_outage_credited_to_ioda() {
    let cfg = config(&["ioda"]);
    let t = now();
    let d = derive_from(&cfg, &[summary("BW", "Botswana", t - 2 * MINUTE)], t);
    let [item] = d.views.outages.as_slice() else {
        panic!("{:?}", d.views.outages)
    };
    assert_eq!(
        (item.entity_type.as_str(), item.entity_code.as_str()),
        ("country", "BW")
    );
    assert_eq!(item.entity_name, "Botswana");
    // No start is stated, and an unknown state is not an end.
    assert_eq!((item.started_unix, item.ended_unix), (None, None));
    assert!(item.ongoing);
    let credit = d
        .credits
        .iter()
        .find(|c| item.credit_ids.contains(&c.id))
        .unwrap();
    assert_eq!(credit.display_name, "IODA");
    assert_eq!(item.measured_by.as_deref(), Some("IODA"));
}

#[test]
fn a_measured_signal_alone_raises_no_audience() {
    let cfg = config(&["ioda"]);
    let t = now();
    let d = derive_from(&cfg, &[summary("BW", "Botswana", t - 2 * MINUTE)], t);
    for scope in [
        Scope::InternetInfrastructure,
        Scope::Consumer,
        Scope::Enterprise,
    ] {
        let row = assessment(&d, scope);
        assert_eq!(row.current_event_count, 0, "{scope:?}");
        assert_ne!(
            row.current,
            CurrentCondition::LocalizedIncident,
            "{scope:?}"
        );
    }
}

#[test]
fn a_reported_outage_counts_and_the_measured_one_beside_it_does_not() {
    let cfg = config(&["ioda", "radar"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            summary("BW", "Botswana", t - 2 * MINUTE),
            outage("radar", "BW", "Botswana", t - 2 * MINUTE),
        ],
        t,
    );
    assert_eq!(d.views.outages.len(), 2);
    let measured: Vec<_> = d
        .views
        .outages
        .iter()
        .map(|o| o.measured_by.is_some())
        .collect();
    assert_eq!(measured.iter().filter(|m| **m).count(), 1);
    let row = assessment(&d, Scope::InternetInfrastructure);
    assert_eq!(
        (row.current, row.current_event_count),
        (CurrentCondition::LocalizedIncident, 1)
    );
}

#[test]
fn only_a_two_letter_code_is_taken_for_a_country() {
    let cfg = config(&["ioda"]);
    let t = now();
    let d = derive_from(&cfg, &[summary("DE-BY", "Bavaria", t - 2 * MINUTE)], t);
    assert_eq!(d.views.outages[0].entity_type, "region");
}
