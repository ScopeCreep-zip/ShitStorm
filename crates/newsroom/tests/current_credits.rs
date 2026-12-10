//! `current_credit_ids`: the credits behind a scope's current condition
//! alone, so narration counts events by what they rest on rather than by
//! the audiences they touch.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::{CurrentCondition, Scope, ThreatOutlook};
use station_newsroom::timeutil::{DAY, MINUTE};

#[test]
fn the_current_condition_names_its_provider_and_not_the_outlook_source() {
    let cfg = config(&["cloudflare_status", "kev"]);
    let t = now();
    let d = derive_from(
        &cfg,
        &[
            incident(
                "cloudflare_status",
                "xgmf2gi54roi",
                IncidentState::Identified,
                t - MINUTE,
            ),
            kev("CVE-2026-145693", t - 3 * DAY, t - MINUTE, None),
        ],
        t,
    );
    let row = assessment(&d, Scope::Enterprise);
    assert_eq!(
        (row.current, row.outlook),
        (CurrentCondition::LocalizedIncident, ThreatOutlook::Watch)
    );
    let source = |id: &String| {
        d.credits
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.source_id.clone())
            .unwrap()
    };
    let current: Vec<String> = row.current_credit_ids.iter().map(source).collect();
    assert_eq!(current, ["cloudflare_status"]);
    let all: Vec<String> = row.credit_ids.iter().map(source).collect();
    assert!(all.contains(&"kev".to_string()), "{all:?}");

    // The same incident under internet infrastructure rests on the same credit.
    let infra = assessment(&d, Scope::InternetInfrastructure);
    assert_eq!(infra.current_credit_ids, row.current_credit_ids);
}
