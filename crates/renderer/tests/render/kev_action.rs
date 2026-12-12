//! The soonest deadline of the captured publication (`fixtures/live-briefing.json`,
//! CVE-2026-145693, Microsoft Exchange Server, due 2026-12-10) once its
//! patch item carries the newsroom's short action sentence: the patch page
//! and the briefing's defensive-action part can show it. Captured, it
//! carried only CISA's required action cut at 200 characters and was
//! refused on every block.

use super::common::{NOW, count_color, frame, ink, renderer, root, single_page_plan};
use station_contracts::Design;
use station_contracts::publication::{PatchItem, Publication, VulnerabilityCard};
use station_contracts::scene::PageBody;
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::canvas::PALE_BLUE;
use station_renderer::{Layout, PANEL_BOTTOM, PANEL_TOP, SAFE_LEFT, SAFE_RIGHT};
const LEFT: i32 = SAFE_LEFT + 8;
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
    let rundown = compile_block(&design, BLOCK, BLOCK * 600);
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

/// Rows of the body panel that carry lettering, grouped into lines.
fn text_lines(frame: &[u8]) -> usize {
    let mut lines = 0;
    let mut inside = false;
    for y in PANEL_TOP + 8..PANEL_BOTTOM - 8 {
        let lettered = ink(frame, SAFE_LEFT + 16, SAFE_RIGHT - 16, y, y + 1) > 12;
        if lettered && !inside {
            lines += 1;
        }
        inside = lettered;
    }
    lines
}

/// The defensive-action page without a fixed version: no "FIXED NOT
/// STATED" line, the issuer's action as a line when it has a screen form,
/// each recommendation as who and by when, and no CVE row repeating the
/// advisory identifier.
#[test]
fn the_defensive_action_page_reads_as_action_and_obligations() {
    // Revision 2034 carries both of CISA's records for the Exchange entry.
    let text = fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev2034.json"))
        .unwrap();
    let publication: Publication = serde_json::from_str(&text).unwrap();
    let mut item = publication
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == CVE)
        .unwrap()
        .clone();
    assert_eq!(
        (item.fixed_version.as_deref(), &item.cve_ids[..]),
        (None, &[CVE.to_string()][..])
    );
    assert!(item.organization_recommendation.is_some());
    let mut renderer = renderer();
    let mut lines = |item: &PatchItem| {
        let plan = single_page_plan(
            "Defensive action",
            PageBody::Patches {
                items: vec![item.clone()],
            },
            &["CISA"],
            None,
        );
        text_lines(&frame(&mut renderer, &plan, 150, None, NOW))
    };
    // Product, identifier with its status, and the two obligations.
    assert_eq!(lines(&item), 4);
    if let Some(r) = &mut item.recommendation {
        r.display_action = Some("APPLY VENDOR MITIGATIONS".into());
    }
    assert_eq!(lines(&item), 5, "the action line is drawn");
    if let Some(r) = &mut item.recommendation {
        r.display_action = Some("APPLY VENDOR MITIGATIONS OR STOP USING THE PRODUCT".into());
    }
    assert_eq!(
        lines(&item),
        6,
        "the catalog's alternative takes its own line"
    );
}

/// The defensive action leads with the product, and no bare due date
/// stands at the top right: every deadline names whom it binds.
#[test]
fn the_defensive_action_leads_with_the_product_and_no_bare_deadline() {
    let text = fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev2034.json"))
        .unwrap();
    let publication: Publication = serde_json::from_str(&text).unwrap();
    let item = publication
        .views
        .patches
        .iter()
        .find(|p| p.advisory_id == CVE)
        .unwrap()
        .clone();
    let plan = single_page_plan(
        "Defensive action",
        PageBody::Patches { items: vec![item] },
        &["CISA"],
        None,
    );
    let drawn = frame(&mut renderer(), &plan, 150, None, NOW);
    // The first line is the product, white, and the right of it is empty:
    // "MICROSOFT EXCHANGE SERVER" ends near 1253 px.
    let top = PANEL_TOP + 8;
    let first_line = (top..PANEL_BOTTOM)
        .find(|&y| ink(&drawn, LEFT, SAFE_RIGHT - 16, y, y + 1) > 12)
        .unwrap();
    let band = (first_line, first_line + 50);
    let row_ink = super::information::row_ink;
    assert!(
        row_ink(&drawn, LEFT, 700, band.0, band.1) > 100,
        "the product leads"
    );
    assert!(
        row_ink(&drawn, 1320, SAFE_RIGHT - 16, band.0, band.1) < 12,
        "a bare due date at the top right"
    );
}

/// Board rows carry the card's CVSS score, right-aligned under the KEV
/// due date on the product's row.
#[test]
fn board_rows_show_the_cvss_score() {
    let mut renderer = renderer();
    let mut cards = vec![super::design::card(0), super::design::card(1)];
    let mut draw = |cards: &[VulnerabilityCard]| {
        let plan = single_page_plan(
            "Vulnerability board",
            PageBody::Vulnerabilities {
                cards: cards.to_vec(),
            },
            &["Example KEV Catalog (synthetic)"],
            None,
        );
        frame(&mut renderer, &plan, 150, None, NOW)
    };
    let scored = draw(&cards);
    for card in &mut cards {
        card.cvss_score = None;
    }
    let unscored = draw(&cards);
    let cell = |f: &[u8]| {
        count_color(
            f,
            LEFT,
            SAFE_RIGHT - 8,
            PANEL_TOP + 60,
            PANEL_BOTTOM - 60,
            PALE_BLUE,
        )
    };
    assert!(
        cell(&scored) > 2000 && cell(&unscored) == 0,
        "no score drawn: {} against {}",
        cell(&scored),
        cell(&unscored)
    );
}
