//! Reduced motion, the alert strip, page validation and trend gaps.

use super::common::{
    NOW, fixture_plan, frame, ink, later_page_start, pixel, reduced_motion_renderer, region,
    renderer, single_page_plan,
};
use station_contracts::publication::{KevDay, KevTrend, NewsItem, Scope};
use station_contracts::scene::{AlertNotice, PageBody};
use station_products::PageCheck;
use station_renderer::canvas::{ALERT_RED, WHITE};
use station_renderer::{
    CAPTION_BOTTOM, CAPTION_TOP, PANEL_BOTTOM, Renderer, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM,
    STRIP_TOP, TICKER_BOTTOM, TICKER_TOP, TITLE_TOP, WIDTH,
};

#[test]
fn reduced_motion_cuts_between_pages_and_pages_the_ticker() {
    let plan = fixture_plan(0, true);
    let mut still = reduced_motion_renderer();
    let start = later_page_start(&plan);
    let body = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, TITLE_TOP, PANEL_BOTTOM);
    // The first frame of the page is already the settled page: a cut.
    let first = body(&frame(&mut still, &plan, start, None, NOW));
    let settled = body(&frame(&mut still, &plan, start + 15, None, NOW));
    assert!(first == settled, "reduced motion moved the page");

    // The ticker holds still within a page and changes between pages,
    // including when the line would otherwise be crawling.
    let (y0, y1) = (TICKER_TOP + 12, TICKER_BOTTOM - 8);
    let ticker = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, y0, y1);
    let start = ticker(&frame(&mut still, &plan, 0, None, NOW));
    let next = ticker(&frame(&mut still, &plan, 1, None, NOW));
    let turned = ticker(&frame(&mut still, &plan, 6 * 30, None, NOW));
    assert!(start == next, "the paged ticker moved between frames");
    assert!(start != turned, "the paged ticker never turned the page");
    let crawl = 30 * 30;
    let crawl_start = ticker(&frame(&mut still, &plan, crawl, None, NOW));
    let crawl_next = ticker(&frame(&mut still, &plan, crawl + 1, None, NOW));
    assert!(crawl_start == crawl_next, "the reduced-motion line crawled");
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
    // The fixture's correction is one sentence wider than the strip, so
    // its part lasts until it has moved past (docs/08 "Correction strip").
    let shown = (300..300 + 40 * 30)
        .step_by(30)
        .map(|f| (f, frame(&mut renderer, &plan, f, Some("A caption."), NOW)))
        .find(|(_, out)| red_at(out))
        .expect("an alert part follows the correction's");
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

#[test]
fn the_caption_draws_only_inside_its_band_and_clear_of_its_border() {
    let mut renderer = renderer();
    // The longest caption the band takes: one more word does not fit.
    let mut caption = String::from("An");
    while renderer.caption_fits(&format!("{caption} exploitation")) {
        caption.push_str(" exploitation");
    }
    assert!(!renderer.caption_fits(&format!("{caption} watch on CVE-2099-0001.")));
    let plan = fixture_plan(0, true);
    let at = 100;
    let bare = frame(&mut renderer, &plan, at, None, NOW);
    let shown = frame(&mut renderer, &plan, at, Some(&caption), NOW);
    let mut lettering = (i32::MAX, i32::MIN);
    for (index, (a, b)) in bare.chunks(4).zip(shown.chunks(4)).enumerate() {
        if a == b {
            continue;
        }
        let (x, y) = (
            i32::try_from(index % WIDTH).unwrap(),
            i32::try_from(index / WIDTH).unwrap(),
        );
        assert!(
            (SAFE_LEFT..SAFE_RIGHT).contains(&x) && (CAPTION_TOP..CAPTION_BOTTOM).contains(&y),
            "the caption drew at {x},{y}, outside its band"
        );
        if b[..3] == WHITE {
            lettering = (lettering.0.min(y), lettering.1.max(y));
        }
    }
    let (top, bottom) = lettering;
    assert!(
        top >= CAPTION_TOP + 12 && bottom < CAPTION_BOTTOM - 12,
        "caption lettering spans rows {top}-{bottom} of the {CAPTION_TOP}-{CAPTION_BOTTOM} band"
    );
}

/// A statement wider than the strip is one part that moves left a few
/// pixels a frame until its end shows; it is never cut into line-sized
/// fragments that replace each other.
#[test]
fn a_long_correction_statement_moves_whole_and_is_not_cut_into_parts() {
    let mut renderer = renderer();
    let mut plan = fixture_plan(0, true);
    let long = "CVE-2099-0001: CVSS 3.1 9.8 (CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H/E:U/RL:O/RC:C), \
                as published by Example CNA (synthetic) on 2 January 2099 for Example Gateway";
    for page in plan.scenes.iter_mut().flat_map(|s| &mut s.pages) {
        if let PageBody::Correction { item } = &mut page.body {
            item.withdrawn = long.into();
        }
    }
    let routine = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .find(|p| !matches!(p.body, PageBody::Correction { .. } | PageBody::Ident { .. }))
        .unwrap()
        .start_frame;
    let x0 = SAFE_LEFT + 400;
    let mut column = |f: u64, shift: i32| {
        let out = frame(&mut renderer, &plan, f, None, NOW);
        region(
            &out,
            x0 + shift,
            SAFE_RIGHT - 40 + shift,
            STRIP_TOP + 4,
            STRIP_BOTTOM - 6,
        )
    };
    // Find a frame where the strip is moving.
    let mut moving = None;
    for f in (routine..routine + 30 * 30).step_by(10) {
        if column(f, 0) != column(f + 1, 0) {
            moving = Some(f);
            break;
        }
    }
    let moving = moving.expect("the long statement moves");
    // One frame later the same line stands 4 px further left (120 px/s
    // at 30 fps): the statement continues, it is not replaced.
    assert!(
        column(moving + 1, 0) == column(moving, 4),
        "the strip jumped to another fragment"
    );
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
            display: None,
            kicker: None,
            product: None,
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
                for at in [page.start_frame, page.start_frame + 16] {
                    let out = frame(
                        &mut renderer,
                        plan,
                        at.min(page.end_frame - 1),
                        Some("A caption."),
                        NOW + 400,
                    );
                    for (index, (a, b)) in out
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(background.as_chunks::<4>().0)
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
