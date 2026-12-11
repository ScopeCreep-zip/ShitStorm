//! An hour of air from each publication captured on the pod
//! (`crates/products/tests/fixtures/live-rev*.json`, revision 3870 the
//! hour the owner reviewed), compiled block after block with each plan fed
//! back as aired: every card airs within the hour, the Local Forecast airs
//! in the conditions and patch slots and the Extended Forecast in the
//! patch slot every block, and no page is refused for text that does not
//! fit (docs/08 "Pages per slot", "Text that does not fit"). With
//! `--nocapture` it prints the hour: cards aired per product, pages per
//! slot and every refusal.

use super::common::root;
use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::{BlockPlan, PageBody, Scene};
use station_playout::compile_block;
use station_products::{AiredHistory, Station, compile_with_history};
use station_renderer::Layout;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const BLOCKS_PER_HOUR: u64 = 6;
const FPS: u64 = 30;
const REVISIONS: [u32; 4] = [2034, 2678, 3065, 3870];

fn live(revision: u32) -> Publication {
    let path = format!("crates/products/tests/fixtures/live-rev{revision}.json");
    let text = fs::read_to_string(root().join(path)).expect("live fixture");
    let mut p: Publication = serde_json::from_str(&text).expect("the publication contract");
    p.valid_until_unix = p.created_unix + 5 * 3600;
    p
}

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

fn slot<'p>(plan: &'p BlockPlan, product: &str) -> &'p Scene {
    plan.scenes
        .iter()
        .find(|s| s.product_id == product)
        .expect("a slot of the clock")
}

fn has(scene: &Scene, wanted: fn(&PageBody) -> bool) -> bool {
    scene.pages.iter().any(|p| wanted(&p.body))
}

/// For each product, the cards the hour did not air and how many it has.
fn cards(p: &Publication, hour: &[BlockPlan]) -> Vec<(&'static str, Vec<String>, usize)> {
    let aired: BTreeSet<&str> = hour
        .iter()
        .flat_map(|plan| &plan.scenes)
        .flat_map(|s| &s.pages)
        .flat_map(|page| page.evidence_ids.iter().map(String::as_str))
        .collect();
    let v = &p.views;
    let products: [(&str, Vec<String>); 4] = [
        (
            "vulnerabilities",
            v.vulnerabilities
                .iter()
                .map(|c| format!("cve:{}", c.cve_id.to_ascii_uppercase()))
                .collect(),
        ),
        (
            "patches",
            v.patches
                .iter()
                .map(|i| format!("patch:{}", i.advisory_id))
                .collect(),
        ),
        (
            "news",
            v.news
                .iter()
                .map(|n| format!("news:{}", n.story_id))
                .collect(),
        ),
        (
            "consumer",
            v.consumer_advisories
                .iter()
                .map(|c| format!("advisory:{}", c.advisory_id))
                .collect(),
        ),
    ];
    products
        .into_iter()
        .map(|(name, ids)| {
            let missing: Vec<String> = ids
                .iter()
                .filter(|id| !aired.contains(id.as_str()))
                .cloned()
                .collect();
            (name, missing, ids.len())
        })
        .collect()
}

fn print_hour(revision: u32, p: &Publication, hour: &[BlockPlan]) {
    println!("== revision {revision}");
    for (name, missing, total) in cards(p, hour) {
        println!("  {name}: {} of {total} aired", total - missing.len());
    }
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for r in hour.iter().flat_map(|plan| &plan.rejected) {
        let why: String = r.reasons.join("; ").chars().take(72).collect();
        *reasons
            .entry(format!("{}: {why}", r.product_id))
            .or_default() += 1;
    }
    for (why, n) in &reasons {
        println!("  refused {n}x {why}");
    }
    for plan in hour {
        let pages: Vec<String> = plan
            .scenes
            .iter()
            .map(|s| format!("{} {}", s.product_id, s.pages.len()))
            .collect();
        println!("  block {}: {}", plan.block_index, pages.join(", "));
    }
}

#[test]
fn every_card_and_both_forecasts_air_and_nothing_is_refused_for_fit() {
    for revision in REVISIONS {
        let p = live(revision);
        let hour = simulate(&p, BLOCKS_PER_HOUR);
        print_hour(revision, &p, &hour);
        for (name, missing, _) in cards(&p, &hour) {
            assert!(
                missing.is_empty(),
                "revision {revision}: {name} not aired in an hour: {missing:?}"
            );
        }
        let local = |b: &PageBody| matches!(b, PageBody::LocalForecast { .. });
        let extended = |b: &PageBody| matches!(b, PageBody::ExtendedForecast { .. });
        for plan in &hour {
            let block = plan.block_index;
            assert!(has(slot(plan, "conditions"), local), "{revision} {block}");
            assert!(has(slot(plan, "patch"), local), "{revision} {block}");
            assert!(has(slot(plan, "patch"), extended), "{revision} {block}");
            let unfit: Vec<_> = plan
                .rejected
                .iter()
                .filter(|r| {
                    r.reasons
                        .iter()
                        .any(|x| x.contains("does not fit") || x.contains("not shown"))
                })
                .collect();
            assert!(unfit.is_empty(), "revision {revision}: {unfit:?}");
        }
    }
}
