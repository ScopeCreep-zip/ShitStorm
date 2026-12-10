//! The soonest deadline of the captured publication (`fixtures/live-briefing.json`,
//! CVE-2026-145693, Microsoft Exchange Server, due 2026-12-10) once its
//! patch item carries the newsroom's short action sentence: the patch page
//! and the briefing's defensive-action part can show it. Captured, it
//! carried only CISA's required action cut at 200 characters and was
//! refused on every block.

use super::common::root;
use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::PageBody;
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::Layout;
use std::fs;

/// The block that aired the briefing, 08:50 UTC.
const BLOCK: u64 = 2_994_821;
const CVE: &str = "CVE-2026-145693";

#[test]
fn the_exchange_deadline_airs_with_the_short_action_sentence() {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let text = fs::read_to_string(root().join("crates/renderer/tests/fixtures/live-briefing.json"))
        .unwrap();
    let mut publication: Publication = serde_json::from_str(&text).unwrap();
    for item in &mut publication.views.patches {
        if item.advisory_id == CVE
            && let Some(r) = &mut item.recommendation
        {
            r.summary = Some("Apply the vendor fix or mitigations by Dec 10, per CISA.".into());
        }
    }
    let rundown = compile_block(&design, BLOCK);
    let plan = compile(
        &design,
        &station,
        &rundown,
        Some(&publication),
        rundown.block_start_unix.cast_signed(),
        &mut Layout::new(root()).unwrap(),
    );
    let defensive = plan
        .scenes
        .iter()
        .filter(|s| s.product_id == "briefing")
        .flat_map(|s| &s.pages)
        .find(|p| p.title == "Defensive action")
        .expect("the defensive-action part airs");
    assert!(
        matches!(&defensive.body, PageBody::Patches { items }
            if items.len() == 1 && items[0].advisory_id == CVE),
        "{:?}",
        defensive.body
    );
    assert!(
        !plan.rejected.iter().any(|r| r.title == "Defensive action"),
        "{:?}",
        plan.rejected
    );
}
