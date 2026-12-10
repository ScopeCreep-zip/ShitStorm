//! Reduced motion, the alert strip, page validation and trend gaps.

use super::common::{
    NOW, fixture_plan, frame, ink, pixel, region, renderer, scratch, single_page_plan,
    wipe_page_start,
};
use station_contracts::publication::{KevDay, KevTrend, NewsItem, Scope};
use station_contracts::scene::{AlertNotice, PageBody};
use station_products::PageCheck;
use station_renderer::canvas::ALERT_RED;
use station_renderer::{
    CAPTION_BOTTOM, CAPTION_TOP, PANEL_BOTTOM, Renderer, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM,
    STRIP_TOP, TICKER_BOTTOM, TICKER_TOP, TITLE_TOP, WIDTH, WIPE_FRAMES,
};
use std::fs;

fn reduced_motion_renderer() -> Renderer {
    let dir = scratch("reduced-motion");
    fs::write(
        dir.join("config/station.json"),
        r#"{"name":"Test Station","tagline":"Synthetic.","timezone":"UTC","reduced_motion":true}"#,
    )
    .unwrap();
    let renderer = Renderer::new(&dir).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    renderer
}

#[test]
fn reduced_motion_cuts_between_pages_and_pages_the_ticker() {
    let plan = fixture_plan(0, true);
    let mut still = reduced_motion_renderer();
    // A later page of a wipe product, which otherwise opens with the wipe.
    let start = wipe_page_start(&plan);
    let body = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, TITLE_TOP, PANEL_BOTTOM);
    // The first frame of the page is already the settled page: a cut.
    let first = body(&frame(&mut still, &plan, start, None, NOW));
    let settled = body(&frame(&mut still, &plan, start + WIPE_FRAMES, None, NOW));
    assert!(first == settled, "reduced motion wiped");

    // The ticker holds still within a page and changes between pages.
    let (y0, y1) = (TICKER_TOP + 24, TICKER_BOTTOM - 24);
    let ticker = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, y0, y1);
    let a = ticker(&frame(&mut still, &plan, 0, None, NOW));
    let b = ticker(&frame(&mut still, &plan, 1, None, NOW));
    let c = ticker(&frame(&mut still, &plan, 6 * 30, None, NOW));
    assert!(a == b, "the paged ticker moved between frames");
    assert!(a != c, "the paged ticker never turned the page");
}

fn alert() -> AlertNotice {
    AlertNotice {
        bulletin_id: "b-1".into(),
        scope: Scope::Enterprise,
        headline: "Example agency urges an immediate update of Example Gateway".into(),
        issuer: "Example CERT (synthetic)".into(),
        expires_unix: NOW + 3600,
        from_frame: 300,
        credit_ids: vec!["cert".into()],
    }
}

#[test]
fn alert_strip_shows_from_its_frame_with_its_scope_and_never_over_captions() {
    let mut renderer = renderer();
    let mut plan = fixture_plan(0, true);
    plan.alert = Some(alert());
    let strip = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, STRIP_TOP, STRIP_BOTTOM);
    let captions = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, CAPTION_TOP, CAPTION_BOTTOM);
    let mut without = plan.clone();
    without.alert = None;
    // Find a frame where the strip shows an alert part: red tag field.
    let red_at = |f: &[u8]| {
        pixel(
            f,
            usize::try_from(SAFE_LEFT).unwrap() + 20,
            usize::try_from(STRIP_TOP + 20).unwrap(),
        ) == ALERT_RED
    };
    let before = frame(&mut renderer, &plan, 299, Some("A caption."), NOW);
    assert!(!red_at(&before), "the alert showed before its frame");
    let shown = (300..300 + 12 * 30)
        .step_by(30)
        .map(|f| (f, frame(&mut renderer, &plan, f, Some("A caption."), NOW)))
        .find(|(_, out)| red_at(out))
        .expect("an alert part appears within two strip cycles");
    let bare = frame(&mut renderer, &without, shown.0, Some("A caption."), NOW);
    assert!(strip(&shown.1) != strip(&bare));
    assert!(
        captions(&shown.1) == captions(&bare),
        "the strip covered captions"
    );
    // Scope is part of the strip text.
    assert!(
        ink(
            &shown.1,
            SAFE_LEFT + 200,
            SAFE_RIGHT - 16,
            STRIP_TOP + 4,
            STRIP_BOTTOM - 6
        ) > 500
    );
    // An expired notice is not shown.
    let expired = frame(&mut renderer, &plan, shown.0, None, NOW + 3600);
    assert!(!red_at(&expired));
}

fn check(renderer: &mut Renderer, title: &str, body: PageBody, credits: &[&str]) -> Vec<String> {
    let plan = single_page_plan(title, body, credits, None);
    let scene = &plan.scenes[0];
    let page = PageCheck {
        block_start_unix: plan.block_start_unix,
        product_id: &scene.product_id,
        template: "news.headlines",
        fallback: None,
        pages: &scene.pages,
        page_index: 0,
        correction_strip: false,
        credits: &[],
    };
    renderer.validate(&page)
}

fn news(title: &str) -> PageBody {
    PageBody::News {
        items: vec![NewsItem {
            story_id: "s".into(),
            title: title.into(),
            cve_ids: vec![],
            published_unix: Some(NOW),
            credit_ids: vec!["wire".into()],
            overflow_credit_ids: vec![],
            unconfirmed: None,
        }],
    }
}

#[test]
fn validation_reports_cut_text_missing_glyphs_and_hidden_credits() {
    let mut renderer = renderer();
    let fine = check(
        &mut renderer,
        "Headlines",
        news("Example vendor fixes a flaw."),
        &["Example Wire"],
    );
    assert!(fine.is_empty(), "{fine:?}");

    let long = "Example vendor fixes a flaw in its gateway. ".repeat(30);
    let cut = check(&mut renderer, "Headlines", news(&long), &["Example Wire"]);
    assert!(cut.iter().any(|r| r.contains("does not fit")), "{cut:?}");

    let glyph = check(
        &mut renderer,
        "Headlines",
        news("Example \u{1F600} report"),
        &["Example Wire"],
    );
    assert!(glyph.iter().any(|r| r.contains("glyph")), "{glyph:?}");

    let names: Vec<String> = (0..20)
        .map(|i| format!("Example Source Number {i} (synthetic)"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let hidden = check(
        &mut renderer,
        "Headlines",
        news("Example vendor fixes a flaw."),
        &names,
    );
    assert!(
        hidden.iter().any(|r| r.contains("credits not shown")),
        "{hidden:?}"
    );
}

#[test]
fn trend_days_without_a_complete_count_are_gaps_not_zero() {
    let mut renderer = renderer();
    let day = |date: &str, additions: u32, complete: bool| KevDay {
        date: date.into(),
        additions,
        complete,
    };
    let trend = |days: Vec<KevDay>| PageBody::Trend {
        trend: KevTrend {
            days,
            last_7_days: 3,
            previous_7_days: 1,
            catalog_total: 100,
            credit_ids: vec!["kev".into()],
        },
    };
    let draw = |renderer: &mut Renderer, body: PageBody| {
        let mut plan = single_page_plan("Weekly trends", body, &["Example KEV"], None);
        plan.scenes[0].product_id = "trends".into();
        plan.scenes[0].template = "trend.chart".into();
        frame(renderer, &plan, 10, None, NOW)
    };
    // 2099-01-02 is missing from the list and 2099-01-03 is incomplete:
    // both draw a no-data slot, unlike a counted zero.
    let gaps = draw(
        &mut renderer,
        trend(vec![
            day("2099-01-01", 1, true),
            day("2099-01-03", 0, false),
            day("2099-01-04", 2, true),
        ]),
    );
    let zeros = draw(
        &mut renderer,
        trend(vec![
            day("2099-01-01", 1, true),
            day("2099-01-02", 0, true),
            day("2099-01-03", 0, true),
            day("2099-01-04", 2, true),
        ]),
    );
    // Four calendar slots either way; the middle two differ.
    let slot = |f: &[u8], index: i32| {
        let (left, width) = (218 + index * 393, 393);
        region(f, left + 20, left + width - 20, 290, 560)
    };
    assert!(slot(&gaps, 0) == slot(&zeros, 0));
    assert!(
        slot(&gaps, 1) != slot(&zeros, 1),
        "a missing day drew as zero"
    );
    assert!(
        slot(&gaps, 2) != slot(&zeros, 2),
        "an incomplete day drew as zero"
    );
}

/// 04 "Graphics composition": text and graphics stay inside the 5% title
/// safe area (x96-1824, y54-1026); only the full-bleed background reaches
/// the frame edge. The full-screen bulletin's red field is its background.
#[test]
fn nothing_but_the_background_is_drawn_outside_title_safe() {
    let mut renderer = renderer();
    let background = renderer.background().to_vec();
    let mut plans = vec![fixture_plan(0, true), fixture_plan(0, false)];
    let mut alerted = plans[0].clone();
    alerted.alert = Some(alert());
    plans.push(alerted);
    for plan in &plans {
        for scene in &plan.scenes {
            for page in &scene.pages {
                if matches!(page.body, PageBody::Bulletin { .. }) {
                    continue;
                }
                for at in [page.start_frame, page.start_frame + WIPE_FRAMES + 1] {
                    let out = frame(
                        &mut renderer,
                        plan,
                        at.min(page.end_frame - 1),
                        Some("A caption."),
                        NOW + 400,
                    );
                    for (index, (a, b)) in out
                        .chunks_exact(4)
                        .zip(background.chunks_exact(4))
                        .enumerate()
                    {
                        let (x, y) = (index % WIDTH, index / WIDTH);
                        let inside = (96..1824).contains(&x) && (54..1026).contains(&y);
                        assert!(
                            inside || a == b,
                            "{} page `{}` drew at {x},{y} outside title-safe",
                            scene.product_id,
                            page.title
                        );
                    }
                }
            }
        }
    }
}
