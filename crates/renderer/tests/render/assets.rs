use super::common::{
    NOW, assert_opaque, copy_tree, dump, fixture, fixture_plan, frame, ink, region, renderer, root,
    scratch,
};
use station_renderer::{
    CLOCK_LEFT, PANEL_TOP, Renderer, SAFE_LEFT, SAFE_RIGHT, TICKER_BOTTOM, TICKER_TOP,
    TITLE_BOTTOM, TITLE_TOP, encode_png,
};
use std::fs;

#[test]
fn missing_assets_fall_back_to_text_only() {
    let dir = scratch("bare");
    let mut bare = Renderer::new(&dir).expect("only the station identity is required");
    assert!(!bare.has_font());
    assert_eq!(bare.icon_count(), 0);
    assert_ne!(bare.warnings(), Vec::<String>::new());
    let plan = fixture_plan(0, true);
    for scene in &plan.scenes {
        let at = scene.start_frame + 60;
        let out = frame(&mut bare, &plan, at, Some("Synthetic caption."), NOW);
        assert_opaque(&out);
        dump(
            &format!("text-only-{:02}-{}", scene.slot_index, scene.product_id),
            &out,
        );
        assert!(
            ink(
                &out,
                SAFE_LEFT + 8,
                CLOCK_LEFT - 8,
                TITLE_TOP + 8,
                TITLE_BOTTOM - 8
            ) > 1500,
            "{}",
            scene.product_id
        );
        assert!(
            ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, PANEL_TOP + 8, 716) > 4000,
            "{}",
            scene.product_id
        );
        assert!(
            ink(
                &out,
                SAFE_LEFT,
                SAFE_RIGHT,
                TICKER_TOP + 8,
                TICKER_BOTTOM - 8
            ) > 1500
        );
    }
    fs::remove_dir_all(&dir).unwrap();

    assert!(Renderer::new(std::env::temp_dir().join("station-renderer-no-such-dir")).is_err());
}

#[test]
fn tampered_or_unsafe_assets_are_refused() {
    let dir = scratch("tampered");
    copy_tree(&root().join("assets"), &dir.join("assets"));
    fs::create_dir_all(dir.join("production")).unwrap();
    fs::copy(
        root().join("production/products.json"),
        dir.join("production/products.json"),
    )
    .unwrap();
    let intact = Renderer::new(&dir).unwrap();
    assert!(intact.warnings().is_empty(), "{:?}", intact.warnings());
    assert_eq!(intact.icon_count(), 358);

    // One flipped byte in a font strike, a sky icon and a Mosaic sprite.
    let font = dir.join("assets/fonts/spleen/spleen-12x24.bdf");
    let mut bytes = fs::read(&font).unwrap();
    bytes[1000] ^= 0xff;
    fs::write(&font, bytes).unwrap();
    let sky = dir.join("assets/sky/sky-watch-96.png");
    let mut bytes = fs::read(&sky).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    fs::write(&sky, bytes).unwrap();
    let icon = dir.join("assets/mosaic/world1.png");
    let mut bytes = fs::read(&icon).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    fs::write(&icon, bytes).unwrap();
    // And a manifest entry that points outside the asset tree.
    let manifest_path = dir.join("assets/manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let entries = manifest.as_array_mut().unwrap();
    let escape = entries
        .iter_mut()
        .find(|e| e["id"] == "mosaic.index")
        .unwrap();
    escape["path"] = "assets/../config/station.json".into();
    fs::write(&manifest_path, serde_json::to_string(&manifest).unwrap()).unwrap();

    let mut tampered = Renderer::new(&dir).unwrap();
    assert!(!tampered.has_font());
    assert_eq!(tampered.icon_count(), 355);
    let warnings = tampered.warnings().join("\n");
    assert!(warnings.contains("font.spleen.12x24"), "{warnings}");
    assert!(warnings.contains("mosaic.world"), "{warnings}");
    assert!(warnings.contains("sky.watch.96"), "{warnings}");
    assert!(warnings.contains("unsafe path"), "{warnings}");
    let plan = fixture_plan(0, true);
    assert_opaque(&frame(&mut tampered, &plan, 100, None, NOW));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn station_name_and_clock_zone_come_from_configuration() {
    let dir = scratch("renamed");
    let write = |zone: &str| {
        fs::write(
            dir.join("config/station.json"),
            format!(
                r#"{{"name":"Test Station Nine","tagline":"Synthetic tagline.","timezone":"{zone}"}}"#
            ),
        )
        .unwrap();
    };
    // An unknown zone is a configuration error, never UTC digits under
    // another zone's name.
    write("Mars/Olympus");
    let err = Renderer::new(&dir).err().expect("unknown zone is refused");
    assert!(err.to_string().contains("Mars/Olympus"), "{err}");

    write("America/New_York");
    let mut local = Renderer::new(&dir).unwrap();
    assert_eq!(local.identity().name, "Test Station Nine");
    // 2099-01-02 12:00 UTC is 07:00 EST.
    let (seconds, zone) = local.identity().zone.local(NOW);
    assert_eq!((seconds, zone.as_str()), (NOW - 5 * 3600, "EST"));
    write("UTC");
    let mut utc = Renderer::new(&dir).unwrap();
    let plan = fixture_plan(0, true);
    let clock = |frame: &[u8]| region(frame, CLOCK_LEFT, SAFE_RIGHT, 60, TITLE_BOTTOM);
    let a = frame(&mut local, &plan, 100, None, NOW);
    let b = frame(&mut utc, &plan, 100, None, NOW);
    assert_ne!(clock(&a), clock(&b), "the clock shows the configured zone");
    // The same wall time in each zone draws the same clock digits apart
    // from the zone label, so the difference is the conversion.
    let c = frame(&mut utc, &plan, 100, None, NOW - 5 * 3600);
    assert_ne!(clock(&a), clock(&c));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn frames_encode_as_png() {
    let mut renderer = renderer();
    let plan = fixture_plan(0, true);
    let png = encode_png(&frame(&mut renderer, &plan, 100, None, NOW)).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(encode_png(&[0u8; 16]).is_none());
}

#[test]
fn fixture_is_marked_synthetic() {
    let publication = fixture();
    assert!(publication.publication_id.contains("synthetic"));
    assert!(
        publication
            .credits
            .iter()
            .all(|c| c.display_name.contains("(synthetic)"))
    );
    assert!(
        publication
            .views
            .vulnerabilities
            .iter()
            .all(|v| v.cve_id.starts_with("CVE-2099-"))
    );
    assert!(
        publication
            .views
            .news
            .iter()
            .all(|n| n.title.starts_with("Synthetic"))
    );
}

#[test]
fn a_layout_contract_that_differs_from_the_drawn_geometry_is_refused() {
    let dir = scratch("layouts-drift");
    assert!(Renderer::new(&dir).is_ok());
    let path = dir.join("production/layouts.json");
    let mut layouts: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    layouts["regions"]["captions"] = serde_json::json!([96, 860, 1728, 86]);
    fs::write(&path, layouts.to_string()).unwrap();
    let Err(err) = Renderer::new(&dir) else {
        panic!("a drifted layout contract loaded");
    };
    let why = err.to_string();
    assert!(why.contains("region `captions`"), "{why}");
    fs::remove_dir_all(&dir).unwrap();
}

/// Opaque pixels of `path` whose colour is not a grey (the subject's
/// screen, globe, band or ink), and all opaque pixels.
fn coloured_pixels(path: &std::path::Path) -> (usize, usize) {
    let image = tiny_skia::Pixmap::load_png(path).unwrap();
    let opaque: Vec<_> = image.pixels().iter().filter(|p| p.alpha() == 255).collect();
    let coloured = opaque
        .iter()
        .filter(|p| {
            let rgb = [p.red(), p.green(), p.blue()];
            rgb.iter().max().unwrap() - rgb.iter().min().unwrap() > 40
        })
        .count();
    (coloured, opaque.len())
}

#[test]
fn fog_veils_the_tech_subject_and_never_replaces_it() {
    let sky = root().join("assets/sky");
    for subject in ["computer", "world"] {
        let (plain, _) = coloured_pixels(&sky.join(format!("blend-{subject}-plain-96.png")));
        for frame in ["", "-f1", "-f2", "-f3"] {
            let name = format!("blend-{subject}-fog-96{frame}.png");
            let (fog, opaque) = coloured_pixels(&sky.join(&name));
            // The subject keeps most of its colour under the haze, and the
            // haze is still there: the icon is not the plain subject.
            assert!(2 * fog >= plain, "{name}: {fog} of {plain} subject pixels");
            assert!(fog < opaque * 9 / 10, "{name}: no haze over the subject");
        }
    }
}

#[test]
fn no_weather_icon_is_cut_off_at_the_top() {
    // Every sky icon and every subject under weather, each loop frame, at
    // 48 and 96 px: their top row is clear, so a sun's rays or a cloud's
    // top lobe end inside the sprite rather than at its edge. The pages
    // draw them at integer scales, which keep that row clear.
    let assets = station_renderer::assets::load(&root());
    let mut checked = 0;
    for (id, icon) in &assets.icons {
        let weather =
            id.starts_with("sky.") || (id.starts_with("blend.") && !id.contains(".plain."));
        if !weather {
            continue;
        }
        checked += 1;
        for scale in 1..=4 {
            let width = icon.width * scale;
            let top_row_alpha: usize = (0..width)
                .map(|x| usize::from(icon.rgba[(x / scale) * 4 + 3]))
                .sum();
            assert_eq!(top_row_alpha, 0, "{id} at {scale}x touches its top row");
        }
    }
    // 8 skies and 7 subjects under 8 skies, at 48 px and four 96 px frames.
    assert_eq!(checked, (8 + 7 * 8) * 5);
}
