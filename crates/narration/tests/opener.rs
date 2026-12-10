//! The forecast opener: a conditions, Local Forecast or briefing page
//! opens with the station's forecast and the sources behind it (docs/08
//! "Credits per output").

pub mod common;

use common::*;
use station_contracts::scene::*;

fn one_page(product: &str, seconds: u64, body: PageBody, cr: &[&str]) -> Vec<String> {
    let e = env();
    let scenes = vec![scene(product, 0, seconds, body, cr)];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

#[test]
fn a_local_forecast_opens_with_its_sources_and_is_said_as_shown() {
    let line = |text: &str, credit: &[&str]| ForecastLine {
        text: text.into(),
        credit_ids: ids(credit),
        evidence_ids: vec![],
        display: None,
    };
    let page = |lines| LocalForecast {
        periods: vec![ForecastPeriod {
            label: "Tonight".into(),
            lines,
        }],
        alert: None,
    };
    let forecast = page(vec![
        line("A cyber watch for enterprise organizations.", &["kev"]),
        line(
            "Scattered disruptions for internet infrastructure.",
            &["radar", "kev"],
        ),
        line("Visibility poor for developers: sources disagree.", &[]),
    ]);
    let text = one_page(
        "conditions",
        60,
        PageBody::LocalForecast { forecast },
        &["kev", "radar"],
    );
    assert_eq!(
        text,
        [
            "Here is your local forecast.",
            "PacketWeather's forecast, based on observations from CISA and Cloudflare Radar.",
            "A cyber watch for enterprise organizations.",
            "Scattered disruptions for internet infrastructure.",
            "Visibility poor for developers: sources disagree.",
        ]
    );

    // Nothing on the page rests on a source: no opener.
    let forecast = page(vec![line(
        "Visibility poor for developers: sources disagree.",
        &[],
    )]);
    let text = one_page("conditions", 60, PageBody::LocalForecast { forecast }, &[]);
    assert!(
        text.iter().all(|t| !t.contains("based on observations")),
        "{text:?}"
    );
}
