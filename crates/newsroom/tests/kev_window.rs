//! KEV evidence holds while the catalog was fetched within its
//! evidence-rules window (24 hours, `fresh_hours` for `kev`): the hazard,
//! the federal deadline and CISA's recommendation all rest on it (docs/08
//! "KEV hazard window").

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::publication::{ActionUrgency, Scope, ThreatOutlook};
use station_newsroom::timeutil::{DAY, HOUR};

#[test]
fn kev_evidence_holds_for_a_day_after_the_last_catalog_contact() {
    let cfg = config(&["kev"]);
    let t = now();
    let at = |received| {
        derive_from(
            &cfg,
            &[kev("CVE-2026-2000", t - 2 * DAY, received, None)],
            t,
        )
    };

    let held = at(t - 23 * HOUR);
    let ent = assessment(&held, Scope::Enterprise);
    assert_eq!(ent.outlook, ThreatOutlook::Watch);
    assert_eq!(ent.action_urgency, ActionUrgency::Recommended);
    let patch = &held.views.patches[0];
    assert!(patch.recommendation.is_some() && patch.organization_recommendation.is_some());

    let lapsed = at(t - 25 * HOUR);
    let ent = assessment(&lapsed, Scope::Enterprise);
    assert_eq!(ent.outlook, ThreatOutlook::Unknown);
    assert_eq!(ent.action_urgency, ActionUrgency::Unknown);
    assert!(
        lapsed.views.patches.is_empty(),
        "no deadline from a lapsed catalog"
    );
}
