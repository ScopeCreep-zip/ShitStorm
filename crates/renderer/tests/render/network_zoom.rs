//! Network outages placed by country (docs/08), compiled from the
//! publication captured on air at revision 3870 of 11 December 2026
//! (`crates/products/tests/fixtures/live-rev3870.json`): IODA measured a
//! drop in Tunisia and on five networks, beside one provider incident.
//! With IODA's answers of that day attached (Tunisie-Telecom in Tunisia,
//! PUREVOLTAGE-INC in the United States, MOBILEONELTD-AS-AP in Singapore,
//! ASDETUK in ten countries; CMNET-V4TIANJIN-AS-AP not answered), the
//! radar airs the drops it can place wide, then zooms to each country.

use super::common::{assert_only_rotations, count_color, dump, frame, renderer, root};
use station_contracts::Design;
use station_contracts::publication::{NetworkCountry, Publication};
use station_contracts::scene::{BlockPlan, PageBody, Scene};
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::Layout;
use station_renderer::map::ONGOING_FILL;
use std::fs;

fn country(code: &str, name: &str) -> NetworkCountry {
    NetworkCountry {
        code: code.into(),
        name: name.into(),
    }
}

/// The live publication with IODA's answers of 11 December 2026.
fn placed() -> Publication {
    let text = fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev3870.json"))
        .unwrap();
    let mut p: Publication = serde_json::from_str(&text).unwrap();
    let asdetuk = [
        ("BE", "Belgium"),
        ("BR", "Brazil"),
        ("DE", "Germany"),
        ("ES", "Spain"),
        ("FR", "France"),
        ("GB", "United Kingdom"),
        ("IT", "Italy"),
        ("UA", "Ukraine"),
        ("US", "United States"),
        ("ZA", "South Africa"),
    ];
    for o in &mut p.views.outages {
        o.countries = match o.entity_code.as_str() {
            "AS327934" => vec![country("TN", "Tunisia")],
            "AS26548" => vec![country("US", "United States")],
            "AS4773" => vec![country("SG", "Singapore")],
            "AS61317" => asdetuk.iter().map(|(c, n)| country(c, n)).collect(),
            _ => Vec::new(),
        };
    }
    p
}

/// The first block after the publication whose plan has `product`.
fn plan_with(publication: &Publication, product: &str) -> (BlockPlan, Scene) {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let mut layout = Layout::new(root()).unwrap();
    let first = u64::try_from(publication.created_unix).unwrap() / 600 + 1;
    for block in first..first + 24 {
        let rundown = compile_block(&design, block, block * 600);
        let plan = compile(
            &design,
            &station,
            &rundown,
            Some(publication),
            rundown.block_start_unix.cast_signed(),
            &mut layout,
        );
        if let Some(scene) = plan.scenes.iter().find(|s| s.product_id == product) {
            let scene = scene.clone();
            return (plan, scene);
        }
    }
    panic!("no {product} scene");
}

fn codes(body: &PageBody) -> Vec<&str> {
    match body {
        PageBody::Outages { items } => items.iter().map(|o| o.entity_code.as_str()).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn the_radar_airs_the_drops_wide_then_zooms_to_each_country() {
    let (plan, radar) = plan_with(&placed(), "radar");
    assert_only_rotations(&plan);
    let outages: Vec<(usize, Vec<&str>)> = radar
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| (i, codes(&p.body)))
        .filter(|(_, c)| !c.is_empty())
        .collect();
    let mut shown: Vec<Vec<&str>> = outages.iter().map(|(_, c)| c.clone()).collect();
    for page in &mut shown {
        page.sort_unstable();
    }
    // The wide view holds every drop the map can place, one page per
    // source: the networks IODA relates to the United States and Tunisia,
    // then Tunisia. Singapore is not on the 1:110m map and ASDETUK is in
    // ten countries, so neither is placed; the unanswered network stays
    // unknown. Then one zoom per country, in the wide view's order.
    assert_eq!(
        shown,
        [
            vec!["AS26548", "AS327934"],
            vec!["TN"],
            vec!["AS26548"],
            vec!["AS327934", "TN"],
        ],
        "{:?}",
        radar.pages.iter().map(|p| &p.body).collect::<Vec<_>>()
    );

    // Measured fill inside the map, above the band, at each page's end:
    // the wide views stay wide (a zoom to Tunisia follows, so the Tunisia
    // page does not cut in on its own), and each zoom frames its one
    // country large.
    let mut renderer = renderer();
    let mut fill = |page: usize, name: &str| {
        let p = &radar.pages[page];
        let at = p.end_frame - 15;
        let now = plan.block_start_unix.cast_signed() + (at / 30).cast_signed();
        let f = frame(&mut renderer, &plan, at, None, now);
        dump(name, &f);
        count_color(&f, 100, 1820, 180, 560, ONGOING_FILL)
    };
    let wide = fill(outages[0].0, "network-zoom-wide");
    let wide_tunisia = fill(outages[1].0, "network-zoom-wide-tunisia");
    let united_states = fill(outages[2].0, "network-zoom-united-states");
    let tunisia = fill(outages[3].0, "network-zoom-tunisia");
    assert!(
        tunisia >= 5 * wide_tunisia.max(1),
        "{tunisia} px against {wide_tunisia}"
    );
    assert!(united_states > wide, "{united_states} px against {wide}");
}

#[test]
fn networks_with_no_one_place_on_the_map_are_listed_with_where_they_are() {
    let (plan, regional) = plan_with(&placed(), "regional");
    assert_only_rotations(&plan);
    let listed: Vec<&str> = regional.pages.iter().flat_map(|p| codes(&p.body)).collect();
    // ASDETUK ("· SEVERAL COUNTRIES"), MOBILEONELTD-AS-AP ("· SINGAPORE")
    // and the unanswered network are listed in the band; every page that
    // lists them was drawn whole.
    for code in ["AS61317", "AS4773", "AS38019"] {
        assert!(listed.contains(&code), "{code}: {listed:?}");
    }
}
