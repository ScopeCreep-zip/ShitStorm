use super::common::{
    NOW, assert_opaque, fixture_plan, frame, ink, later_page_start, pixel, reduced_motion_renderer,
    region, renderer, root,
};
use station_contracts::media::FRAME_WIDTH;
use station_contracts::publication::{CurrentCondition, ThreatOutlook};
use station_contracts::scene::PageBody;
use station_renderer::canvas::LOOP_TICKS;
use station_renderer::{
    CAPTION_BOTTOM, CAPTION_TOP, CLOCK_LEFT, CREDITS_BOTTOM, CREDITS_TOP, PANEL_BOTTOM, PANEL_TOP,
    SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM, STRIP_TOP, TICKER_BOTTOM, TICKER_PIXELS_PER_SECOND,
    TICKER_TOP, TITLE_BOTTOM, TITLE_TOP, WIDTH, active_correction, current_status, outlook_status,
};

#[test]
fn whole_fixture_block_renders_every_page_with_chrome_credits_and_ticker() {
    let mut renderer = renderer();
    let mut pages = 0;
    let mut margins_reference: Option<[Vec<u8>; 2]> = None;
    for (offset, live) in [(0, true), (1, true), (2, true), (0, false)] {
        let plan = fixture_plan(offset, live);
        // While a correction strip is up, a local page's note moves to the
        // footer's first line.
        let strip = active_correction(&plan).is_some();
        for scene in &plan.scenes {
            for page in &scene.pages {
                let at = page.start_frame + (page.end_frame - page.start_frame) / 2;
                let out = frame(
                    &mut renderer,
                    &plan,
                    at,
                    None,
                    plan.block_start_unix.cast_signed() + (at / 30).cast_signed(),
                );
                assert_opaque(&out);
                let name = format!("{} / {}", scene.product_id, page.title);
                // Title text in the title band.
                assert!(
                    ink(
                        &out,
                        SAFE_LEFT + 100,
                        CLOCK_LEFT - 8,
                        TITLE_TOP + 8,
                        TITLE_BOTTOM - 8
                    ) > 1500,
                    "{name}: title"
                );
                // Station bug and clock.
                assert!(
                    ink(
                        &out,
                        CLOCK_LEFT + 8,
                        SAFE_RIGHT - 8,
                        TITLE_TOP + 8,
                        TITLE_BOTTOM - 8
                    ) > 800,
                    "{name}: bug"
                );
                // Crawl in the lower display line.
                assert!(
                    ink(
                        &out,
                        SAFE_LEFT,
                        SAFE_RIGHT,
                        TICKER_TOP + 8,
                        TICKER_BOTTOM - 8
                    ) > 1500,
                    "{name}: ticker"
                );
                // Body content inside the panel.
                assert!(
                    ink(
                        &out,
                        SAFE_LEFT + 8,
                        SAFE_RIGHT - 8,
                        PANEL_TOP + 8,
                        PANEL_BOTTOM - 8
                    ) > 4000,
                    "{name}: body"
                );
                // Credits line in the credits band for every sourced page.
                let credit_ink = ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, CREDITS_TOP + 4, 820);
                if matches!(page.body, PageBody::Ident { .. }) {
                    // A title card has no footer at all.
                } else if page.credits.is_empty() {
                    if !strip {
                        assert_eq!(credit_ink, 0, "{name}: local page shows no credit line");
                    }
                } else {
                    assert!(credit_ink > 600, "{name}: credits");
                    assert!(page.as_of_unix.is_some(), "{name}: as-of");
                    assert!(
                        ink(&out, 1200, SAFE_RIGHT - 8, 822, CREDITS_BOTTOM - 2) > 300,
                        "{name}: as-of line"
                    );
                }
                // Nothing is drawn outside the title-safe area except the
                // full-bleed ticker band; the margins are the same frame on
                // every page. The exceptional bulletin (R06) is the one
                // full-screen layout: its whole background is red.
                if !matches!(page.body, PageBody::Bulletin { .. }) {
                    let margins = [
                        region(&out, 0, SAFE_LEFT, 0, TICKER_TOP),
                        region(&out, 0, FRAME_WIDTH.cast_signed(), 0, TITLE_TOP),
                    ];
                    let reference = margins_reference.get_or_insert_with(|| margins.clone());
                    assert!(*reference == margins, "{name}: drew in the margins");
                }
                // The margin is bare background: one flat colour per row.
                assert_eq!(ink(&out, 0, SAFE_LEFT, 300, 301), 0, "{name}: left margin");
                pages += 1;
            }
        }
    }
    assert!(pages > 60, "{pages}");
}

#[test]
fn same_inputs_give_identical_bytes() {
    let plan = fixture_plan(0, true);
    let caption = Some("Synthetic caption text.");
    let mut first = renderer();
    let mut second = renderer();
    for at in [0u64, 240, 245, 1800, 9_000, 14_400, 17_999] {
        let now = plan.block_start_unix.cast_signed() + (at / 30).cast_signed();
        let a = frame(&mut first, &plan, at, caption, now);
        let b = frame(&mut second, &plan, at, caption, now);
        assert!(a == b, "frame {at} differs between renderers");
    }
    // The cache does not change the picture: revisit after other pages.
    let before = frame(&mut first, &plan, 300, None, NOW);
    for at in (0..18_000).step_by(1_500) {
        frame(&mut first, &plan, at, None, NOW);
    }
    assert!(
        before == frame(&mut first, &plan, 300, None, NOW),
        "cache eviction changed a frame"
    );
    // And a recompiled, equal plan draws the same frame from the cache.
    let again = fixture_plan(0, true);
    assert_eq!(plan, again);
    let rendered = first.pages_rendered();
    assert!(before == frame(&mut first, &again, 300, None, NOW));
    assert_eq!(first.pages_rendered(), rendered);
}

#[test]
fn static_page_is_cached_across_frames() {
    let plan = fixture_plan(0, true);
    let mut renderer = renderer();
    let scene = &plan.scenes[1];
    for at in scene.start_frame..scene.start_frame + 60 {
        frame(&mut renderer, &plan, at, None, NOW);
    }
    // The conditions page alone: a cut needs no other page.
    assert_eq!(renderer.pages_rendered(), 1);
}

#[test]
fn ticker_crawls_continuously_across_scene_and_block_changes() {
    let plan = fixture_plan(0, true);
    let mut renderer = renderer();
    let (y0, y1) = (TICKER_TOP + 12, TICKER_BOTTOM - 8);
    // 150 px/s at 30 fps is 5 px a frame.
    let shift = i32::try_from(TICKER_PIXELS_PER_SECOND / 30).unwrap();
    let mut line = |plan: &_, at: u64| {
        let out = frame(&mut renderer, plan, at, None, NOW);
        (
            region(&out, SAFE_LEFT, SAFE_RIGHT, y0, y1),
            region(&out, SAFE_LEFT + shift, SAFE_RIGHT, y0, y1),
            region(&out, SAFE_LEFT, SAFE_RIGHT - shift, y0, y1),
        )
    };
    // Every frame moves the line one step on: across each slot (scene)
    // boundary, and well inside the block, so it never holds or pages.
    let mut starts: Vec<u64> = plan.scenes.iter().skip(1).map(|s| s.start_frame).collect();
    starts.extend([1_000, 9_000, 17_000]);
    for start in starts {
        let mut previous = line(&plan, start - 4);
        for at in start - 3..start + 4 {
            let next = line(&plan, at);
            assert!(
                previous.1 == next.2,
                "crawl jumped between frames {} and {at}",
                at - 1
            );
            assert!(previous.0 != next.0, "crawl held at frame {at}");
            previous = next;
        }
    }
    // Same ticker in the next block, which starts as this one ends: the
    // crawl runs straight on.
    let block_frames = plan.frames();
    let mut next = plan.clone();
    next.block_index += 1;
    next.block_start_unix += block_frames / 30;
    let before = line(&plan, block_frames - 1);
    let after = line(&next, 0);
    assert!(before.1 == after.2);
}

#[test]
fn clock_shows_wall_time_and_changes_only_the_bug_box() {
    let plan = fixture_plan(0, true);
    let mut renderer = renderer();
    let a = frame(&mut renderer, &plan, 900, None, NOW);
    let b = frame(&mut renderer, &plan, 900, None, NOW + 1);
    assert!(a != b);
    let differing: Vec<usize> = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, _)| i)
        .collect();
    assert_ne!(differing, [] as [usize; 0]);
    for index in differing {
        let (x, y) = (
            i32::try_from(index % WIDTH).unwrap(),
            i32::try_from(index / WIDTH).unwrap(),
        );
        assert!(
            (CLOCK_LEFT..SAFE_RIGHT).contains(&x) && (TITLE_TOP..TITLE_BOTTOM).contains(&y),
            "pixel {x},{y} changed"
        );
    }
}

#[test]
fn caption_band_sits_above_the_ticker_and_covers_no_content() {
    let plan = fixture_plan(0, true);
    let mut renderer = renderer();
    let at = plan.scenes[3].start_frame + 100;
    let plain = frame(&mut renderer, &plan, at, None, NOW);
    // The longest caption narration produces: a part that just fits.
    let long = station_narration::caption::split(&"Synthetic caption ".repeat(30), &mut renderer)
        .remove(0);
    for caption in ["Short synthetic caption.", long.as_str(), ""] {
        let captioned = frame(&mut renderer, &plan, at, Some(caption), NOW);
        assert_opaque(&captioned);
        for (index, (a, b)) in plain
            .as_chunks::<{ WIDTH * 4 }>()
            .0
            .iter()
            .zip(captioned.as_chunks::<{ WIDTH * 4 }>().0)
            .enumerate()
        {
            let inside = (CAPTION_TOP..CAPTION_BOTTOM).contains(&i32::try_from(index).unwrap());
            if !inside {
                assert!(a == b, "caption changed row {index}");
            }
        }
        // The band itself is black with a border, inside the safe area.
        assert_eq!(pixel(&captioned, 960, CAPTION_TOP as usize + 6), [0, 0, 0]);
        if !caption.is_empty() {
            assert!(
                ink(
                    &captioned,
                    SAFE_LEFT + 8,
                    SAFE_RIGHT - 8,
                    CAPTION_TOP + 6,
                    CAPTION_BOTTOM - 6
                ) > 1000
            );
        }
    }
    const { assert!(CAPTION_TOP >= PANEL_BOTTOM && CAPTION_BOTTOM <= TICKER_TOP) };
}

/// Captions are split upstream with the band's own measurement, so every
/// part fits whole and nothing is ever cut or elided here.
#[test]
fn caption_parts_fit_the_band_whole_and_an_overflow_is_a_bug() {
    let mut renderer = renderer();
    let text = "Example Corp says the flaw lets a remote attacker run code, and that \
                a fixed version is available; administrators should update now. "
        .repeat(4);
    assert!(!renderer.caption_fits(&text));
    let parts = station_narration::caption::split(&text, &mut renderer);
    assert!(parts.len() >= 2);
    assert_eq!(
        parts.join(" "),
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let plan = fixture_plan(0, true);
    for part in &parts {
        assert!(renderer.caption_fits(part), "{part}");
        assert!(!part.contains('\u{2026}'));
        frame(&mut renderer, &plan, 100, Some(part), NOW);
    }
    assert_eq!(renderer.caption_overflows(), 0);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "caption overflows the band")]
fn an_overflowing_caption_stops_debug_builds() {
    use super::common::single_page_plan;
    let mut renderer = renderer();
    let plan = single_page_plan(
        "Synthetic",
        PageBody::Ident {
            tagline: "A".into(),
        },
        &[],
        None,
    );
    let long = "word ".repeat(80);
    frame(&mut renderer, &plan, 10, Some(&long), NOW);
}

#[test]
fn pages_change_by_a_cut_never_mixing_two_pages() {
    let plan = fixture_plan(0, true);
    let mut renderer = renderer();
    // Title, body and credits; the clock is held by a fixed wall time. The
    // correction strip is the block's overlay, not the page: it moves on
    // its own clock (a long statement pans).
    let page = |f: &[u8]| {
        [
            region(f, SAFE_LEFT, SAFE_RIGHT, TITLE_TOP, STRIP_TOP),
            region(f, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM, CREDITS_BOTTOM),
        ]
    };
    let start = later_page_start(&plan);
    let old = page(&frame(&mut renderer, &plan, start - 1, None, NOW));
    let first = page(&frame(&mut renderer, &plan, start, None, NOW));
    // A whole icon loop later, so a looped icon is at the same frame.
    let settled = page(&frame(
        &mut renderer,
        &plan,
        start + 4 * LOOP_TICKS,
        None,
        NOW,
    ));
    assert!(old != first, "the page did not change");
    assert!(
        first == settled,
        "the first frame of a page is not the whole page"
    );
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "pixel coordinates are below the 1920x1080 frame size"
)]
fn sky_icons_loop_inside_their_box_and_hold_still_under_reduced_motion() {
    let plan = fixture_plan(0, true);
    let (scene, page) = plan
        .scenes
        .iter()
        .find_map(|s| {
            s.pages
                .iter()
                .find(|p| matches!(p.body, PageBody::ExtendedForecast { .. }))
                .map(|p| (s, p))
        })
        .expect("an Extended Forecast page");
    assert!(
        page.end_frame - page.start_frame > 4 * LOOP_TICKS,
        "{}",
        scene.product_id
    );
    // Two frames a loop step apart inside the page.
    let at = page.start_frame.next_multiple_of(LOOP_TICKS);
    let mut renderer = renderer();
    let a = frame(&mut renderer, &plan, at, None, NOW);
    let b = frame(&mut renderer, &plan, at + LOOP_TICKS, None, NOW);
    let changed: Vec<(usize, usize)> = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (p, q))| p != q)
        .map(|(i, _)| (i % WIDTH, i / WIDTH))
        .collect();
    assert!(!changed.is_empty(), "no icon moved");
    // Only inside the body panel and the heading icon left of the clock
    // field (the lower display line and clock are held by the chosen
    // frames' still line and fixed wall time).
    for (x, y) in &changed {
        let (x, y) = (*x as i32, *y as i32);
        let inside = (SAFE_LEFT..SAFE_RIGHT).contains(&x)
            && ((PANEL_TOP..PANEL_BOTTOM).contains(&y)
                || (x < CLOCK_LEFT && (TITLE_TOP..TITLE_BOTTOM).contains(&y)));
        assert!(
            inside || (TICKER_TOP..TICKER_BOTTOM).contains(&y),
            "{x},{y}"
        );
    }
    let mut still = reduced_motion_renderer();
    let body = |f: &[u8]| {
        (
            region(f, SAFE_LEFT, SAFE_RIGHT, PANEL_TOP, PANEL_BOTTOM),
            region(f, SAFE_LEFT, CLOCK_LEFT, TITLE_TOP, TITLE_BOTTOM),
        )
    };
    assert!(
        body(&frame(&mut still, &plan, at, None, NOW))
            == body(&frame(&mut still, &plan, at + LOOP_TICKS, None, NOW)),
        "an icon looped under reduced motion"
    );
}

#[test]
fn status_labels_are_literal_and_never_imply_safety() {
    let currents = [
        CurrentCondition::Unknown,
        CurrentCondition::NoNewReports,
        CurrentCondition::NoWidespreadHarmEstablished,
        CurrentCondition::LocalizedIncident,
        CurrentCondition::SevereObserved,
        CurrentCondition::Recovering,
    ];
    let outlooks = [
        ThreatOutlook::Unknown,
        ThreatOutlook::ResearchAdvisory,
        ThreatOutlook::Watch,
        ThreatOutlook::ScopedWarning,
        ThreatOutlook::SevereThreatWarning,
    ];
    assert_eq!(
        current_status(CurrentCondition::NoNewReports).0,
        "No new reports"
    );
    assert_eq!(current_status(CurrentCondition::Unknown).0, "Unknown");
    // 04 "Semantic presentation": recovering -> explicitly labeled verified
    // recovery.
    assert_eq!(
        current_status(CurrentCondition::Recovering).0,
        "Verified recovery"
    );
    let labels: Vec<&str> = currents
        .iter()
        .map(|c| current_status(*c).0)
        .chain(outlooks.iter().map(|o| outlook_status(*o).0))
        .collect();
    for label in &labels {
        let lower = label.to_lowercase();
        for banned in ["clear", "safe", "normal", "ok", "good", "calm"] {
            assert!(
                !lower.split_whitespace().any(|w| w == banned),
                "`{label}` implies safety"
            );
        }
    }
    // Every status has its own label, and each scale has distinct marks, so
    // nothing is told apart by colour alone.
    let mut unique = labels.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), labels.len());
    for (i, a) in currents.iter().enumerate() {
        for b in &currents[i + 1..] {
            assert_ne!(current_status(*a).1, current_status(*b).1);
        }
    }
    for (i, a) in outlooks.iter().enumerate() {
        for b in &outlooks[i + 1..] {
            assert_ne!(outlook_status(*a).1, outlook_status(*b).1);
        }
    }
}

/// A reviewed tip whose sentences each fit the band is captioned whole or a
/// whole sentence at a time, with the band's real measurement: never
/// "... stronger than codes" / "sent by text message.".
#[test]
fn reviewed_tips_are_captioned_at_sentence_ends() {
    let mut renderer = renderer();
    let file = std::fs::read_to_string(root().join("production/evergreen.json")).unwrap();
    let tips: serde_json::Value = serde_json::from_str(&file).unwrap();
    for tip in tips["tips"].as_array().unwrap() {
        let text = tip["text"].as_str().unwrap();
        let sentences: Vec<&str> = text.split_inclusive(". ").map(str::trim).collect();
        if !sentences.iter().all(|s| renderer.caption_fits(s)) {
            continue;
        }
        let parts = station_narration::caption::split(text, &mut renderer);
        for part in parts {
            assert!(part.ends_with(['.', '?', '!']), "{text}: part `{part}`");
        }
    }
}

#[test]
fn a_title_card_centres_its_title_in_the_band() {
    // The band's interior rows (chrome TOP 194 + 160, 200 high), inside
    // its yellow top rule and dark foot rule.
    let (band_top, band_bottom) = (354 + 8, 354 + 200 - 8);
    let (left, right) = (SAFE_LEFT as usize, SAFE_RIGHT as usize);
    let yellow = station_renderer::canvas::TITLE_YELLOW;
    let mut renderer = renderer();
    let mut cards = 0;
    for offset in 0..3 {
        let plan = fixture_plan(offset, true);
        for scene in &plan.scenes {
            for page in &scene.pages {
                if !matches!(page.body, PageBody::Ident { .. }) {
                    continue;
                }
                cards += 1;
                let out = frame(&mut renderer, &plan, page.start_frame, None, NOW);
                let columns: Vec<usize> = (left..right)
                    .filter(|&x| {
                        (band_top..band_bottom).any(|y| {
                            let px = pixel(&out, x, y);
                            (0..3).all(|c| px[c].abs_diff(yellow[c]) < 24)
                        })
                    })
                    .collect();
                let (first, last) = (columns[0], columns[columns.len() - 1]);
                let centre = usize::midpoint(first, last);
                assert!(
                    centre.abs_diff(960) <= 4,
                    "{}: title ink {first}..{last} centred at {centre}",
                    page.title
                );
            }
        }
    }
    assert!(cards > 0, "the fixture blocks air a title card");
}
