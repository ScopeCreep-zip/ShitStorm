//! Golden frames: one per catalog product, the two forecast pages, plus
//! empty, stale, overflow and alert-strip variants, rendered from the
//! labelled synthetic fixture and compared with the reviewed PNGs in `tests/golden/`. Frames are stored at
//! half size (960x540, 2x2 box filter) to keep the repository small; the
//! comparison is on the same reduction and must reach 40 dB PSNR (identical
//! renders compare as infinite).
//!
//! After a deliberate visual change, review the new frames and accept them:
//!
//! ```sh
//! STATION_GOLDEN_UPDATE=1 cargo test -p station-renderer --test render golden
//! ```
//!
//! The legibility test reduces the same frames to 720, 480 and 360 lines
//! and checks text height and contrast survive (04 "Graphics composition").

use super::common::{NOW, assert_only_rotations, fixture, frame, renderer, root};
use station_contracts::Design;
use station_contracts::publication::{Freshness, Publication, Scope, StrategicSignificance};
use station_contracts::scene::{AlertNotice, BlockPlan, PageBody, SourceState};
use station_playout::compile_block;
use station_products::{Station, compile, scene_starts_unix, time_up_next};
use station_renderer::{
    CAPTION_BOTTOM, CAPTION_TOP, HEIGHT, Layout, Renderer, SAFE_LEFT, SAFE_RIGHT, TICKER_BOTTOM,
    TICKER_TOP, TITLE_BOTTOM, TITLE_TOP, WIDTH,
};
use std::path::PathBuf;

const MIN_PSNR_DB: f64 = 40.0;

fn golden_dir() -> PathBuf {
    root().join("crates/renderer/tests/golden")
}

fn compile_fixture(publication: Option<&Publication>, block_offset: u64) -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let block = u64::try_from(fixture().created_unix).unwrap() / 600 + 1 + block_offset;
    let rundown = compile_block(&design, block, block * 600);
    let mut layout = Layout::new(root()).unwrap();
    let plan = compile(
        &design,
        &station,
        &rundown,
        publication,
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    );
    assert_only_rotations(&plan);
    plan
}

/// `plan` with its Up next times as the station fills them: from the plan
/// itself and the block compiled to follow it (docs/08 "Up next times").
fn timed(mut plan: BlockPlan, publication: Option<&Publication>) -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let fps = u64::from(design.flavor.fps);
    let start = plan.block_start_unix + plan.frames() / fps;
    let rundown = compile_block(&design, plan.block_index + 1, start);
    let mut layout = Layout::new(root()).unwrap();
    let next = compile(
        &design,
        &station,
        &rundown,
        publication,
        start.cast_signed(),
        &mut layout,
    );
    let this = plan.clone();
    let unknown = time_up_next(&mut plan, |block, slot| {
        let on = if block == this.block_index {
            &this
        } else {
            &next
        };
        scene_starts_unix(on, slot, fps)
    });
    assert!(unknown.is_empty(), "{unknown:?}");
    plan
}

/// A labelled frame: which page of which plan, and why it is golden.
struct Golden {
    name: String,
    plan: BlockPlan,
    frame: u64,
}

fn page_frame(
    plan: &BlockPlan,
    product: &str,
    pick: impl Fn(&PageBody) -> bool,
    last: bool,
) -> u64 {
    let scene = plan
        .scenes
        .iter()
        .find(|s| s.product_id == product && s.pages.iter().any(|p| pick(&p.body)))
        .unwrap_or_else(|| panic!("no {product} page"));
    let mut pages = scene.pages.iter().filter(|p| pick(&p.body));
    let page = if last {
        pages.next_back()
    } else {
        pages.next()
    }
    .unwrap();
    // Past the opening wipe, inside the page.
    (page.start_frame + 18).min(page.end_frame - 1)
}

fn add(out: &mut Vec<Golden>, name: &str, plan: &BlockPlan, frame: u64) {
    out.push(Golden {
        name: name.to_string(),
        plan: plan.clone(),
        frame,
    });
}

fn has_stale(body: &PageBody) -> bool {
    matches!(body, PageBody::SourceStatus { sources, .. }
        if sources.iter().any(|s| s.state == SourceState::Stale))
}

fn any(_: &PageBody) -> bool {
    true
}

fn not_forecast(body: &PageBody) -> bool {
    !matches!(
        body,
        PageBody::LocalForecast { .. } | PageBody::ExtendedForecast { .. }
    )
}

/// The fixture publication with a scoped bulletin, with stale sources and
/// no conditions, and with more vulnerability cards than fit.
fn variants(live: &Publication) -> [Publication; 3] {
    let mut scoped = live.clone();
    for bulletin in &mut scoped.views.bulletins {
        bulletin.scope = Some(Scope::Enterprise);
        bulletin.issuer = Some("Example CERT (synthetic)".into());
    }
    let mut stale = live.clone();
    stale.views.conditions.clear();
    for health in &mut stale.views.source_health {
        health.freshness = Freshness::Stale;
    }
    let mut overflow = live.clone();
    let template = overflow.views.vulnerabilities[0].clone();
    for n in 0..40 {
        let mut card = template.clone();
        card.cve_id = format!("CVE-2099-{}", 5000 + n);
        overflow.views.vulnerabilities.push(card);
    }
    [scoped, stale, overflow]
}

/// The forecast pages leading the patch slot: the Local Forecast's lines
/// ahead, then the Extended Forecast. In the fixture block the conditions
/// board takes its whole slot, so its now-lines are refused by name there
/// (docs/08 "Conditions board").
fn add_forecasts(out: &mut Vec<Golden>, block: &BlockPlan) {
    let local = |b: &PageBody| matches!(b, PageBody::LocalForecast { .. });
    let extended = |b: &PageBody| matches!(b, PageBody::ExtendedForecast { .. });
    add(
        out,
        "local-forecast",
        block,
        page_frame(block, "patch", local, false),
    );
    add(
        out,
        "extended-forecast",
        block,
        page_frame(block, "patch", extended, false),
    );
}

/// The boards themselves (R04), not only the one-entry detail pages.
fn add_boards(out: &mut Vec<Golden>, overflow_plan: &BlockPlan) {
    let vulnerability_board =
        |b: &PageBody| matches!(b, PageBody::Vulnerabilities { cards } if cards.len() > 1);
    add(
        out,
        "vulnerability-board",
        overflow_plan,
        page_frame(overflow_plan, "vulnerabilities", vulnerability_board, false),
    );
    // In the fixture block the forecast's lines ahead take the patch
    // slot's time after its lead page (docs/08 "Local Forecast by axis");
    // without outlooks or a trend the forecast says nothing ahead and the
    // board airs.
    let mut quiet = fixture();
    quiet.views.conditions.clear();
    quiet.views.kev_trend = None;
    let quiet = compile_fixture(Some(&quiet), 0);
    let patch_board = |b: &PageBody| matches!(b, PageBody::Patches { items } if items.len() > 1);
    add(
        out,
        "patch-board",
        &quiet,
        page_frame(&quiet, "patch", patch_board, false),
    );
}

fn goldens() -> Vec<Golden> {
    let live = fixture();
    let [scoped, stale, overflow] = variants(&live);
    let block = timed(compile_fixture(Some(&live), 0), Some(&live));
    let empty = compile_fixture(None, 0);
    let bulletin = compile_fixture(Some(&scoped), 0);
    let stale_plan = compile_fixture(Some(&stale), 0);
    let overflow_plan = compile_fixture(Some(&overflow), 0);
    let mut out = Vec::new();
    for product in [
        "station-id",
        "conditions",
        "radar",
        "vulnerabilities",
        "patch",
        "consumer",
        "news",
        "up-next",
        "briefing",
    ] {
        // The product's own first page, after the forecast page leading it.
        add(
            &mut out,
            product,
            &block,
            page_frame(&block, product, not_forecast, false),
        );
    }
    add_forecasts(&mut out, &block);
    // With a correction to air, continuity is the correction; without, its
    // own card.
    add(
        &mut out,
        "continuity",
        &empty,
        page_frame(&empty, "continuity", any, false),
    );
    let correction = |b: &PageBody| matches!(b, PageBody::Correction { .. });
    let recap = |b: &PageBody| matches!(b, PageBody::Recap { .. });
    for (name, product, page) in [
        (
            "correction",
            "continuity",
            &correction as &dyn Fn(&PageBody) -> bool,
        ),
        ("briefing-recap", "briefing", &recap),
    ] {
        add(
            &mut out,
            name,
            &block,
            page_frame(&block, product, page, false),
        );
    }
    // The feature slot airs one mode per block; each mode is its product.
    let design = Design::load(&root()).unwrap();
    for offset in 0..design.flavor.feature_rotation.len() as u64 {
        let plan = compile_fixture(Some(&live), offset);
        let slot = plan
            .scenes
            .iter()
            .find(|s| design.flavor.slots[s.slot_index].product_id == "feature")
            .unwrap();
        let name = slot.product_id.clone();
        // A mode with nothing to show airs a fallback in its turn; the
        // goldens are of each product's own pages.
        if slot.fallback.is_some() || out.iter().any(|g| g.name == name) {
            continue;
        }
        let at = page_frame(&plan, &name, any, false);
        add(&mut out, &name, &plan, at);
    }
    let is_bulletin = |b: &PageBody| matches!(b, PageBody::Bulletin { .. });
    let host = bulletin
        .scenes
        .iter()
        .find(|s| s.pages.iter().any(|p| is_bulletin(&p.body)))
        .expect("the scoped bulletin airs")
        .product_id
        .clone();
    add(
        &mut out,
        "bulletin",
        &bulletin,
        page_frame(&bulletin, &host, is_bulletin, false),
    );
    // The strategic outlook airs under the slot's own id, `feature`.
    if !out.iter().any(|g| g.name == "feature") {
        let mut strategic = live.clone();
        strategic.views.conditions[0].strategic_significance = StrategicSignificance::Realized;
        let base = u64::try_from(live.created_unix).unwrap() / 600 + 1;
        let modes = &design.flavor.feature_rotation;
        let offset = (0..modes.len() as u64)
            .find(|o| {
                modes[usize::try_from((base + o) % modes.len() as u64).unwrap()] == "strategic"
            })
            .unwrap();
        let plan = compile_fixture(Some(&strategic), offset);
        add(
            &mut out,
            "feature",
            &plan,
            page_frame(&plan, "feature", any, false),
        );
    }
    add(
        &mut out,
        "empty-conditions",
        &empty,
        page_frame(&empty, "conditions", any, false),
    );
    add(
        &mut out,
        "empty-news",
        &empty,
        page_frame(&empty, "news", any, false),
    );
    add(
        &mut out,
        "stale-conditions",
        &stale_plan,
        page_frame(&stale_plan, "conditions", has_stale, false),
    );
    add(
        &mut out,
        "overflow-vulnerabilities",
        &overflow_plan,
        page_frame(&overflow_plan, "vulnerabilities", any, true),
    );
    add_boards(&mut out, &overflow_plan);
    // Without a correction the strip carries only the alert.
    let mut quiet = live.clone();
    quiet.views.corrections.clear();
    let mut alert = compile_fixture(Some(&quiet), 0);
    alert.alert = Some(AlertNotice {
        bulletin_id: "syn-bul-1".into(),
        scope: Scope::Enterprise,
        headline: "Example CERT urges an immediate update of Example Corp Edge Gateway".into(),
        issuer: "Example CERT (synthetic)".into(),
        expires_unix: NOW + 86_400 * 365 * 100,
        from_frame: 0,
        credit_ids: vec!["cert".into()],
    });
    add(
        &mut out,
        "alert-strip",
        &alert,
        page_frame(&alert, "radar", any, false),
    );
    out
}

fn draw(renderer: &mut Renderer, golden: &Golden) -> Vec<u8> {
    let now = golden.plan.block_start_unix.cast_signed() + (golden.frame / 30).cast_signed();
    frame(renderer, &golden.plan, golden.frame, None, now)
}

/// Area-average resample of an RGBA frame to `w` x `h`, as RGB.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "frame coordinates and 8-bit channel means are small and positive"
)]
fn reduce(frame: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (sx, sy) = (WIDTH as f64 / w as f64, HEIGHT as f64 / h as f64);
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let (y0, y1) = (y as f64 * sy, (y + 1) as f64 * sy);
        for x in 0..w {
            let (x0, x1) = (x as f64 * sx, (x + 1) as f64 * sx);
            let mut sum = [0f64; 3];
            let mut area = 0f64;
            for py in y0.floor() as usize..(y1.ceil() as usize).min(HEIGHT) {
                let wy = (y1.min(py as f64 + 1.0) - y0.max(py as f64)).max(0.0);
                for px in x0.floor() as usize..(x1.ceil() as usize).min(WIDTH) {
                    let wx = (x1.min(px as f64 + 1.0) - x0.max(px as f64)).max(0.0);
                    let at = (py * WIDTH + px) * 4;
                    for c in 0..3 {
                        sum[c] += f64::from(frame[at + c]) * wx * wy;
                    }
                    area += wx * wy;
                }
            }
            for c in 0..3 {
                out[(y * w + x) * 3 + c] = (sum[c] / area).round() as u8;
            }
        }
    }
    out
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mse = a
        .iter()
        .zip(b)
        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
        .sum::<f64>()
        / f64::from(u32::try_from(a.len()).unwrap());
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

fn to_rgba(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect()
}

#[test]
fn every_product_matches_its_reviewed_golden_frame() {
    let update = std::env::var_os("STATION_GOLDEN_UPDATE").is_some();
    let mut renderer = renderer();
    let (w, h) = (WIDTH / 2, HEIGHT / 2);
    let goldens = goldens();
    let design = Design::load(&root()).unwrap();
    // Every catalog product has a golden frame.
    for product in &design.catalog.products {
        assert!(
            goldens.iter().any(|g| g.name == product.id),
            "no golden frame for {}",
            product.id
        );
    }
    std::fs::create_dir_all(golden_dir()).unwrap();
    let mut failures = Vec::new();
    for golden in &goldens {
        let small = reduce(&draw(&mut renderer, golden), w, h);
        let path = golden_dir().join(format!("{}.png", golden.name));
        if update {
            let mut pixmap =
                tiny_skia::Pixmap::new(u32::try_from(w).unwrap(), u32::try_from(h).unwrap())
                    .unwrap();
            pixmap.data_mut().copy_from_slice(&to_rgba(&small));
            pixmap.save_png(&path).unwrap();
            continue;
        }
        let stored = tiny_skia::Pixmap::load_png(&path).unwrap_or_else(|e| {
            panic!("{}: {e}; run with STATION_GOLDEN_UPDATE=1", path.display())
        });
        let stored: Vec<u8> = stored
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        let db = psnr(&small, &stored);
        if db < MIN_PSNR_DB {
            failures.push(format!("{}: {db:.1} dB", golden.name));
        }
    }
    assert!(failures.is_empty(), "golden frames differ: {failures:?}");
}

/// WCAG relative luminance of an 8-bit sRGB colour.
fn luminance(p: &[u8]) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
}

/// Contrast between a region's ground (its most common colour) and its
/// strongest ink after reduction: text that blurs into its ground fails.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "region bounds are scaled frame coordinates"
)]
fn contrast(rgb: &[u8], w: usize, h: usize, (x0, x1, y0, y1): (i32, i32, i32, i32)) -> f64 {
    let scale = h as f64 / HEIGHT as f64;
    let at = |v: i32| (f64::from(v) * scale).round() as usize;
    let mut counts = std::collections::HashMap::new();
    let mut pixels = Vec::new();
    for y in at(y0)..at(y1).min(h) {
        for x in at(x0)..at(x1).min(w) {
            let p = &rgb[(y * w + x) * 3..][..3];
            *counts.entry([p[0], p[1], p[2]]).or_insert(0usize) += 1;
            pixels.push(p);
        }
    }
    let ground = counts
        .iter()
        .max_by_key(|(_, n)| **n)
        .map(|(c, _)| *c)
        .unwrap();
    let lg = luminance(&ground);
    pixels
        .iter()
        .map(|p| {
            let l = luminance(p);
            (l.max(lg) + 0.05) / (l.min(lg) + 0.05)
        })
        .fold(1.0, f64::max)
}

#[test]
fn text_stays_legible_down_to_360_lines() {
    let mut renderer = renderer();
    let goldens = goldens();
    let mut drawn: Vec<(String, Vec<u8>)> = Vec::new();
    for golden in goldens
        .iter()
        .filter(|g| ["conditions", "news", "vulnerabilities"].contains(&g.name.as_str()))
    {
        let mut plan = golden.plan.clone();
        plan.ticker = vec!["Synthetic ticker entry - Example Source".into()];
        let now = plan.block_start_unix.cast_signed();
        drawn.push((
            golden.name.clone(),
            frame(
                &mut renderer,
                &plan,
                golden.frame,
                Some("Synthetic caption text for the band."),
                now,
            ),
        ));
    }
    let smallest = renderer.smallest_text_px().unwrap();
    for (w, h) in [(1920, 1080), (1280, 720), (854, 480), (640, 360)] {
        let scale = f64::from(u32::try_from(h).unwrap()) / 1080.0;
        // The smallest type keeps at least 10 lines of pixels: enough for a
        // cap height that reads on a phone at 360p.
        assert!(
            f64::from(smallest) * scale >= 10.0,
            "{smallest} px type is {:.1} px at {h} lines",
            f64::from(smallest) * scale
        );
        for (name, frame) in &drawn {
            let small = reduce(frame, w, h);
            for (what, region, min) in [
                (
                    "title",
                    (SAFE_LEFT + 260, SAFE_LEFT + 900, TITLE_TOP, TITLE_BOTTOM),
                    4.5,
                ),
                (
                    "caption",
                    (
                        SAFE_LEFT + 8,
                        SAFE_RIGHT - 8,
                        CAPTION_TOP + 8,
                        CAPTION_BOTTOM - 8,
                    ),
                    7.0,
                ),
                (
                    "ticker",
                    (SAFE_LEFT, SAFE_RIGHT, TICKER_TOP + 16, TICKER_BOTTOM - 16),
                    4.5,
                ),
            ] {
                let ratio = contrast(&small, w, h, region);
                assert!(
                    ratio >= min,
                    "{name} {what} at {h} lines: contrast {ratio:.1}"
                );
            }
        }
    }
}
