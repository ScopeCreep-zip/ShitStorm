//! The forecast pages and the forecast-voice ticker: every weather word
//! matches its typed level, every fact is credited, and the future holds
//! only what is scheduled.

pub mod common;

use common::*;
use station_contracts::scene::{ForecastLine, LocalForecast};
use station_products::time::Zone;
use station_products::{extended_forecast, local_forecast};

fn utc() -> Zone {
    Zone::named("UTC").unwrap()
}

/// The synthetic publication with KEV deadlines today (2099-01-02) and
/// tomorrow, and none the day after.
fn with_deadlines() -> Publication {
    let mut p = publication(3);
    for (item, date) in p
        .views
        .patches
        .iter_mut()
        .zip(["2099-01-02", "2099-01-03", "2099-01-03"])
    {
        item.deadline = Some(date.into());
        item.credit_ids = ids("kev");
    }
    p
}

fn lines(forecast: &LocalForecast) -> Vec<&ForecastLine> {
    forecast.periods.iter().flat_map(|p| &p.lines).collect()
}

#[test]
fn the_local_forecast_runs_now_tonight_tomorrow_and_credits_every_fact() {
    let forecast = local_forecast(&with_deadlines(), NOW, &utc());
    let labels: Vec<&str> = forecast.periods.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["This afternoon", "Tonight", "Tomorrow"]);
    let tonight = &forecast.periods[1].lines;
    // Shown and said bare: the credits band and the narration's closing
    // sentence name the source.
    assert_eq!(
        tonight[0].text,
        "A US federal patch deadline for Example Corp Router 0."
    );
    assert_eq!(tonight[0].credit_ids, ids("kev"));
    assert_eq!(
        forecast.periods[2].lines[0].text,
        "A US federal patch deadline for Example Corp Router 1 and Example Corp Router 2."
    );
    for line in lines(&forecast) {
        let unknown = line.text.starts_with("Visibility poor");
        assert_eq!(line.credit_ids.is_empty(), unknown, "{}", line.text);
        if unknown {
            assert!(line.text.contains("not enough current observations"));
        }
        for word in ["storm", "severe", "warning", "clear", "safe"] {
            assert!(!line.text.to_lowercase().contains(word), "{}", line.text);
        }
    }
    let now: Vec<&str> = forecast.periods[0]
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect();
    // The watch is the banner's, not a body line.
    assert!(
        forecast.alert.as_ref().is_some_and(|a| a.text.starts_with(
            "Looking ahead, a cyber watch for consumers and critical infrastructure, until "
        )),
        "{:?}",
        forecast.alert
    );
    assert!(!now.iter().any(|l| l.contains("cyber watch")), "{now:?}");
    // A comparison carries both counts (02 "report counts").
    assert!(
        now.contains(
            &"An unsettled week: 28 flaws joined the known exploited list, up from 12 the week before."
        ),
        "{now:?}"
    );
    let trend = forecast.periods[0]
        .lines
        .iter()
        .find(|l| l.text.starts_with("An unsettled week"))
        .and_then(|l| l.display.as_deref());
    assert_eq!(
        trend,
        Some("28 FLAWS LISTED AS\nEXPLOITED...THIS WEEK, 12 LAST\nWEEK")
    );
}

#[test]
fn a_period_with_nothing_scheduled_is_left_out() {
    let mut p = publication(3);
    for item in &mut p.views.patches {
        item.deadline = None;
    }
    let forecast = local_forecast(&p, NOW, &utc());
    let labels: Vec<&str> = forecast.periods.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["This afternoon"]);
}

#[test]
fn a_storm_needs_the_severe_level_and_is_always_scoped() {
    let mut p = publication(1);
    p.views.conditions[1].current = CurrentCondition::SevereObserved;
    let forecast = local_forecast(&p, NOW, &utc());
    let storm: Vec<&str> = lines(&forecast)
        .into_iter()
        .map(|l| l.text.as_str())
        .filter(|t| t.contains("storm"))
        .collect();
    assert_eq!(
        storm,
        ["Right now, a storm of severe disruption over enterprise organizations."]
    );
}

#[test]
fn the_chance_of_exploitation_compares_one_epss_model_and_credits_epss_only() {
    let mut p = publication(3);
    for (card, (version, probability)) in p.views.vulnerabilities.iter_mut().zip([
        ("v2025.01.01", 0.9),
        ("v2026.06.15", 0.3412),
        ("v2026.06.15", 0.2),
    ]) {
        card.epss_model_version = Some(version.into());
        card.epss_probability = Some(probability);
    }
    // Catalogued CVEs are known exploited: no probability is stated.
    let chances = |p: &Publication| {
        let forecast = local_forecast(p, NOW, &utc());
        lines(&forecast)
            .iter()
            .filter(|l| l.text.contains("chance"))
            .count()
    };
    assert_eq!(chances(&p), 0);
    for card in &mut p.views.vulnerabilities {
        card.kev_date_added = None;
    }
    let forecast = local_forecast(&p, NOW, &utc());
    let chance: Vec<&ForecastLine> = lines(&forecast)
        .into_iter()
        .filter(|l| l.text.contains("chance"))
        .collect();
    assert_eq!(chance.len(), 1);
    assert_eq!(
        chance[0].text,
        "FIRST estimates a 34 percent chance of exploitation activity for Example Corp Gateway 1 in the next 30 days."
    );
    assert_eq!(chance[0].credit_ids, ids("epss"));
}

#[test]
fn the_extended_forecast_shows_scheduled_days_and_unknown_skies_otherwise() {
    let forecast = extended_forecast(&with_deadlines(), NOW, &utc());
    let days: Vec<(&str, &str)> = forecast
        .panels
        .iter()
        .map(|p| (p.day_label.as_str(), p.condition.as_str()))
        .collect();
    // Today has a watch on the board, whose evidence holds into Saturday;
    // Saturday's two deadlines are figures only; by Sunday nothing holds,
    // which is unknown, not calm.
    assert_eq!(
        days,
        [
            ("FRI", "WATCH"),
            ("SAT", "WATCH"),
            ("SUN", "VISIBILITY POOR")
        ]
    );
    // A deadline day is marked without names or a count: the patch
    // outlook names every product (docs/08 "Names, not counts").
    assert_eq!(forecast.panels[1].figures, ["US deadlines"]);
    assert_eq!(forecast.panels[1].credit_ids, ids("kev"));
    assert_eq!(forecast.panels[1].sky_icon, "sky.watch");
    assert_eq!(forecast.panels[2].figures, ["No deadlines set"]);
    assert_eq!(forecast.panels[2].fallback_icon, "mosaic.unknown");
    assert_eq!(
        forecast.panels[2].credit_ids,
        [] as [std::string::String; 0]
    );
    assert_eq!(forecast.panels[0].figures, ["US deadlines"]);
    for panel in &forecast.panels {
        for line in panel.figures.iter().chain(&panel.audience) {
            assert_eq!(station_contracts::on_air::refusal(line), None, "{line}");
        }
    }
}

#[test]
fn patch_tuesday_is_the_second_tuesday() {
    // 2099-01-12 is a Monday; the 13th is the month's second Tuesday.
    let monday = NOW + 10 * 86_400;
    let forecast = extended_forecast(&publication(0), monday, &utc());
    assert_eq!(forecast.panels[1].day_label, "TUE");
    assert!(
        forecast.panels[1]
            .figures
            .contains(&"Patch Tuesday".to_string())
    );
    assert!(
        !forecast.panels[2]
            .figures
            .contains(&"Patch Tuesday".to_string())
    );
    let local = local_forecast(&publication(0), monday, &utc());
    let tomorrow = local
        .periods
        .iter()
        .find(|p| p.label == "Tomorrow")
        .unwrap();
    assert_eq!(
        tomorrow.lines[0].text,
        "Patch Tuesday, the scheduled monthly vendor update day."
    );
}

#[test]
fn the_ticker_speaks_in_the_forecast_voice_with_its_sources() {
    let p = publication(2);
    let plan = plan(BLOCK, Some(&p), NOW);
    assert!(
        plan.ticker
            .iter()
            .any(|e| e
                == "Looking ahead, a cyber watch for consumers and critical infrastructure. - Example KEV"),
        "{:?}",
        plan.ticker
    );
    assert!(plan.ticker.iter().any(|e| e
        == "An exploitation watch for Example Corp Gateway 0: CVE-2099-1000 listed as known exploited on 1 Jan. - Example KEV"));
    assert!(plan.ticker.iter().any(|e| e
        == "An isolated disruption at Example Cloud 0: Synthetic elevated error rates - Example Cloud Status"));
}

/// `publication(3)` with the audiences at `at` unknown for `reason`, with
/// no credits behind them.
fn with_unknown(at: &[(usize, Option<UnknownReason>)]) -> Publication {
    let mut p = publication(3);
    for (i, reason) in at {
        let row = &mut p.views.conditions[*i];
        row.current = CurrentCondition::Unknown;
        row.outlook = ThreatOutlook::Unknown;
        row.unknown_reason = *reason;
        row.credit_ids.clear();
    }
    p
}

#[test]
fn an_unknown_audience_is_shown_with_its_reason() {
    let p = with_unknown(&[
        (0, Some(UnknownReason::Stale)),
        (2, None),
        (3, Some(UnknownReason::IncidentUnconfirmed)),
        (5, Some(UnknownReason::Stale)),
    ]);
    let forecast = local_forecast(&p, NOW, &utc());
    let unknown: Vec<(&str, usize)> = forecast.periods[0]
        .lines
        .iter()
        .filter(|l| l.text.starts_with("Visibility poor"))
        .map(|l| (l.text.as_str(), l.credit_ids.len()))
        .collect();
    assert_eq!(
        unknown,
        [
            (
                "Visibility poor for critical infrastructure: a provider incident is open with no recent update.",
                0
            ),
            (
                "Visibility poor for consumers and emerging technology: the latest readings are out of date.",
                0
            ),
            (
                "Visibility poor for developers: not enough current observations.",
                0
            ),
        ]
    );

    // The ticker carries the stated reasons, in the station's name; an
    // audience with no reason is left to the page.
    let plan = plan(BLOCK, Some(&p), NOW);
    let station = "Visibility poor for consumers and emerging technology: the latest readings are out of date. - ";
    assert!(
        plan.ticker
            .iter()
            .any(|e| e.starts_with(station) && !e.ends_with(" - ")),
        "{:?}",
        plan.ticker
    );
    assert!(
        !plan
            .ticker
            .iter()
            .any(|e| e.contains("not enough current observations"))
    );
}

#[test]
fn an_unknown_today_shows_its_reason_on_the_extended_forecast() {
    let all = |reason| (0..6).map(|i| (i, reason)).collect::<Vec<_>>();
    let mut at = all(Some(UnknownReason::Stale));
    at[4].1 = Some(UnknownReason::Conflict);
    let today = &extended_forecast(&with_unknown(&at), NOW, &utc()).panels[0];
    assert_eq!(today.condition, "VISIBILITY POOR");
    assert_eq!(
        today.figures[0], "Sources disagree",
        "the most specific reason leads"
    );

    let today = &extended_forecast(&with_unknown(&all(None)), NOW, &utc()).panels[0];
    assert_eq!(today.condition, "VISIBILITY POOR");
    let reasons = [
        "No coverage",
        "Readings out of date",
        "Sources disagree",
        "Incident unconfirmed",
    ];
    assert!(
        !today.figures.iter().any(|f| reasons.contains(&f.as_str())),
        "no reason is stated: {:?}",
        today.figures
    );
}

/// The audiences on the conditions board's pages, and each page's credits.
fn board(
    p: &Publication,
) -> (
    Vec<(Scope, Option<UnknownReason>)>,
    Vec<Vec<String>>,
    String,
) {
    let plan = plan(BLOCK, Some(p), NOW);
    let scene = scene(&plan, "conditions");
    assert!(scene.fallback.is_none(), "the board airs, not its fallback");
    let mut rows = Vec::new();
    let mut credits = Vec::new();
    for page in &scene.pages {
        if let PageBody::Conditions { rows: on } = &page.body {
            rows.extend(on.iter().map(|r| (r.scope, r.unknown_reason)));
            credits.push(page.credits.clone());
        }
    }
    (rows, credits, plan.station_name.clone())
}

#[test]
fn uncredited_unknown_audiences_air_on_the_board_with_their_reasons() {
    // Two covered audiences go unknown with nothing to credit, beside the
    // stale and uncovered ones: every audience is still on the board.
    let p = with_unknown(&[
        (1, Some(UnknownReason::Conflict)),
        (3, Some(UnknownReason::Stale)),
        (4, Some(UnknownReason::IncidentUnconfirmed)),
        (5, Some(UnknownReason::NoCoverage)),
    ]);
    let (rows, credits, station) = board(&p);
    assert_eq!(rows.len(), 6, "{rows:?}");
    assert!(rows.contains(&(Scope::Enterprise, Some(UnknownReason::Conflict))));
    assert!(rows.contains(&(
        Scope::InternetInfrastructure,
        Some(UnknownReason::IncidentUnconfirmed)
    )));
    // A page with a sourced row names its sources; a page of uncovered
    // audiences is the station's own statement.
    assert!(
        credits
            .iter()
            .any(|c| c.contains(&"Example KEV".to_string()))
    );
    assert!(credits.iter().all(|c| !c.is_empty()));
    for c in credits
        .iter()
        .filter(|c| !c.contains(&"Example KEV".to_string()))
    {
        assert_eq!(c, std::slice::from_ref(&station));
    }

    // Nothing observed anywhere: source health, not a board of unknowns.
    let all: Vec<_> = (0..6)
        .map(|i| (i, Some(UnknownReason::NoCoverage)))
        .collect();
    let plan = plan(BLOCK, Some(&with_unknown(&all)), NOW);
    assert_eq!(
        scene(&plan, "conditions").fallback,
        Some(Fallback::SourceStatus)
    );
}

/// `publication(1)` with enterprise and internet infrastructure each
/// counting one localized incident, credited to `enterprise` and
/// `internet` (the first resting the current condition), and every other
/// audience calm.
fn localized(enterprise: &[&str], internet: &[&str]) -> Publication {
    let mut p = publication(1);
    for row in &mut p.views.conditions {
        let credits: Option<&[&str]> = match row.scope {
            Scope::Enterprise => Some(enterprise),
            Scope::InternetInfrastructure => Some(internet),
            _ => None,
        };
        row.outlook = ThreatOutlook::Unknown;
        if let Some(credits) = credits {
            row.current = CurrentCondition::LocalizedIncident;
            row.current_event_count = 1;
            row.credit_ids = credits.iter().map(|c| (*c).to_string()).collect();
            row.current_credit_ids = vec![credits[0].to_string()];
        } else {
            row.current = CurrentCondition::NoNewReports;
        }
    }
    p
}

#[test]
fn one_incident_under_two_audiences_is_isolated_on_the_forecast_and_the_ticker() {
    // The audit's case: one minor provider incident counted under two
    // scopes was "scattered disruptions" beside the radar's "an isolated
    // disruption".
    let p = localized(&["status", "kev"], &["status"]);
    let forecast = local_forecast(&p, NOW, &utc());
    let first = &forecast.periods[0].lines[0].text;
    assert_eq!(
        first,
        "Right now, an isolated disruption for enterprise organizations and internet infrastructure."
    );
    let plan = plan(BLOCK, Some(&p), NOW);
    assert!(
        plan.ticker.iter().any(|e| e.starts_with(
            "Right now, an isolated disruption for enterprise organizations and internet infrastructure."
        )),
        "{:?}",
        plan.ticker
    );
    assert!(
        plan.ticker.iter().all(|e| !e.contains("cattered")),
        "{:?}",
        plan.ticker
    );
    // Two events behind the two audiences are scattered.
    let p = localized(&["status"], &["outages"]);
    let forecast = local_forecast(&p, NOW, &utc());
    assert!(
        forecast.periods[0].lines[0]
            .text
            .starts_with("Right now, scattered disruptions for enterprise organizations and internet infrastructure"),
        "{:?}",
        forecast.periods[0].lines
    );
}

/// The R08 banner, the screen forms and the R03 audience come from the
/// typed levels; a provider incident stating no outage is its report.
#[test]
fn the_forecast_pages_carry_their_typed_screen_forms() {
    let mut p = publication(3);
    let forecast = local_forecast(&p, NOW, &utc());
    // The banner states the event, who and until when, in R08's inner
    // field, and its line leaves the body.
    let alert = forecast.alert.clone().expect("a dated watch has a banner");
    assert_eq!(
        alert.outlook,
        station_contracts::publication::ThreatOutlook::Watch
    );
    assert_eq!(
        alert.scopes,
        [Scope::Consumer, Scope::CriticalInfrastructure]
    );
    let banner: Vec<&str> = alert.display.lines().collect();
    assert!(
        banner.len() <= 3 && banner.iter().all(|l| l.chars().count() <= 28),
        "{banner:?}"
    );
    assert!(
        alert
            .display
            .replace('\n', " ")
            .starts_with("CYBER WATCH FOR CONSUMERS AND CRITICAL INFRASTRUCTURE UNTIL "),
        "{banner:?}"
    );
    assert!(
        alert.text.starts_with(
            "Looking ahead, a cyber watch for consumers and critical infrastructure, until "
        ),
        "{}",
        alert.text
    );
    assert_eq!(
        alert.credit_ids,
        ids("kev"),
        "the watch credits its catalog"
    );
    let watch_line = |f: &station_contracts::scene::LocalForecast| {
        lines(f)
            .into_iter()
            .find(|l| l.text.starts_with("Looking ahead, a cyber watch"))
            .cloned()
    };
    assert_eq!(watch_line(&forecast), None, "the banner is not repeated");
    // Without an expiry for every audience under it, no banner: the watch
    // stays a body line.
    let mut undated = p.clone();
    undated.views.conditions[0].outlook_valid_until_unix = None;
    let forecast = local_forecast(&undated, NOW, &utc());
    assert_eq!(forecast.alert, None);
    let watch = watch_line(&forecast).expect("the watch stays in the body");
    assert_eq!(
        watch.display.as_deref(),
        Some("CYBER WATCH...CONSUMERS,\nCRITICAL INFRASTRUCTURE")
    );
    let extended = extended_forecast(&p, NOW, &utc());
    assert_eq!(
        extended.panels[0].audience.as_deref(),
        Some("consumers, critical infra")
    );
    assert_eq!(extended.panels[2].audience, None);

    // Degraded performance only: the provider's report, not a disruption.
    // Its title follows a colon, so its own capital reads as a quotation
    // ("Npm reports Delays in package publish" aired on 11 December 2026).
    for item in &mut p.views.incidents {
        item.component_states.clear();
    }
    let forecast = local_forecast(&p, NOW, &utc());
    assert!(
        lines(&forecast)
            .iter()
            .any(|l| l.text
                == "A status update from Example Cloud 0: Synthetic elevated error rates."),
        "{:?}",
        lines(&forecast)
    );
    assert!(
        lines(&forecast)
            .iter()
            .all(|l| !l.text.contains("disruption at"))
    );
}
