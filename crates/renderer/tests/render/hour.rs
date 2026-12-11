//! Hours of air from a publication captured on the pod (revision 3065 of
//! 10 December 2026, `crates/products/tests/fixtures/live-rev3065.json`),
//! compiled block after block with each plan fed back as aired, as the
//! station does: every record and every Local Forecast line airs within
//! the hour, every history period within four, and Up next lists the
//! slots the station then airs (docs/08 "Every forecast line airs",
//! "History feature", "Up next lists everything").

use super::common::{dump, frame, renderer, root};
use station_contracts::Design;
use station_contracts::publication::{Period, Publication};
use station_contracts::scene::{BlockPlan, Page, PageBody, Scene, UpNextEntry};
use station_playout::compile_block;
use station_products::{AiredHistory, Station, compile_with_history, local_forecast};
use station_renderer::Layout;
use std::collections::BTreeSet;
use std::fs;

const BLOCKS_PER_HOUR: u64 = 6;
const FPS: u64 = 30;

/// The captured publication, its validity stretched over the simulated
/// hours (it was valid for 30 minutes from its creation).
fn live() -> Publication {
    let text = fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev3065.json"))
        .expect("live fixture");
    let mut p: Publication = serde_json::from_str(&text).expect("the publication contract");
    p.valid_until_unix = p.created_unix + 5 * 3600;
    p
}

/// `blocks` plans from the first block after the publication, each
/// compiled with the plans before it as the aired history.
fn simulate(p: &Publication, blocks: u64) -> Vec<BlockPlan> {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let mut layout = Layout::new(root()).unwrap();
    let first = u64::try_from(p.created_unix).unwrap() / 600 + 1;
    let mut history = AiredHistory::default();
    (first..first + blocks)
        .map(|block| {
            let rundown = compile_block(&design, block);
            let plan = compile_with_history(
                &design,
                &station,
                &rundown,
                Some(p),
                rundown.block_start_unix.cast_signed(),
                &history,
                &mut layout,
            );
            history.add_plan(&plan, FPS);
            plan
        })
        .collect()
}

fn pages(plans: &[BlockPlan]) -> impl Iterator<Item = &Page> {
    plans
        .iter()
        .flat_map(|plan| &plan.scenes)
        .flat_map(|scene| &scene.pages)
}

/// The scene of the clock's `slot` (`production/flavors.json`).
fn slot<'p>(plan: &'p BlockPlan, slot: &str) -> &'p Scene {
    let design = Design::load(&root()).unwrap();
    let index = design
        .flavor
        .slots
        .iter()
        .position(|s| s.product_id == slot)
        .expect("a slot of the clock");
    &plan.scenes[index]
}

fn up_next(plan: &BlockPlan) -> Vec<&UpNextEntry> {
    slot(plan, "up-next")
        .pages
        .iter()
        .flat_map(|page| match &page.body {
            PageBody::UpNext { entries } => entries.iter().collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// The history period a plan's feature slot aired, if it aired history.
fn history_period(plan: &BlockPlan) -> Option<Period> {
    slot(plan, "feature")
        .pages
        .iter()
        .find_map(|page| match &page.body {
            PageBody::History { page } => Some(page.period),
            _ => None,
        })
}

#[test]
fn every_record_and_forecast_line_airs_within_the_hour() {
    let p = live();
    let plans = simulate(&p, BLOCKS_PER_HOUR);
    let aired: BTreeSet<&str> = pages(&plans)
        .flat_map(|page| page.evidence_ids.iter().map(String::as_str))
        .collect();
    let views = &p.views;
    let records = views
        .vulnerabilities
        .iter()
        .map(|c| format!("cve:{}", c.cve_id.to_ascii_uppercase()))
        .chain(
            views
                .patches
                .iter()
                .map(|i| format!("patch:{}", i.advisory_id)),
        )
        .chain(views.news.iter().map(|n| format!("news:{}", n.story_id)))
        .chain(
            views
                .consumer_advisories
                .iter()
                .map(|c| format!("advisory:{}", c.advisory_id)),
        );
    let missing: Vec<String> = records.filter(|id| !aired.contains(id.as_str())).collect();
    assert!(missing.is_empty(), "not aired in an hour: {missing:?}");

    // Every line the Local Forecast says at the top of the hour is shown.
    let station = Station::load(&root()).unwrap();
    let shown: BTreeSet<&str> = pages(&plans)
        .filter_map(|page| match &page.body {
            PageBody::LocalForecast { forecast } => Some(forecast),
            _ => None,
        })
        .flat_map(|f| f.periods.iter().flat_map(|p| &p.lines))
        .map(|line| line.text.as_str())
        .collect();
    let start = plans[0].block_start_unix.cast_signed();
    let forecast = local_forecast(&p, start, &station.zone);
    let lines: Vec<&str> = forecast
        .periods
        .iter()
        .flat_map(|p| &p.lines)
        .map(|l| l.text.as_str())
        .collect();
    // Two lines of what holds now, five of what lies ahead.
    assert_eq!(lines.len(), 7, "{lines:?}");
    let unshown: Vec<&&str> = lines.iter().filter(|l| !shown.contains(**l)).collect();
    assert!(
        unshown.is_empty(),
        "never on screen in an hour: {unshown:?}"
    );
    // The Extended Forecast takes turns with those lines, not their place.
    assert!(
        pages(&plans).any(|page| matches!(page.body, PageBody::ExtendedForecast { .. })),
        "no Extended Forecast in an hour"
    );
}

/// Every mode keeps its minute of the hour (docs/08 "Fixed feature
/// minutes"): the six blocks of an hour air the six modes in clock order,
/// a mode with nothing to show under its own fallback.
#[test]
fn every_feature_mode_airs_at_its_minute_within_the_hour() {
    let design = Design::load(&root()).unwrap();
    let plans = simulate(&live(), BLOCKS_PER_HOUR);
    for plan in &plans {
        let mode = station_playout::feature_mode(&design, plan.block_index);
        let feature = slot(plan, "feature");
        let expected = match &mode {
            station_playout::FeatureMode::Product(id) => id.as_str(),
            station_playout::FeatureMode::History => "trends",
            station_playout::FeatureMode::Strategic => "feature",
        };
        assert_eq!(feature.product_id, expected, "block {}", plan.block_index);
        if mode == station_playout::FeatureMode::History {
            assert!(history_period(plan).is_some(), "block {}", plan.block_index);
        }
    }
}

#[test]
fn every_history_period_airs_within_four_hours_on_its_own_turn() {
    let plans = simulate(&live(), 4 * BLOCKS_PER_HOUR);
    let mut periods = BTreeSet::new();
    for plan in &plans {
        let feature = slot(plan, "feature");
        let history = feature
            .pages
            .iter()
            .filter(|p| matches!(p.body, PageBody::History { .. }))
            .count();
        // The chart and the history pages no longer share the slot.
        if history > 0 {
            assert_eq!(history, feature.pages.len(), "block {}", plan.block_index);
        }
        periods.extend(history_period(plan).map(Period::noun));
    }
    assert_eq!(
        periods,
        Period::ALL
            .iter()
            .map(|p| p.noun())
            .collect::<BTreeSet<_>>()
    );
}

#[test]
fn up_next_lists_every_slot_to_the_end_of_the_next_block_as_it_airs() {
    let station = Station::load(&root()).unwrap();
    let plans = simulate(&live(), BLOCKS_PER_HOUR + 1);
    for pair in plans.windows(2) {
        let (this, next) = (&pair[0], &pair[1]);
        // The feature row names what the next block's compiled plan airs:
        // the history period, else its feature scene's title, a fallback's
        // included (revision 3065 has no media query and no strategic
        // assessment).
        let feature = match history_period(next) {
            Some(period) => format!("History: past {}", period.noun()),
            None => slot(next, "feature").pages[0].title.clone(),
        };
        let expected = [
            "Security on the 8s",
            "Hints and tips",
            &station.name,
            "Current conditions",
            "Internet radar",
            "Vulnerability board",
            "Patch outlook",
            "Consumer advisory",
            "News desk",
            &feature,
            "Security on the 8s",
            "Hints and tips",
        ];
        let entries = up_next(this);
        let titles: Vec<&str> = entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, expected, "block {}", this.block_index);

        // The start times are those of the slots the plans air.
        let up = slot(this, "up-next");
        let from = this.block_start_unix + up.start_frame / FPS;
        let starts: Vec<u64> = entries
            .iter()
            .map(|e| from + u64::from(e.starts_in_seconds))
            .collect();
        let at = |plan: &BlockPlan, s: &Scene| plan.block_start_unix + s.start_frame / FPS;
        let clock: Vec<u64> = this
            .scenes
            .iter()
            .filter(|s| s.start_frame > up.start_frame)
            .map(|s| at(this, s))
            .chain(
                next.scenes
                    .iter()
                    .filter(|s| s.product_id != "up-next")
                    .map(|s| at(next, s)),
            )
            .collect();
        assert_eq!(starts, clock);

        // Two pages of at most eight rows in the 30 s slot.
        assert_eq!(up.pages.len(), 2);
        for page in &up.pages {
            assert!(matches!(&page.body, PageBody::UpNext { entries } if entries.len() <= 8));
        }
    }
}

/// Frames of the up-next pages, the history feature and the Local
/// Forecast pages of a simulated hour, drawn a second into each page, for
/// a contact sheet (`STATION_RENDER_DUMP`).
#[test]
fn the_hour_draws_its_schedule_history_and_forecast_pages() {
    let plans = simulate(&live(), BLOCKS_PER_HOUR);
    let mut renderer = renderer();
    let mut drawn: u64 = 0;
    for plan in &plans {
        for scene in &plan.scenes {
            for (index, page) in scene.pages.iter().enumerate() {
                let kind = match &page.body {
                    PageBody::UpNext { entries } => {
                        // Every row is drawn, none cut.
                        let rows = renderer.page_capacity(&scene.template, page);
                        assert_eq!(rows, entries.len(), "block {}", plan.block_index);
                        "up-next"
                    }
                    PageBody::History { .. } => "history",
                    PageBody::LocalForecast { .. } => "forecast",
                    _ => continue,
                };
                let at = page.start_frame + FPS;
                let now = (plan.block_start_unix + at / FPS).cast_signed();
                let image = frame(&mut renderer, plan, at, None, now);
                let name = format!("{}-{}-{kind}-{index}", plan.block_index, scene.product_id);
                dump(&name, &image);
                drawn += 1;
            }
        }
    }
    // Two up-next pages a block, history pages and forecast pages.
    assert!(drawn > 2 * BLOCKS_PER_HOUR + 4, "{drawn} pages");
}
