//! The radar's measured signals (IODA): beside reported outages they share
//! the map; alone they never displace a provider's incidents.

pub mod common;

use common::*;
use station_contracts::scene::PageBody;

#[test]
fn measured_signals_join_reported_outages_but_do_not_replace_incidents() {
    let mut publication = publication(3);
    publication.views.outages[0].measured_by = Some("Example Measurement".into());
    let plan_mixed = plan(BLOCK, Some(&publication), NOW);
    let PageBody::Outages { items } = &scene(&plan_mixed, "radar").pages[0].body else {
        panic!("a reported outage airs the map")
    };
    assert_eq!(items.len(), 3);
    assert_eq!(items.iter().filter(|o| o.measured_by.is_some()).count(), 1);

    for outage in &mut publication.views.outages {
        outage.measured_by = Some("Example Measurement".into());
    }
    let plan_measured = plan(BLOCK, Some(&publication), NOW);
    assert_eq!(
        kind(&scene(&plan_measured, "radar").pages[0].body),
        "incidents"
    );
}
