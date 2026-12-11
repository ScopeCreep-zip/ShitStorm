//! The on-air information design's changes, compiled from the publication
//! captured on air at revision 2034 of 10 December 2026
//! (`crates/products/tests/fixtures/live-rev2034.json`): a Tunisia
//! connectivity drop measured by IODA, two GitHub incidents, one GDELT
//! query and half the audiences unknown.

use super::common::{count_color, dump, frame, renderer, root};
use station_contracts::Design;
use station_contracts::publication::{
    BulletinItem, CurrentCondition, Publication, Scope, ThreatOutlook,
};
use station_contracts::scene::{BlockPlan, PageBody, Scene};
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::Layout;
use station_renderer::map::ONGOING_FILL;
use std::fs;

/// The first block after the publication: its radar and briefing.
const BLOCK: u64 = 2_994_886;
/// The last block the publication is current in, which airs the media
/// feature (the first of the six modes, docs/08 "History feature").
const MEDIA_BLOCK: u64 = 2_994_888;

fn live() -> Publication {
    let text = fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev2034.json"))
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn plan(publication: &Publication, block: u64) -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let rundown = compile_block(&design, block, block * 600);
    let mut layout = Layout::new(root()).unwrap();
    compile(
        &design,
        &station,
        &rundown,
        Some(publication),
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    )
}

fn scene<'a>(plan: &'a BlockPlan, product: &str) -> &'a Scene {
    plan.scenes
        .iter()
        .find(|s| s.product_id == product)
        .unwrap_or_else(|| panic!("no {product} scene"))
}

#[test]
fn the_radar_shows_the_measured_drop_wide_then_zooms_in_on_tunisia() {
    let plan = plan(&live(), BLOCK);
    let radar = scene(&plan, "radar");
    // One page carries the drop: its statement and band air once.
    let outages: Vec<usize> = radar
        .pages
        .iter()
        .enumerate()
        .filter(|(_, p)| matches!(&p.body, PageBody::Outages { items } if items.iter().any(|i| i.entity_code == "TN")))
        .map(|(i, _)| i)
        .collect();
    let [index] = outages.as_slice() else {
        panic!(
            "{:?}",
            radar.pages.iter().map(|p| &p.body).collect::<Vec<_>>()
        )
    };
    let page = &radar.pages[*index];
    // Tunisia's measured pattern on the map, below the statement, left of
    // the measured-drop key: wide as the page opens, framed on Tunisia by
    // its end.
    let mut renderer = renderer();
    let mut marked = |at: u64, name: &str| {
        let now = plan.block_start_unix.cast_signed() + (at / 30).cast_signed();
        let f = frame(&mut renderer, &plan, at, None, now);
        dump(name, &f);
        count_color(&f, 100, 1500, 320, 630, ONGOING_FILL)
    };
    let wide_px = marked(page.start_frame + 30, "radar-wide");
    let zoom_px = marked(page.end_frame - 30, "radar-zoom");
    assert!(
        zoom_px >= 10 * wide_px.max(1),
        "zoomed {zoom_px} px against {wide_px} px wide"
    );
    // The dots cover about a fifth of the land they fill, so 0.5% of the
    // map's 1720 x 310 px band below the statement is Tunisia filling some
    // 2.5% of it; the first zoom (12 by 22 degrees around it, 1,825 px)
    // left it a speck.
    assert!(zoom_px * 200 >= 1720 * 310, "{zoom_px} px");
}

#[test]
fn the_radar_never_airs_the_same_page_twice_in_a_row() {
    for block in [BLOCK, BLOCK + 1, BLOCK + 2] {
        let plan = plan(&live(), block);
        let Some(radar) = plan.scenes.iter().find(|s| s.product_id == "radar") else {
            continue;
        };
        for pair in radar.pages.windows(2) {
            assert!(
                (&pair[0].title, &pair[0].body) != (&pair[1].title, &pair[1].body),
                "block {block}: {:?} airs twice in a row",
                pair[1].body
            );
        }
    }
}

#[test]
fn the_recap_restates_a_known_statement_never_unknown() {
    let plan = plan(&live(), BLOCK);
    let recap = scene(&plan, "briefing")
        .pages
        .iter()
        .find_map(|p| match &p.body {
            PageBody::Recap { conditions, .. } => Some(conditions.clone()),
            _ => None,
        })
        .expect("the recap airs");
    // Enterprise leads the board but is unknown; developers' watch over a
    // known condition is the strongest known statement.
    let [row] = recap.as_slice() else {
        panic!("{recap:?}")
    };
    assert_eq!(row.scope, Scope::Developer);
    assert_ne!(row.current, CurrentCondition::Unknown);
    assert_eq!(row.outlook, ThreatOutlook::Watch);
}

#[test]
fn the_media_outlook_airs_one_query_a_page() {
    let plan = plan(&live(), MEDIA_BLOCK);
    let sizes: Vec<usize> = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter_map(|p| match &p.body {
            PageBody::Media { items } => Some(items.len()),
            _ => None,
        })
        .collect();
    assert_eq!(
        sizes,
        [1],
        "{:?}",
        plan.scenes
            .iter()
            .map(|s| &s.product_id)
            .collect::<Vec<_>>()
    );
    assert!(
        !plan.rejected.iter().any(|r| r.title.contains("Media")),
        "{:?}",
        plan.rejected
    );
}

#[test]
fn a_bulletin_longer_than_one_screen_continues_on_the_next_page() {
    let mut publication = live();
    let credit = publication.credits[0].id.clone();
    let headline = "CISA emergency directive: Example Corp Edge Gateway and Example \
        Corp Branch Router OS appliances are under active attack by an unnamed \
        actor exploiting an authentication bypass in their management interface";
    let action = "Disconnect the management interface from the internet, apply the \
        vendor's emergency fixed release, rotate every credential stored on the \
        appliance and report signs of compromise to CISA";
    publication.views.bulletins.push(BulletinItem {
        bulletin_id: "bul-long".into(),
        headline: headline.into(),
        action: Some(action.into()),
        expires_unix: publication.created_unix + 6 * 3600,
        credit_ids: vec![credit],
        scope: Some(Scope::Enterprise),
        issued_unix: Some(publication.created_unix),
        issuer: Some("CISA".into()),
    });
    let plan = plan(&publication, BLOCK);
    let pages: Vec<&BulletinItem> = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter_map(|p| match &p.body {
            PageBody::Bulletin { item } => Some(item),
            _ => None,
        })
        .collect();
    assert!(pages.len() >= 2, "{} bulletin pages", pages.len());
    let shown: Vec<&str> = pages
        .iter()
        .flat_map(|item| {
            let headline = item
                .headline
                .strip_prefix("Scope: Enterprise. ")
                .unwrap_or(&item.headline);
            headline
                .split_whitespace()
                .chain(item.action.iter().flat_map(|a| a.split_whitespace()))
        })
        .collect();
    let issued: Vec<&str> = headline
        .split_whitespace()
        .chain(action.split_whitespace())
        .collect();
    assert_eq!(shown, issued, "every word once, in order");
    assert!(
        !plan.rejected.iter().any(|r| r.product_id == "bulletin"),
        "{:?}",
        plan.rejected
    );
}
