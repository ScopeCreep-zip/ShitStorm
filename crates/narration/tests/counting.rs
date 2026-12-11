//! Words that count say the count the evidence gives: one provider incident
//! counted by two audiences is "an isolated disruption", two incidents are
//! "scattered disruptions", and two outlets "are reporting". A forecast page
//! leading its scene opens with its own introduction.

pub mod common;

use common::*;
use station_contracts::publication::*;
use station_contracts::scene::*;

/// The board with enterprise and internet infrastructure each counting one
/// localized incident, credited to `enterprise` and `internet`, the first
/// of each list behind the current condition.
fn board(enterprise: &[&str], internet: &[&str]) -> Vec<String> {
    let localized = |scope, credits: &[&str]| ScopeAssessment {
        current_credit_ids: ids(&credits[..1]),
        ..row(
            scope,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::Unknown,
            credits,
        )
    };
    let rows = vec![
        localized(Scope::Enterprise, enterprise),
        localized(Scope::InternetInfrastructure, internet),
    ];
    let e = env();
    let scenes = vec![scene(
        "conditions",
        0,
        60,
        PageBody::Conditions { rows },
        &["status", "kev", "radar"],
    )];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

#[test]
fn one_incident_counted_by_two_audiences_is_an_isolated_disruption() {
    // The audit's case: one minor Cloudflare incident under two scopes,
    // one of them also carrying a catalog credit for its outlook.
    // The page opens with every source; the condition names only the
    // provider behind it, never the outlook's catalog.
    let text = board(&["status", "kev"], &["status"]);
    assert_eq!(
        text[1],
        "PacketWeather's forecast draws on Example Cloud and CISA."
    );
    assert_eq!(
        text[2],
        "Right now, reports from Example Cloud point to an isolated disruption for enterprise organizations and internet infrastructure."
    );
}

#[test]
fn two_incidents_are_scattered_disruptions() {
    let text = board(&["status"], &["radar"]);
    assert!(
        text[2].starts_with(
            "Right now, reports from Example Cloud and Cloudflare Radar point to scattered disruptions for enterprise organizations and internet infrastructure"
        ),
        "{text:?}"
    );
}

#[test]
fn the_news_verb_agrees_with_the_number_of_outlets() {
    let story = |credits: &[&str]| PageBody::News {
        items: vec![NewsItem {
            display: None,
            kicker: None,
            product: None,
            story_id: "s".into(),
            title: "Example headline".into(),
            cve_ids: vec!["CVE-2026-131530".into()],
            published_unix: None,
            credit_ids: ids(credits),
            overflow_credit_ids: vec![],
            unconfirmed: None,
        }],
    };
    let said = |credits: &[&str]| {
        let e = env();
        let scenes = vec![scene("news", 0, 60, story(credits), &["wire", "daily"])];
        captions(&run(&e, scenes))
    };
    assert!(
        said(&["wire", "daily"]).contains(
            &"Example Wire and Example Daily are reporting on CVE-2026-131530.".to_string()
        ),
        "{:?}",
        said(&["wire", "daily"])
    );
    assert!(
        said(&["wire"]).contains(&"Example Wire is reporting on CVE-2026-131530.".to_string()),
        "{:?}",
        said(&["wire"])
    );
}

#[test]
fn a_leading_forecast_page_has_its_own_introduction() {
    let e = env();
    let local = PageBody::LocalForecast {
        forecast: LocalForecast {
            periods: vec![ForecastPeriod {
                label: "Tonight".into(),
                lines: vec![ForecastLine {
                    text: "A cyber watch for enterprise organizations.".into(),
                    credit_ids: ids(&["kev"]),
                    evidence_ids: vec![],
                    display: None,
                }],
            }],
            alert: None,
        },
    };
    let rows = vec![row(
        Scope::Enterprise,
        CurrentCondition::Unknown,
        ThreatOutlook::Watch,
        &["kev"],
    )];
    let conditions = multi_page(
        "conditions",
        60,
        vec![(local, &["kev"]), (PageBody::Conditions { rows }, &["kev"])],
    );
    let text = captions(&run(&e, vec![conditions]));
    assert_eq!(text[0], "Here is your local forecast.", "{text:?}");
    assert!(
        !text.contains(&"Now, your current cyber conditions.".to_string()),
        "one introduction per scene: {text:?}"
    );

    let extended = PageBody::ExtendedForecast {
        forecast: ExtendedForecast { panels: vec![] },
    };
    let patch = PageBody::Patches { items: vec![] };
    let s = multi_page("patch", 40, vec![(extended, &["kev"]), (patch, &["kev"])]);
    let text = captions(&run(&e, vec![s]));
    assert_eq!(text[0], "Now, the extended forecast.", "{text:?}");
}
