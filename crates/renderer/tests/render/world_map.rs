use super::common::{
    NOW, assert_opaque, copy_tree, dump, frame, ink, pixel, renderer, root, scratch,
    single_page_plan,
};
use station_contracts::publication::{IncidentItem, IncidentPhase, OutageItem};
use station_contracts::scene::{BlockPlan, PageBody};
use station_renderer::canvas::{MAP_LAND, MAP_WATER};
use station_renderer::map::ONGOING_FILL;
use station_renderer::{PANEL_BOTTOM, PANEL_TOP, Renderer, SAFE_LEFT, SAFE_RIGHT};
use std::fs;
use std::path::PathBuf;

fn outage(code: &str, kind: &str, name: &str, ongoing: bool) -> OutageItem {
    OutageItem {
        event_id: format!("syn-{code}"),
        entity_type: kind.into(),
        entity_code: code.into(),
        entity_name: name.into(),
        scope: Some("national".into()),
        cause: None,
        ongoing,
        started_unix: Some(NOW - 3600),
        ended_unix: if ongoing { None } else { Some(NOW - 600) },
        credit_ids: vec!["outage".into()],
        overflow_credit_ids: vec![],
        coverage: None,
        units: None,
        measured_by: None,
        window_start_unix: None,
        window_end_unix: None,
        countries: Vec::new(),
    }
}

fn map_plan(items: Vec<OutageItem>, template: &str) -> BlockPlan {
    let mut plan = single_page_plan(
        "Internet radar",
        PageBody::Outages { items },
        &["Example Outage Monitor (synthetic)"],
        None,
    );
    plan.scenes[0].product_id = "radar".into();
    plan.scenes[0].template = template.into();
    plan
}

fn projected_pixel(renderer: &Renderer, lon: f32, lat: f32) -> (usize, usize) {
    banded_pixel(renderer, lon, lat, (0, 0))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the test points project inside the map panel and round to the nearest frame pixel"
)]
fn banded_pixel(
    renderer: &Renderer,
    lon: f32,
    lat: f32,
    (rows, headline): (usize, usize),
) -> (usize, usize) {
    let (x, y) = if rows == 0 && headline == 0 {
        renderer.world_map_pixel(lon, lat)
    } else {
        renderer.banded_map_pixel(lon, lat, rows, headline)
    }
    .unwrap();
    (x.round() as usize, y.round() as usize)
}

fn count_color(frame: &[u8], color: [u8; 3]) -> usize {
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[..3] == color)
        .count()
}

/// Lettering in the band along the bottom of the map.
fn band_ink(frame: &[u8]) -> usize {
    ink(
        frame,
        SAFE_LEFT + 8,
        SAFE_RIGHT - 8,
        PANEL_BOTTOM - 260,
        PANEL_BOTTOM - 60,
    )
}

fn incident(provider: &str, phase: IncidentPhase) -> IncidentItem {
    IncidentItem {
        component_states: vec![],
        incident_id: format!("syn-{provider}"),
        provider: provider.into(),
        title: "Elevated errors for some customers".into(),
        phase,
        provider_severity: None,
        components: vec![],
        started_unix: Some(NOW - 3600),
        updated_unix: Some(NOW - 600),
        credit_ids: vec!["status".into()],
        overflow_credit_ids: vec![],
    }
}

#[test]
fn an_incident_only_radar_draws_the_map_with_the_incidents_in_its_band() {
    let mut renderer = renderer();
    let items = vec![
        incident("Example Cloud", IncidentPhase::Disruption),
        incident("Example CDN", IncidentPhase::Recovering),
    ];
    for template in ["map.timeline", "map.regional"] {
        let mut plan = map_plan(vec![], template);
        plan.scenes[0].pages[0].body = PageBody::Incidents {
            items: items.clone(),
        };
        let out = frame(&mut renderer, &plan, 150, None, NOW);
        assert_opaque(&out);
        dump(&format!("map-incidents-{template}"), &out);
        assert!(
            count_color(&out, MAP_WATER) > 50_000,
            "{template}: the map airs"
        );
        // No provider is placed on a country: nothing on the map takes the
        // mark's colour (the legend swatch is above the map).
        let marked = (PANEL_TOP + 8..PANEL_BOTTOM - 8)
            .flat_map(|y| (SAFE_LEFT..SAFE_RIGHT).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                #[expect(clippy::cast_sign_loss, reason = "frame coordinates are positive")]
                let at = pixel(&out, x as usize, y as usize);
                at == ONGOING_FILL
            })
            .count();
        assert_eq!(marked, 0, "{template}: a provider was placed on the map");
        assert!(
            band_ink(&out) > 4000,
            "{template}: the band lists the incidents"
        );
    }
    // Rows beyond the band are refused, so the compiler splits the page.
    let many: Vec<IncidentItem> = (0..4)
        .map(|i| incident(&format!("Provider {i}"), IncidentPhase::Disruption))
        .collect();
    let mut plan = map_plan(vec![], "map.timeline");
    plan.scenes[0].pages[0].body = PageBody::Incidents { items: many };
    assert_eq!(
        renderer.page_capacity("map.timeline", &plan.scenes[0].pages[0]),
        3
    );
}

#[test]
fn world_map_loads_through_its_manifest_and_projects_into_the_panel() {
    let renderer = renderer();
    // Central Brazil, France (filled from ISO_A2_EH) and the antimeridian.
    for (lon, lat) in [(-52.0, -10.0), (2.0, 47.0), (179.0, -17.0)] {
        let (x, y) = renderer.world_map_pixel(lon, lat).unwrap();
        assert!(
            (f64::from(SAFE_LEFT)..f64::from(SAFE_RIGHT)).contains(&f64::from(x))
                && (f64::from(PANEL_TOP)..f64::from(PANEL_BOTTOM)).contains(&f64::from(y)),
            "{lon},{lat} -> {x},{y}"
        );
    }
}

#[test]
fn map_marks_the_country_named_by_its_iso_code_and_nothing_else() {
    let mut renderer = renderer();
    // Early in the page, before the radar zooms in on its places.
    let marked = frame(
        &mut renderer,
        &map_plan(
            vec![outage("BR", "country", "Brazil", true)],
            "map.timeline",
        ),
        30,
        None,
        NOW,
    );
    // A user-assigned code has no geography: the map airs with nothing
    // placed on it and the outage listed in the band.
    let unmarked = frame(
        &mut renderer,
        &map_plan(
            vec![outage("XA", "country", "Exampleland", true)],
            "map.timeline",
        ),
        30,
        None,
        NOW,
    );
    dump("map-marked-br", &marked);
    dump("map-unmarked", &unmarked);
    let at = |lon, lat| projected_pixel(&renderer, lon, lat);
    let (bx, by) = at(-55.0, -8.0);
    assert_eq!(pixel(&marked, bx, by), ONGOING_FILL, "Brazil is filled");
    assert!(count_color(&unmarked, MAP_WATER) > 50_000, "the map airs");
    assert_ne!(pixel(&unmarked, bx, by), ONGOING_FILL);
    assert!(band_ink(&unmarked) > 2000, "the band lists the outage");
    // Central Australia and the mid Atlantic are untouched by the mark.
    let (ax, ay) = at(134.0, -25.0);
    assert_eq!(pixel(&marked, ax, ay), MAP_LAND);
    let (wx, wy) = at(-35.0, 25.0);
    assert_eq!(pixel(&marked, wx, wy), MAP_WATER);
    // An ended outage is hatched (land and stripes), not filled solid.
    let ended = frame(
        &mut renderer,
        &map_plan(
            vec![outage("BR", "country", "Brazil", false)],
            "map.timeline",
        ),
        30,
        None,
        NOW,
    );
    dump("map-ended-br", &ended);
    assert!(count_color(&ended, ONGOING_FILL) < count_color(&marked, ONGOING_FILL) / 4);
    // A subdivision code marks part of its country with stripes.
    let regional = frame(
        &mut renderer,
        &map_plan(
            vec![outage("BR-SP", "region", "Sao Paulo", true)],
            "map.timeline",
        ),
        30,
        None,
        NOW,
    );
    let stripes = count_color(&regional, ONGOING_FILL);
    assert!(
        stripes > 500 && stripes < count_color(&marked, ONGOING_FILL),
        "{stripes}"
    );
    // The regional feature zooms in on the marked country.
    let zoomed = frame(
        &mut renderer,
        &map_plan(
            vec![outage("BR", "country", "Brazil", true)],
            "map.regional",
        ),
        150,
        None,
        NOW,
    );
    dump("map-regional-br", &zoomed);
    assert!(count_color(&zoomed, ONGOING_FILL) > 3 * count_color(&marked, ONGOING_FILL));
}

fn scratch_with_assets(name: &str) -> PathBuf {
    let dir = scratch(name);
    copy_tree(&root().join("assets"), &dir.join("assets"));
    fs::create_dir_all(dir.join("production")).unwrap();
    fs::copy(
        root().join("production/products.json"),
        dir.join("production/products.json"),
    )
    .unwrap();
    dir
}

#[test]
fn a_tampered_or_missing_map_falls_back_to_the_text_table() {
    let plan = map_plan(
        vec![
            outage("BR", "country", "Brazil", true),
            outage("AS64500", "asn", "Example Telecom", false),
        ],
        "map.timeline",
    );
    let reference = renderer();
    let (bx, by) = projected_pixel(&reference, -55.0, -8.0);

    // One flipped byte: the hash check refuses the map.
    let dir = scratch_with_assets("map-tampered");
    let path = dir.join("assets/maps/world-admin0-110m.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes[200] ^= 0x01;
    fs::write(&path, bytes).unwrap();
    let mut tampered = Renderer::new(&dir).unwrap();
    assert!(!tampered.has_map());
    assert!(tampered.has_font());
    let warnings = tampered.warnings().join("\n");
    assert!(warnings.contains("map.world.admin0.110m"), "{warnings}");
    assert!(warnings.contains("text tables"), "{warnings}");
    assert!(tampered.world_map_pixel(0.0, 0.0).is_none());
    let out = frame(&mut tampered, &plan, 150, None, NOW);
    assert_opaque(&out);
    dump("map-fallback-text", &out);
    assert_ne!(pixel(&out, bx, by), ONGOING_FILL);
    assert_eq!(count_color(&out, MAP_WATER), 0, "no map drawn");
    assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, PANEL_TOP + 8, 716) > 4000);
    fs::remove_dir_all(&dir).unwrap();

    // No map manifest at all.
    let dir = scratch_with_assets("map-missing");
    fs::remove_dir_all(dir.join("assets/maps")).unwrap();
    let mut missing = Renderer::new(&dir).unwrap();
    assert!(!missing.has_map());
    assert!(
        missing
            .warnings()
            .iter()
            .any(|w| w.contains("assets/maps/manifest.json"))
    );
    let out = frame(&mut missing, &plan, 150, None, NOW);
    assert_opaque(&out);
    assert_eq!(count_color(&out, MAP_WATER), 0);
    assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, PANEL_TOP + 8, 716) > 4000);
    // The calm radar without a map is its statement as text.
    let calm = frame(
        &mut missing,
        &map_plan(vec![], "map.timeline"),
        150,
        None,
        NOW,
    );
    assert_eq!(count_color(&calm, MAP_WATER), 0);
    assert!(
        ink(
            &calm,
            SAFE_LEFT + 8,
            SAFE_RIGHT - 8,
            PANEL_TOP + 8,
            PANEL_TOP + 90
        ) > 3000
    );
    fs::remove_dir_all(&dir).unwrap();
}

/// Pixels of `color` in the frame rectangle spanned by two map points.
fn color_between(
    renderer: &Renderer,
    frame: &[u8],
    rows: (usize, usize),
    (west, south): (f32, f32),
    (east, north): (f32, f32),
    color: [u8; 3],
) -> usize {
    let (x0, y1) = banded_pixel(renderer, west, south, rows);
    let (x1, y0) = banded_pixel(renderer, east, north, rows);
    (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(frame, x, y) == color)
        .count()
}

#[test]
fn a_measured_country_outage_is_marked_on_the_map() {
    let mut renderer = renderer();
    let mut tunisia = outage("TN", "country", "Tunisia", true);
    tunisia.started_unix = None;
    tunisia.measured_by = Some("IODA".into());
    let marked = frame(
        &mut renderer,
        &map_plan(vec![tunisia], "map.timeline"),
        150,
        None,
        NOW,
    );
    let calm = frame(
        &mut renderer,
        &map_plan(vec![], "map.timeline"),
        150,
        None,
        NOW,
    );
    dump("map-measured-tn", &marked);
    let (sw, ne) = ((7.5, 30.0), (11.6, 37.6));
    assert_eq!(
        color_between(&renderer, &calm, (0, 1), sw, ne, ONGOING_FILL),
        0
    );
    // The measured page lists Tunisia in a one-row band below the map,
    // under its one-row headline.
    assert!(
        color_between(&renderer, &marked, (1, 1), sw, ne, ONGOING_FILL) > 40,
        "Tunisia carries no mark"
    );
}

/// The lowest frame row holding `color` inside the panel.
fn lowest_row(frame: &[u8], color: [u8; 3]) -> i32 {
    (PANEL_TOP..PANEL_BOTTOM)
        .rev()
        .find(|&y| {
            (SAFE_LEFT..SAFE_RIGHT).any(|x| {
                #[expect(clippy::cast_sign_loss, reason = "frame coordinates are positive")]
                let at = pixel(frame, x as usize, y as usize);
                at == color
            })
        })
        .unwrap()
}

#[test]
fn the_band_of_reports_sits_below_the_whole_map_not_over_it() {
    let mut renderer = renderer();
    let mut plan = map_plan(vec![], "map.timeline");
    plan.scenes[0].pages[0].body = PageBody::Incidents {
        items: vec![
            incident("Example Cloud", IncidentPhase::Resolved),
            incident("Example CDN", IncidentPhase::Resolved),
        ],
    };
    let out = frame(&mut renderer, &plan, 150, None, NOW);
    dump("map-incidents-band-below", &out);
    // The band's lettering starts below the last row of map water: no
    // part of the map is drawn under the band.
    let water = lowest_row(&out, MAP_WATER);
    let band_top = (PANEL_TOP..PANEL_BOTTOM)
        .find(|&y| y > water && ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, y, y + 1) > 0)
        .unwrap();
    assert!(band_ink(&out) > 4000, "the band lists the incidents");
    assert!(
        ink(
            &out,
            SAFE_LEFT + 8,
            SAFE_RIGHT - 8,
            band_top,
            PANEL_BOTTOM - 8
        ) > 4000,
        "the band is below the map"
    );
    // The whole world is fitted: land reaches the foot of the map
    // (Tierra del Fuego, 55 S, against the view's 57 S edge).
    let land = lowest_row(&out, MAP_LAND);
    let top_water = (PANEL_TOP..PANEL_BOTTOM)
        .find(|&y| {
            #[expect(clippy::cast_sign_loss, reason = "frame coordinates are positive")]
            let at = pixel(&out, (SAFE_LEFT + 4) as usize, y as usize);
            at == MAP_WATER
        })
        .unwrap();
    assert!(
        water - land < (water - top_water) / 20,
        "southern land is cut: land ends at {land}, the map at {water}"
    );
}
