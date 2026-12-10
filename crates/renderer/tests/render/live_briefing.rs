//! Security on the 8s compiled from a publication captured on air
//! (`fixtures/live-briefing.json`, revision 514 of 10 December 2026,
//! trimmed to the records the briefing reads). Its soonest deadline is a
//! CISA catalog entry whose required action is too long for a screen; the
//! patch page draws the fix and its deadline and leaves the action to the
//! narration (docs/08 C12 "Page budgets").

use super::common::{assert_only_forecast_waits_and_rotations, root};
use station_contracts::Design;
use station_contracts::publication::{Publication, Scope, ScopeAssessment};
use station_contracts::scene::{BlockPlan, PageBody};
use station_playout::compile_block;
use station_products::{Station, compile, local_forecast};
use station_renderer::Layout;
use std::fs;

/// The block that aired the briefing with the fallback, 08:50 UTC.
const BLOCK: u64 = 2_994_821;

fn live_plan() -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let text = fs::read_to_string(root().join("crates/renderer/tests/fixtures/live-briefing.json"))
        .unwrap();
    let publication: Publication = serde_json::from_str(&text).unwrap();
    let rundown = compile_block(&design, BLOCK);
    let mut layout = Layout::new(root()).unwrap();
    compile(
        &design,
        &station,
        &rundown,
        Some(&publication),
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    )
}

#[test]
fn a_deadline_with_a_long_action_airs_as_the_fix_never_as_source_status() {
    let plan = live_plan();
    assert!(
        !plan
            .rejected
            .iter()
            .any(|r| r.product_id == "briefing" && r.title == "Defensive action"),
        "{:?}",
        plan.rejected
    );
    let briefing = plan
        .scenes
        .iter()
        .find(|s| s.product_id == "briefing")
        .unwrap();
    // Conditions are observed, so no part may say there is no current data.
    assert!(
        !briefing
            .pages
            .iter()
            .any(|p| matches!(p.body, PageBody::SourceStatus { .. })),
        "{:?}",
        briefing.pages.iter().map(|p| &p.title).collect::<Vec<_>>()
    );
    assert_eq!(briefing.fallback, None);
    let defensive = briefing
        .pages
        .iter()
        .find(|p| p.title == "Defensive action")
        .expect("the defensive-action part airs");
    assert!(
        matches!(&defensive.body, PageBody::Patches { items } if items.iter().any(|i| i.deadline.is_some())),
        "{:?}",
        defensive.body
    );
}

#[test]
fn the_live_local_forecast_names_every_audience_and_says_when() {
    let plan = live_plan();
    let lines: Vec<String> = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter_map(|p| match &p.body {
            PageBody::LocalForecast { forecast } => Some(forecast),
            _ => None,
        })
        .flat_map(|f| f.periods.iter().flat_map(|p| &p.lines))
        .map(|l| l.text.clone())
        .collect();
    assert!(
        lines.contains(&"Right now, calm for consumers, enterprise organizations, developers and internet infrastructure, with no new reports in monitored sources.".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(
            &"Looking ahead, a cyber watch for enterprise organizations and internet infrastructure."
                .to_string()
        ),
        "{lines:?}"
    );
    assert!(
        lines.iter().all(|l| !l.contains("other audience")),
        "{lines:?}"
    );
}

#[test]
fn the_conditions_slot_airs_the_whole_board_and_forecast_lines_in_the_time_left() {
    let plan = live_plan();
    let conditions = plan
        .scenes
        .iter()
        .find(|s| s.product_id == "conditions")
        .unwrap();
    // The board takes its time first: every audience airs, on at most two
    // pages when none stands out (docs/08 "Conditions board").
    let boards: Vec<&Vec<ScopeAssessment>> = conditions
        .pages
        .iter()
        .filter_map(|p| match &p.body {
            PageBody::Conditions { rows } => Some(rows),
            _ => None,
        })
        .collect();
    assert!(boards.len() <= 2, "{boards:?}");
    for scope in Scope::ALL {
        assert!(
            boards
                .iter()
                .any(|rows| rows.iter().any(|r| r.scope == scope)),
            "{scope:?} is off the board"
        );
    }
    // Forecast lines take only what the board leaves, ahead of it; each
    // one without time is refused by name, never dropped.
    let first_board = conditions
        .pages
        .iter()
        .position(|p| matches!(p.body, PageBody::Conditions { .. }))
        .unwrap();
    assert!(
        conditions.pages[..first_board]
            .iter()
            .all(|p| matches!(p.body, PageBody::LocalForecast { .. }))
    );
    assert_only_forecast_waits_and_rotations(&plan);
}

#[test]
fn every_live_forecast_line_airs_or_is_refused_by_name() {
    let plan = live_plan();
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let text = fs::read_to_string(root().join("crates/renderer/tests/fixtures/live-briefing.json"))
        .unwrap();
    let publication: Publication = serde_json::from_str(&text).unwrap();
    let aired: Vec<&str> = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter_map(|p| match &p.body {
            PageBody::LocalForecast { forecast } => Some(forecast),
            _ => None,
        })
        .flat_map(|f| f.periods.iter().flat_map(|p| &p.lines))
        .map(|l| l.text.as_str())
        .collect();
    let refused: Vec<&str> = plan
        .rejected
        .iter()
        .filter_map(|r| r.title.strip_prefix("Local Forecast: "))
        .collect();
    let rundown = compile_block(&design, BLOCK);
    let mut lines = 0;
    // The forecast is built when each slot that carries it airs.
    let carriers = rundown
        .cues
        .iter()
        .filter(|c| c.product_id == "conditions" || c.product_id == "patch");
    for cue in carriers {
        let air = (rundown.block_start_unix + cue.start_frame / u64::from(design.flavor.fps))
            .cast_signed();
        let forecast = local_forecast(&publication, air, &station.zone);
        for line in forecast.periods.iter().flat_map(|p| &p.lines) {
            lines += 1;
            assert!(
                aired.contains(&line.text.as_str()) || refused.contains(&line.text.as_str()),
                "{} neither aired nor refused; aired {aired:?}, refused {refused:?}",
                line.text
            );
        }
    }
    assert!(lines > 0);
}
