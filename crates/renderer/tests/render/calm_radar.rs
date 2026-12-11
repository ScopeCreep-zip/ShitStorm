//! The calm radar: live monitors, no reported outage and no incident. The
//! radar airs the map with the calm statement, credited to the monitors,
//! never the "no current data" statement; measured connectivity drops are
//! marked as such and do not end the calm. Without the calm the radar is
//! still a map, under the visibility-poor statement.

use super::common::{
    assert_only_rotations, count_color, fixture, frame, ink, pixel, renderer, root,
};
use station_contracts::publication::{Credit, CurrentCondition, OutageItem, Publication, Scope};
use station_contracts::scene::{BlockPlan, PageBody, Scene};
use station_contracts::{Design, Fallback};
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::canvas::{MAP_WATER, TITLE_YELLOW};
use station_renderer::map::ONGOING_FILL;
use station_renderer::{Layout, PANEL_BOTTOM, PANEL_TOP, SAFE_LEFT, SAFE_RIGHT};

fn monitor(source_id: &str, name: &str, at: i64) -> Credit {
    Credit {
        id: format!("{source_id}@{at}"),
        source_id: source_id.into(),
        display_name: name.into(),
        spoken_name: name.into(),
        evidence_unix: Some(at),
        advisory_id: None,
        public_url: None,
        retrospective: false,
    }
}

/// The fixture with nothing on the radar and internet infrastructure at
/// `current`, credited to two radar monitors and the KEV catalog.
fn quiet(current: CurrentCondition) -> Publication {
    let mut p = fixture();
    p.views.outages.clear();
    p.views.incidents.clear();
    let at = p.created_unix - 60;
    p.credits
        .push(monitor("cloudflare_status", "Cloudflare", at));
    p.credits.push(monitor("ioda", "IODA", at));
    let row = p
        .views
        .conditions
        .iter_mut()
        .find(|r| r.scope == Scope::InternetInfrastructure)
        .unwrap();
    row.current = current;
    row.unknown_reason = None;
    row.credit_ids = vec![
        "kev".into(),
        format!("cloudflare_status@{at}"),
        format!("ioda@{at}"),
    ];
    // The quiet condition rests on the monitors; the catalog is behind
    // the outlook (the newsroom's split credits).
    row.current_credit_ids = vec![format!("cloudflare_status@{at}"), format!("ioda@{at}")];
    row.outlook_credit_ids = vec!["kev".into()];
    p
}

/// `p` with IODA measuring a drop in Brazil.
fn measured(mut p: Publication) -> Publication {
    let at = p.created_unix - 60;
    p.views.outages.push(OutageItem {
        event_id: "country:BR".into(),
        entity_type: "country".into(),
        entity_code: "BR".into(),
        entity_name: "Brazil".into(),
        scope: None,
        cause: None,
        ongoing: true,
        started_unix: None,
        ended_unix: None,
        credit_ids: vec![format!("ioda@{at}")],
        overflow_credit_ids: vec![],
        coverage: None,
        units: None,
        measured_by: Some("IODA".into()),
        window_start_unix: None,
        window_end_unix: None,
        countries: Vec::new(),
    });
    p
}

/// The first block of the fixture's day with a radar slot, compiled with
/// the renderer's own admission checks.
fn radar_plan(publication: &Publication) -> (BlockPlan, Scene) {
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
        if let Some(scene) = plan.scenes.iter().find(|s| s.product_id == "radar") {
            assert_only_rotations(&plan);
            let scene = scene.clone();
            return (plan, scene);
        }
    }
    panic!("no radar slot in a day of blocks");
}

#[test]
fn quiet_monitors_air_the_calm_map_credited_to_the_monitors() {
    let publication = quiet(CurrentCondition::NoNewReports);
    let (plan, scene) = radar_plan(&publication);
    assert_eq!(scene.fallback, None);
    let page = &scene.pages[0];
    assert!(matches!(&page.body, PageBody::Outages { items } if items.is_empty()));
    // The KEV credit on the same row is not a radar monitor.
    assert_eq!(page.credits, ["Cloudflare", "IODA"]);

    let mut renderer = renderer();
    let out = frame(
        &mut renderer,
        &plan,
        page.start_frame + 30,
        None,
        publication.created_unix,
    );
    super::common::dump("radar-calm", &out);
    let water = out
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[..3] == MAP_WATER)
        .count();
    assert!(water > 100_000, "the map is drawn: {water}");
    // Nothing is marked on the map below the statement (the legend's
    // swatch above it has the mark's colour).
    let marked = count_color(
        &out,
        SAFE_LEFT,
        SAFE_RIGHT,
        PANEL_TOP + 80,
        700,
        ONGOING_FILL,
    );
    assert_eq!(marked, 0, "nothing is marked");
    // The statement sits over the top of the map.
    let top = PANEL_TOP + 20;
    assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, top, top + 50) > 3000);
    let (x, y) = renderer.world_map_pixel(-35.0, 25.0).unwrap();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the projected mid-Atlantic point lies inside the frame"
    )]
    let (x, y) = (x.round() as usize, y.round() as usize);
    assert_eq!(pixel(&out, x, y), MAP_WATER);
}

#[test]
fn a_measured_drop_is_marked_on_the_calm_map() {
    let publication = measured(quiet(CurrentCondition::NoNewReports));
    let (plan, scene) = radar_plan(&publication);
    assert_eq!(scene.fallback, None);
    let page = &scene.pages[0];
    let PageBody::Outages { items } = &page.body else {
        panic!("{:?}", page.body)
    };
    assert_eq!(items.len(), 1);
    assert_eq!(page.credits, ["Cloudflare", "IODA"]);

    let mut renderer = renderer();
    let out = frame(
        &mut renderer,
        &plan,
        page.start_frame + 30,
        None,
        publication.created_unix,
    );
    super::common::dump("radar-calm-measured", &out);
    // Brazil is dotted: some of its land is the mark's colour, much is not.
    // The measured drop is listed in a one-row band below the map, and
    // the statement takes one row above it.
    let (x, y) = renderer.banded_map_pixel(-55.0, -8.0, 1, 1).unwrap();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the projected point lies inside the 1920x1080 frame"
    )]
    let (x, y) = (x.round() as i32, y.round() as i32);
    let dotted = count_color(&out, x - 40, x + 40, y - 40, y + 40, ONGOING_FILL);
    // The map under its headline row draws Brazil smaller than the
    // full-height map did, so its dotted land is fewer pixels.
    assert!(dotted > 600 && dotted < 4800, "{dotted}");
    let top = PANEL_TOP + 20;
    assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, top, top + 50) > 3000);
    // The headline has its own rows above the map: no statement pixel
    // lies on the map's rectangle (its first row of water down).
    let map_top = (PANEL_TOP..PANEL_BOTTOM)
        .find(|&y| count_color(&out, SAFE_LEFT, SAFE_RIGHT, y, y + 1, MAP_WATER) > 200)
        .unwrap();
    let map_bottom = (map_top..PANEL_BOTTOM)
        .rev()
        .find(|&y| count_color(&out, SAFE_LEFT, SAFE_RIGHT, y, y + 1, MAP_WATER) > 200)
        .unwrap();
    let headline = |y0, y1| count_color(&out, SAFE_LEFT, SAFE_RIGHT, y0, y1, TITLE_YELLOW);
    assert!(
        headline(PANEL_TOP, map_top) > 1000,
        "no headline above the map"
    );
    assert_eq!(headline(map_top, map_bottom), 0, "headline over the map");
}

#[test]
fn without_no_new_reports_the_radar_is_the_unknown_map() {
    let mut renderer = renderer();
    for current in [CurrentCondition::Unknown, CurrentCondition::Recovering] {
        // A measured drop alone is no reason to leave source status.
        for publication in [quiet(current), measured(quiet(current))] {
            let (plan, scene) = radar_plan(&publication);
            assert_eq!(scene.fallback, Some(Fallback::SourceStatus), "{current:?}");
            let page = &scene.pages[0];
            assert!(matches!(page.body, PageBody::SourceStatus { .. }));
            // The source-status page airs as the bare map under the
            // visibility-poor statement, never as an all-clear.
            let out = frame(
                &mut renderer,
                &plan,
                page.start_frame + 30,
                None,
                publication.created_unix,
            );
            super::common::dump("radar-unknown", &out);
            let water = out
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[..3] == MAP_WATER)
                .count();
            assert!(water > 50_000, "{current:?}: the map is drawn: {water}");
            let top = PANEL_TOP + 20;
            assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, top, top + 50) > 3000);
        }
    }
}
