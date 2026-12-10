//! Security on the 8s compiled from a publication captured on air
//! (`fixtures/live-briefing.json`, revision 514 of 10 December 2026,
//! trimmed to the records the briefing reads). Its soonest deadline is a
//! CISA catalog entry whose required action is too long for the patch
//! page, so the defensive-action part cannot show it.

use super::common::root;
use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::{BlockPlan, PageBody};
use station_playout::compile_block;
use station_products::{Station, compile};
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
fn a_deadline_that_cannot_be_shown_gives_way_to_guidance_not_source_status() {
    let plan = live_plan();
    assert!(
        plan.rejected
            .iter()
            .any(|r| r.product_id == "briefing" && r.title == "Defensive action"),
        "the fixture's deadline page is refused: {:?}",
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
        matches!(defensive.body, PageBody::Tip { .. }),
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
fn the_conditions_slot_airs_the_forecast_then_the_board() {
    let plan = live_plan();
    let conditions = plan
        .scenes
        .iter()
        .find(|s| s.product_id == "conditions")
        .unwrap();
    let kinds: Vec<&str> = conditions
        .pages
        .iter()
        .map(|p| match p.body {
            PageBody::LocalForecast { .. } => "forecast",
            PageBody::Conditions { .. } => "board",
            _ => "other",
        })
        .collect();
    // Four forecast lines with their narration held the whole slot, so the
    // board never aired outside the briefing.
    assert_eq!(kinds.first(), Some(&"forecast"), "{kinds:?}");
    assert_eq!(kinds.get(1), Some(&"board"), "{kinds:?}");
    assert!(
        plan.rejected.iter().all(|r| r.product_id != "conditions"),
        "{:?}",
        plan.rejected
    );
}
