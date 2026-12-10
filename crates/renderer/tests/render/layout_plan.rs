//! The renderer's draw plan against the v0.21 reference plans
//! (`fixtures/expected/full-production-plans.json` and
//! `layered-rundown.json`, made by `presentation_reference.py`).
//!
//! The adopted nodes must match the reference exactly (z, layer, op and
//! rectangle); the station's own frame keeps the bug, clock and title where
//! the WeatherSTAR 4000 references put them (docs/08 "v0.21 presentation"),
//! and those nodes are listed here with the reason, so a new difference
//! fails instead of passing unnoticed.

use super::common::root;
use serde_json::Value;
use station_contracts::Design;
use station_contracts::layouts::Region;
use station_renderer::geometry::{
    BODY, BULLETIN_FIELD, CONTENT_CLIP, Kind, Op, WIPE_FRAMES, WIPE_SWAP, page_nodes,
};
use std::collections::BTreeSet;
use std::fs;

const EXPECTED: &str = "design/PacketWeather-v0.21/fixtures/expected";

/// Reference nodes the station draws differently, each as (z, layer, op,
/// rect) with the reason it differs.
const STATION_FRAME: [((u64, &str, &str, Region), &str); 7] = [
    (
        (10, "chrome", "bevel", [96, 54, 1728, 100]),
        "the title band is part of the WS4000 frame (orange heading field, R02)",
    ),
    (
        (10, "chrome", "rect", [96, 874, 1728, 86]),
        "the caption band is drawn per frame by the caption overlay",
    ),
    (
        (10, "chrome", "rect", [96, 972, 1728, 54]),
        "the lower display line is part of the WS4000 frame (R02)",
    ),
    (
        (40, "title_and_provenance", "text", [112, 72, 1260, 68]),
        "the title sits right of the station bug in the heading field (R02, R08)",
    ),
    (
        (60, "station_bug_clock", "text", [108, 980, 340, 40]),
        "the station bug sits in the heading field, not in the lower display line (R02)",
    ),
    (
        (60, "station_bug_clock", "clock", [1400, 72, 400, 68]),
        "the two-line clock fills the blue clock field (R02, R08)",
    ),
    (
        (70, "lower_display_line", "crawl", [468, 980, 1336, 40]),
        "the crawl takes the whole lower display line once the bug moved to the heading",
    ),
];

/// Our nodes that the station draws differently, matched to the entries
/// above: the title text, the bug, the clock and the full-width crawl (the
/// bug no longer takes the left of the lower display line).
const STATION_NODES: [(&str, &str, Region); 4] = [
    ("title_and_provenance", "text", [360, 54, 1012, 100]),
    ("station_bug_clock", "text", [96, 54, 236, 100]),
    ("station_bug_clock", "clock", [1400, 54, 424, 100]),
    ("lower_display_line", "crawl", [96, 980, 1728, 40]),
];

fn rect(node: &Value) -> Region {
    let r = node["rect"].as_array().expect("rect");
    std::array::from_fn(|i| {
        i32::try_from(r[i].as_i64().expect("integer rect")).expect("rect fits i32")
    })
}

fn inside(inner: Region, outer: Region) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[0] + inner[2] <= outer[0] + outer[2]
        && inner[1] + inner[3] <= outer[1] + outer[3]
}

fn kind(product_id: &str) -> Kind {
    match product_id {
        "bulletin" => Kind::Bulletin,
        "correction" => Kind::Correction,
        _ => Kind::Routine,
    }
}

fn reference_scenes() -> Vec<Value> {
    let read = |name: &str| -> Value {
        serde_json::from_str(&fs::read_to_string(root().join(EXPECTED).join(name)).unwrap())
            .unwrap()
    };
    let full = read("full-production-plans.json");
    let mut scenes: Vec<Value> = full.as_object().unwrap().values().cloned().collect();
    scenes.extend(
        read("layered-rundown.json")
            .as_array()
            .unwrap()
            .iter()
            .cloned(),
    );
    scenes
}

#[test]
fn every_product_page_matches_the_reference_draw_plan() {
    let design = Design::load(&root()).unwrap();
    let mut products = BTreeSet::new();
    let mut pages = 0;
    for scene in reference_scenes() {
        let product_id = scene["product_id"].as_str().unwrap().to_string();
        for page in scene["pages"].as_array().unwrap() {
            let at = format!("{product_id} page {}", page["page_index"]);
            let nodes = page["nodes"].as_array().unwrap();
            let fixed: Vec<(u64, &str, &str, Region)> = nodes
                .iter()
                .filter(|n| !matches!(n["z"].as_u64(), Some(20 | 30 | 90)))
                .map(|n| {
                    (
                        n["z"].as_u64().unwrap(),
                        n["layer"].as_str().unwrap(),
                        n["op"].as_str().unwrap(),
                        rect(n),
                    )
                })
                .collect();
            let credit_lines = fixed
                .iter()
                .filter(|(z, _, _, r)| *z == 40 && r[1] >= BODY[1] + BODY[3])
                .count();
            let ours = page_nodes(kind(&product_id), credit_lines);

            // Every adopted node of ours is in the reference, at its z.
            for node in &ours {
                let key = (node.layer.id(), node.op.name(), node.rect);
                if node.op == Op::Template {
                    continue;
                }
                if node.layer.id() == "bulletin" {
                    // The reference fills the body (z90 `rect`); the station
                    // draws the bulletin's red field over the whole picture
                    // above the captions (R06) and the correction's as the
                    // bevelled body panel.
                    let field = nodes
                        .iter()
                        .find(|n| n["z"] == 90 && n["op"] == "rect")
                        .map(rect);
                    assert_eq!(field, Some(BODY), "{at}: reference bulletin field");
                    let expected = if node.op == Op::BulletinField {
                        BULLETIN_FIELD
                    } else {
                        BODY
                    };
                    assert_eq!(node.rect, expected, "{at}");
                    continue;
                }
                if STATION_NODES.contains(&key) {
                    continue;
                }
                assert!(
                    fixed.contains(&(u64::from(node.layer.z()), key.0, key.1, key.2)),
                    "{at}: {node:?} is not in the reference plan"
                );
            }
            // Every fixed reference node is drawn, or is a recorded station
            // difference.
            for reference in &fixed {
                let drawn = ours.iter().any(|n| {
                    (u64::from(n.layer.z()), n.layer.id(), n.op.name(), n.rect) == *reference
                });
                let recorded = STATION_FRAME.iter().any(|(r, _)| r == reference);
                assert!(drawn || recorded, "{at}: {reference:?} is not drawn");
            }
            // Template content stays inside the drawn content clip; the
            // exceptional pages' content inside their own field.
            for n in nodes {
                let field = match n["z"].as_u64() {
                    Some(20 | 30) => CONTENT_CLIP,
                    Some(90) if product_id == "bulletin" => BULLETIN_FIELD,
                    Some(90) => BODY,
                    _ => continue,
                };
                assert!(inside(rect(n), field), "{at}: {n} outside {field:?}");
            }
            // Pages of a wipe recipe open with the 15-frame wipe, swapping at
            // frame 7, except at the block's first frame.
            let transition = &page["transition"];
            let start = page["start_frame"].as_u64().unwrap();
            let wipes = start > 0 && design.layouts.transition_frames(&product_id) > 0;
            if wipes {
                assert_eq!(transition["kind"], "wipe", "{at}");
                assert_eq!(transition["frames"].as_u64(), Some(WIPE_FRAMES), "{at}");
                assert_eq!(
                    transition["swap_at_frame"].as_u64(),
                    Some(start + WIPE_SWAP),
                    "{at}"
                );
            } else {
                assert_eq!(transition["kind"], "cut", "{at}");
            }
            pages += 1;
        }
        products.insert(product_id);
    }
    let catalog: BTreeSet<String> = design
        .catalog
        .products
        .iter()
        .map(|p| p.id.clone())
        .collect();
    assert_eq!(products, catalog, "the reference plans cover every product");
    assert_eq!(products.len(), 17);
    assert!(pages > 40, "{pages}");
}
