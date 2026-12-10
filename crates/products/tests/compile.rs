//! Structural and editorial promises of the product compiler.

pub mod common;

use common::*;

#[test]
fn pages_tile_scenes_and_scenes_tile_the_block() {
    let design = design();
    let station = station();
    for size in [0usize, 1, 2, 5, 9, 60] {
        let publication = publication(size);
        for block in (BLOCK..BLOCK + 12).chain([0, 1, 123_456]) {
            let rundown = compile_block(&design, block);
            let now = i64::try_from(block * 600).unwrap();
            for source in [None, Some(&publication)] {
                let plan = compile(
                    &design,
                    &station,
                    &rundown,
                    source,
                    now,
                    &mut Checks::default(),
                );
                check_plan(&plan, &rundown)
                    .unwrap_or_else(|p| panic!("block {block} size {size}: {p:?}"));
                assert_eq!(plan.scenes.len(), 11);
                assert_eq!(plan.scenes.last().unwrap().end_frame, 18_000);
                for scene in &plan.scenes {
                    for page in &scene.pages {
                        let (count, limit) = item_count(&page.body);
                        assert!(
                            count <= limit,
                            "{} holds {count} > {limit}",
                            scene.product_id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn compilation_is_deterministic() {
    let publication = publication(9);
    let a = plan(BLOCK + 2, Some(&publication), NOW + 1200);
    let b = plan(BLOCK + 2, Some(&publication), NOW + 1200);
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
}

#[test]
fn live_publication_airs_the_mapped_products() {
    let publication = publication(9);
    let plan = plan(BLOCK, Some(&publication), NOW);
    assert_eq!(plan.publication_id.as_deref(), Some("synthetic-test"));
    assert_eq!(plan.publication_revision, Some(7));
    // Local Forecast pages lead conditions and patch (then Extended).
    let expect = [
        ("station-id", None, "ident"),
        ("conditions", Some("local_forecast"), "conditions"),
        ("radar", None, "outages"),
        ("vulnerabilities", None, "vulnerabilities"),
        ("patch", Some("extended_forecast"), "patches"),
        ("consumer", None, "consumer_advisories"),
        ("news", None, "news"),
        ("up-next", None, "up_next"),
        ("continuity", None, "tip"),
    ];
    for (product, lead, body) in expect {
        let scene = scene(&plan, product);
        assert_eq!(scene.fallback, None, "{product}");
        let kinds = scene.pages.iter().map(|p| kind(&p.body));
        let leading: Vec<&str> = kinds.take_while(|k| k.ends_with("forecast")).collect();
        let ends = leading.first().zip(leading.last()).map(|(a, b)| (*a, *b));
        assert_eq!(ends, lead.map(|l| ("local_forecast", l)), "{product}");
        for page in scene.pages.iter().skip(leading.len()) {
            assert_eq!(kind(&page.body), body, "{product}");
            if needs_credit(&page.body) {
                assert!(!page.credits.is_empty(), "{product}");
                assert!(page.as_of_unix.is_some(), "{product}");
            } else {
                assert!(page.credits.is_empty(), "{product} is local");
            }
        }
    }
    // Vulnerability pages credit both sources, display and spoken in step.
    let vulns = scene(&plan, "vulnerabilities");
    assert_eq!(vulns.pages[0].credits, ["Example KEV", "Example EPSS"]);
    assert_eq!(
        vulns.pages[0].spoken_credits,
        ["Example KEV spoken", "Example EPSS spoken"]
    );
    assert!(vulns.pages.len() > 1, "nine cards paginate");
    // The board shows all six scopes: the most significant alone first,
    // then the rest in scope order, three to a page.
    let rows = condition_pages(scene(&plan, "conditions"));
    assert_eq!(rows[0].len(), 1);
    assert!(rows[1..].iter().all(|p| !p.is_empty() && p.len() <= 3));
    let mut scopes: Vec<Scope> = rows.iter().flatten().map(|r| r.scope).collect();
    scopes.sort();
    assert_eq!(scopes, Scope::ALL);
    // Every card is on a board page and then on a detail page of its own.
    let boards: Vec<usize> = vulns
        .pages
        .iter()
        .map(|p| match &p.body {
            PageBody::Vulnerabilities { cards } => cards.len(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(boards[0] > 1 && boards[0] <= 6, "{boards:?}");
    assert!(
        boards.iter().skip_while(|n| **n > 1).all(|n| *n == 1),
        "{boards:?}"
    );
}

fn condition_pages(scene: &Scene) -> Vec<Vec<ScopeAssessment>> {
    scene
        .pages
        .iter()
        .filter(|p| !matches!(p.body, PageBody::LocalForecast { .. }))
        .map(|p| match &p.body {
            PageBody::Conditions { rows } => rows.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn radar_prefers_outages_then_incidents_then_fallback() {
    let mut publication = publication(3);
    publication.views.outages.clear();
    let plan_incidents = plan(BLOCK, Some(&publication), NOW);
    assert_eq!(
        kind(&scene(&plan_incidents, "radar").pages[0].body),
        "incidents"
    );
    publication.views.incidents.clear();
    let plan_none = plan(BLOCK, Some(&publication), NOW);
    let radar = scene(&plan_none, "radar");
    assert_eq!(radar.fallback, Some(Fallback::SourceStatus));
    assert_eq!(kind(&radar.pages[0].body), "source_status");
}

#[test]
fn no_or_expired_publication_means_fallbacks_everywhere() {
    let design = design();
    let publication = publication(9);
    let expired_now = publication.valid_until_unix;
    let wrong_schema = Publication {
        schema_version: 99,
        ..publication.clone()
    };
    for (source, now) in [
        (None, NOW),
        (Some(&publication), expired_now),
        (Some(&wrong_schema), NOW),
    ] {
        let plan = plan(BLOCK, source, now);
        assert_eq!(plan.publication_id, None);
        assert_eq!(plan.publication_revision, None);
        for (scene, slot) in plan.scenes.iter().zip(&design.flavor.slots) {
            for page in &scene.pages {
                assert!(
                    !needs_credit(&page.body),
                    "{} aired sourced content",
                    scene.product_id
                );
                assert_eq!(page.credits, Vec::<String>::new());
            }
            // With no data the feature slot airs its one always-eligible
            // mode, education, which is local content.
            let local = matches!(
                slot.product_id.as_str(),
                "station-id" | "up-next" | "continuity" | "feature"
            );
            if local {
                assert_eq!(scene.fallback, None, "{}", slot.product_id);
            } else {
                assert_eq!(scene.fallback, Some(slot.fallback), "{}", slot.product_id);
                let expected = match slot.fallback {
                    Fallback::SourceStatus => "source_status",
                    _ => "tip",
                };
                // The briefing keeps its local intro and its action tip.
                assert!(
                    scene.pages.iter().any(|p| kind(&p.body) == expected),
                    "{} shows {expected}",
                    slot.product_id
                );
            }
        }
        // A source-status page without a publication lists every source
        // that feeds the product, none of them as healthy.
        match &scene(&plan, "conditions").pages[0].body {
            PageBody::SourceStatus {
                sources,
                product_title,
            } => {
                assert_ne!(sources.as_slice(), []);
                assert!(sources.iter().all(|s| s.state != SourceState::Ok));
                assert_eq!(product_title, "Current conditions");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(scene(&plan, "feature").product_id, "education");
        assert!(plan.ticker[0].contains("not the same as no risk"));
        assert!(plan.ticker[0].ends_with(&plan.station_name));
    }
}

fn plan_at(block: u64, publication: &Publication) -> BlockPlan {
    plan(block, Some(publication), (block * 600).cast_signed())
}

#[test]
fn empty_views_fall_back_and_list_source_health() {
    let publication = publication(0);
    let plan = plan(BLOCK, Some(&publication), NOW);
    let conditions = scene(&plan, "conditions");
    assert_eq!(conditions.fallback, Some(Fallback::SourceStatus));
    // Every source mapped to the product is listed across the pages, the
    // one the publication reports with its state and the rest as what the
    // registry says (all disabled as shipped), never left out.
    let listed: Vec<SourceRow> = conditions
        .pages
        .iter()
        .flat_map(|p| match &p.body {
            PageBody::SourceStatus { sources, .. } => sources.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    // Pages that do not fit the slot rotate, so over consecutive blocks
    // every source is listed.
    let expected = station().sources.rows("conditions", &[]);
    let mut seen: Vec<String> = listed.iter().map(|r| r.source_id.clone()).collect();
    for block in BLOCK + 1..BLOCK + 6 {
        for page in &scene(&plan_at(block, &publication), "conditions").pages {
            if let PageBody::SourceStatus { sources, .. } = &page.body {
                seen.extend(sources.iter().map(|r| r.source_id.clone()));
            }
        }
    }
    for row in &expected {
        assert!(
            seen.contains(&row.source_id),
            "{} never listed",
            row.source_id
        );
    }
    assert!(listed.iter().any(|r| r.source_id == "kev"));
    assert_eq!(scene(&plan, "patch").fallback, Some(Fallback::Evergreen));
    assert_eq!(kind(&scene(&plan, "news").pages[0].body), "tip");
}

#[test]
fn item_without_resolvable_credit_does_not_air() {
    let mut publication = publication(3);
    for card in &mut publication.views.vulnerabilities {
        card.credit_ids = ids("not-in-registry");
    }
    publication.views.news[0].credit_ids.clear();
    let dropped = publication.views.news[0].story_id.clone();
    let plan = plan(BLOCK, Some(&publication), NOW);

    let vulns = scene(&plan, "vulnerabilities");
    assert_eq!(vulns.fallback, Some(Fallback::SourceStatus));
    assert!(vulns.pages.iter().all(|p| kind(&p.body) == "source_status"));

    let news = scene(&plan, "news");
    assert_eq!(news.fallback, None);
    for page in &news.pages {
        if let PageBody::News { items } = &page.body {
            assert!(items.iter().all(|i| i.story_id != dropped));
        }
    }
    // Nothing uncredited reaches the ticker either.
    assert!(plan.ticker.iter().all(|t| !t.contains("CVE-2099")));
}

#[test]
fn uncredited_scope_is_unknown_and_all_unknown_is_source_status() {
    let mut publication = publication(1);
    publication.views.conditions[0].credit_ids.clear();
    publication.views.conditions.remove(5);
    let plan_a = plan(BLOCK, Some(&publication), NOW);
    let mut rows: Vec<ScopeAssessment> = condition_pages(scene(&plan_a, "conditions"))
        .into_iter()
        .flatten()
        .collect();
    // The Local Forecast leads the slot, so the board's last page may
    // rotate to a later block; every audience that airs is as published or
    // unknown, never left looking calm.
    rows.sort_by_key(|r| r.scope);
    assert!(rows.len() >= 4, "{}", rows.len());
    for row in &rows {
        let uncredited = row.scope == Scope::ALL[0] || row.scope == Scope::ALL[5];
        assert_eq!(
            row.current == CurrentCondition::Unknown,
            uncredited,
            "{:?}",
            row.scope
        );
        if uncredited {
            assert_eq!(row.outlook, ThreatOutlook::Unknown);
        }
    }
    assert!(rows.iter().any(|r| r.scope == Scope::ALL[0]));
    for row in &mut publication.views.conditions {
        row.current = CurrentCondition::Unknown;
        row.outlook = ThreatOutlook::Unknown;
    }
    let plan_b = plan(BLOCK, Some(&publication), NOW);
    assert_eq!(
        scene(&plan_b, "conditions").fallback,
        Some(Fallback::SourceStatus)
    );
}

#[test]
fn feature_rotation_produces_each_mode() {
    let design = design();
    let mut publication = publication(4);
    publication.views.conditions[1].strategic_significance = StrategicSignificance::Potential;
    let mut seen = Vec::new();
    for offset in 0..design.flavor.feature_rotation.len() as u64 {
        let block = BLOCK + offset;
        let plan = plan(block, Some(&publication), NOW);
        let feature = scene(&plan, "feature");
        let mode = &design.flavor.feature_rotation[(block % 5) as usize];
        let (product, body) = match mode.as_str() {
            "media" => ("media", "media"),
            "trends" => ("trends", "trend"),
            "regional" => ("regional", "outages"),
            "education" => ("education", "tip"),
            "strategic" => ("feature", "conditions"),
            other => panic!("unexpected mode {other}"),
        };
        assert_eq!(feature.product_id, product);
        assert_eq!(feature.fallback, None, "{mode}");
        assert_eq!(kind(&feature.pages[0].body), body, "{mode}");
        if mode == "strategic" {
            assert_eq!(feature.pages[0].title, "Strategic outlook");
            match &feature.pages[0].body {
                PageBody::Conditions { rows } => {
                    // Only the strategic row, and never the outlook board.
                    assert_eq!(rows.len(), 1);
                    assert!(rows.iter().all(|r| r.outlook == ThreatOutlook::Unknown));
                }
                other => panic!("{other:?}"),
            }
        }
        seen.push(body);
    }
    seen.sort_unstable();
    assert_eq!(seen, ["conditions", "media", "outages", "tip", "trend"]);
}

#[test]
fn no_page_is_shorter_than_the_minimum_except_fixed_briefing_parts() {
    let design = design();
    for size in [0usize, 1, 9, 60] {
        let mut publication = publication(size);
        publication.views.corrections.push(correction());
        publication.views.bulletins.push(bulletin());
        for block in BLOCK..BLOCK + 5 {
            let plan = plan(block, Some(&publication), NOW);
            for scene in &plan.scenes {
                // Briefing parts keep their fixed boundaries; a part may
                // hold several pages, none crossing a boundary.
                let mut bounds = vec![scene.start_frame];
                for seconds in &design.flavor.briefing_parts_seconds {
                    bounds.push(bounds.last().unwrap() + u64::from(*seconds) * 30);
                }
                for (index, page) in scene.pages.iter().enumerate() {
                    let length = page.end_frame - page.start_frame;
                    if scene.product_id == "briefing" {
                        let part = bounds.iter().rposition(|b| *b <= page.start_frame).unwrap();
                        assert!(
                            page.end_frame <= bounds[part + 1],
                            "page {index} crosses a part"
                        );
                        assert!(
                            bounds.contains(&page.start_frame)
                                || length
                                    >= u64::from(design.layouts.minimum_page_seconds("briefing"))
                                        * 30
                        );
                    } else {
                        let min =
                            u64::from(design.layouts.minimum_page_seconds(&scene.product_id)) * 30;
                        assert!(
                            length >= min,
                            "{} page {index} lasts {length} frames",
                            scene.product_id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn overflow_does_not_air_and_is_not_squeezed() {
    let publication = publication(60);
    let plan = plan(BLOCK, Some(&publication), NOW);
    let vulns = scene(&plan, "vulnerabilities");
    let aired: usize = vulns
        .pages
        .iter()
        .map(|p| match &p.body {
            PageBody::Vulnerabilities { cards } => {
                assert_eq!(cards.len(), LIMITS.vulnerability_cards);
                cards.len()
            }
            other => panic!("{other:?}"),
        })
        .sum();
    assert!(aired < 60);
    assert!(vulns.pages.len() >= 2);
    // Freshest catalog additions lead.
    match &vulns.pages[0].body {
        PageBody::Vulnerabilities { cards } => {
            assert_eq!(cards[0].kev_date_added.as_deref(), Some("2099-01-02"));
        }
        other => panic!("{other:?}"),
    }
}

fn correction() -> CorrectionItem {
    CorrectionItem {
        correction_id: "cor-1".into(),
        withdrawn: "An earlier synthetic report named the wrong example product.".into(),
        replacement: Some("The affected product is Example Gateway.".into()),
        issued_unix: NOW - 120,
        credit_ids: ids("news"),
        ..Default::default()
    }
}

#[test]
fn correction_leads_continuity_and_the_ticker() {
    let mut publication = publication(4);
    publication.views.corrections.push(correction());
    let plan = plan(BLOCK, Some(&publication), NOW);
    let continuity = scene(&plan, "continuity");
    assert_eq!(kind(&continuity.pages[0].body), "correction");
    assert_eq!(continuity.pages[0].start_frame, continuity.start_frame);
    assert_eq!(continuity.pages[0].credits, ["Example News"]);
    assert_eq!(kind(&continuity.pages.last().unwrap().body), "tip");
    assert!(
        plan.ticker[0].starts_with("Correction:"),
        "{}",
        plan.ticker[0]
    );
    assert!(plan.ticker[0].ends_with(" - Example News"));
}

#[test]
fn ticker_is_bounded_and_every_entry_ends_with_its_source() {
    let mut publication = publication(60);
    let sentence = "Example vendor ships a fix for an example flaw in its gateway. ";
    publication.views.news[0].title = sentence.repeat(5);
    let plan = plan(BLOCK, Some(&publication), NOW);
    assert_ne!(plan.ticker, Vec::<String>::new());
    let names: Vec<&str> = publication
        .credits
        .iter()
        .map(|c| c.display_name.as_str())
        .collect();
    for entry in &plan.ticker {
        assert!(
            entry.chars().count() <= LIMITS.ticker_entry_chars,
            "{entry}"
        );
        assert!(
            names
                .iter()
                .any(|n| entry.ends_with(&format!(" - {n}")) || entry.ends_with(&format!(", {n}"))),
            "{entry}"
        );
    }
    let kev: Vec<_> = plan
        .ticker
        .iter()
        .filter(|t| t.contains("known exploited"))
        .collect();
    assert_eq!(kev.len(), LIMITS.ticker_kev);
    // A CVE identifier is never shortened.
    assert!(kev.iter().all(|t| t.contains("CVE-2099-1")));
    assert!(kev[0].contains("2099-01-02"), "freshest first: {}", kev[0]);
    // The long headline is split into whole sentences, never shortened.
    assert!(plan.ticker.iter().all(|t| !t.contains('\u{2026}')));
    let parts: Vec<&String> = plan
        .ticker
        .iter()
        .filter(|t| t.starts_with("Example vendor ships"))
        .collect();
    assert!(parts.len() >= 2, "{parts:?}");
    let spoken: Vec<&str> = parts
        .iter()
        .map(|t| t.trim_end_matches(" - Example News"))
        .collect();
    assert_eq!(spoken.join(" "), sentence.repeat(5).trim());
}

#[test]
fn up_next_is_built_from_the_rundown() {
    let design = design();
    let plan = plan(BLOCK, None, NOW);
    let up_next = scene(&plan, "up-next");
    match &up_next.pages[0].body {
        PageBody::UpNext { entries } => {
            assert_eq!(entries.len(), LIMITS.up_next_entries);
            assert_eq!(entries[0].title, "Security on the 8s");
            assert_eq!(entries[0].starts_in_seconds, 30);
            // Past the end of the block the clock repeats; the station ID
            // (150 s) and continuity slots are interstitials, not listed.
            assert_eq!(
                entries[1].title,
                design.product("conditions").unwrap().title
            );
            assert_eq!(entries[1].starts_in_seconds, 158);
            for not_programme in ["station-id", "continuity"] {
                let title = &design.product(not_programme).unwrap().title;
                assert!(entries.iter().all(|e| &e.title != title), "{entries:?}");
            }
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn evergreen_library_is_reviewed_size_and_tips_do_not_repeat_in_a_block() {
    let station = station();
    assert!((12..=20).contains(&station.tips.len()));
    for tip in &station.tips {
        assert!(tip.text.chars().count() < 240, "{}", tip.id);
        assert_ne!(tip.audiences, []);
    }
    let plan = plan(BLOCK, None, NOW);
    for scene in &plan.scenes {
        let mut headings: Vec<&str> = scene
            .pages
            .iter()
            .filter_map(|p| match &p.body {
                PageBody::Tip { heading, .. } => Some(heading.as_str()),
                _ => None,
            })
            .collect();
        let before = headings.len();
        headings.sort_unstable();
        headings.dedup();
        assert_eq!(headings.len(), before, "{} repeats a tip", scene.product_id);
    }
}

#[test]
fn station_name_comes_from_configuration() {
    let design = design();
    let mut station = station();
    station.name = "Test Station Nine".into();
    let plan = compile(
        &design,
        &station,
        &compile_block(&design, BLOCK),
        None,
        NOW,
        &mut Checks::default(),
    );
    assert_eq!(plan.station_name, "Test Station Nine");
    assert_eq!(plan.scenes[0].pages[0].title, "Test Station Nine");
}

#[test]
fn every_local_forecast_page_carries_the_watch_banner() {
    let plan = plan(BLOCK, Some(&publication(3)), NOW);
    let alerts: Vec<_> = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter_map(|p| match &p.body {
            PageBody::LocalForecast { forecast } => Some(forecast.alert),
            _ => None,
        })
        .collect();
    assert!(!alerts.is_empty(), "the block has a Local Forecast page");
    assert!(
        alerts.iter().all(|a| *a == Some(ThreatOutlook::Watch)),
        "{alerts:?}"
    );
}
