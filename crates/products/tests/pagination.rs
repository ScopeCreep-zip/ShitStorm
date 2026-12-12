//! Pagination to the renderer's page capacities, and the briefing parts.

pub mod common;

use common::*;

#[test]
fn networks_without_geography_are_listed_apart_from_the_map() {
    let mut publication = publication(4);
    for (i, outage) in publication.views.outages.iter_mut().enumerate() {
        if i % 2 == 1 {
            outage.entity_type = "asn".into();
        }
    }
    let plan = plan(BLOCK, Some(&publication), NOW);
    let pages: Vec<Vec<String>> = scene(&plan, "radar")
        .pages
        .iter()
        .map(|p| match &p.body {
            PageBody::Outages { items } => items.iter().map(|o| o.entity_type.clone()).collect(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(pages.len() >= 2, "{pages:?}");
    for page in &pages {
        assert!(page.len() <= 6);
        assert!(
            page.iter().all(|t| t == "asn") || page.iter().all(|t| t == "country"),
            "a page mixes mapped and network outages: {pages:?}"
        );
    }
}

#[test]
fn briefing_parts_match_the_flavor_contract() {
    let design = design();
    let parts = &design.flavor.briefing_parts_seconds;
    for (publication, expect) in [
        (
            Some(publication(6)),
            [
                "ident",
                "local_forecast",
                "vulnerabilities",
                "patches",
                "recap",
            ],
        ),
        (
            None,
            [
                "ident",
                "source_status",
                "source_status",
                "tip",
                "source_status",
            ],
        ),
    ] {
        let plan = plan(BLOCK, publication.as_ref(), NOW);
        let briefing = scene(&plan, "briefing");
        // The parts air in order, each lasting at least its design
        // seconds, longer when its pages need more (docs/08 "Content sets
        // the pace"); a source-status part may hold several pages of
        // sources, so two such parts in a row read as one run of pages.
        let mut runs: Vec<(&str, u64, u64)> = Vec::new();
        for page in &briefing.pages {
            let k = kind(&page.body);
            match runs.last_mut() {
                Some((last, _, end)) if *last == k => *end = page.end_frame,
                _ => runs.push((k, page.start_frame, page.end_frame)),
            }
        }
        let mut wanted: Vec<(&str, u64)> = Vec::new();
        for (seconds, body) in parts.iter().zip(expect) {
            let frames = u64::from(*seconds) * 30;
            match wanted.last_mut() {
                Some((last, sum)) if *last == body => *sum += frames,
                _ => wanted.push((body, frames)),
            }
        }
        assert_eq!(
            runs.iter().map(|r| r.0).collect::<Vec<_>>(),
            wanted.iter().map(|w| w.0).collect::<Vec<_>>()
        );
        for ((body, start, end), (_, frames)) in runs.iter().zip(&wanted) {
            assert!(end - start >= *frames, "{body}: {} < {frames}", end - start);
        }
        assert_eq!(briefing.fallback.is_some(), publication.is_none());
    }
}

#[test]
fn briefing_action_uses_an_open_published_deadline() {
    let publication_live = publication(3);
    let plan_live = plan(BLOCK, Some(&publication_live), NOW);
    let action = &scene(&plan_live, "briefing").pages[3];
    // A typed patch page, so narration can credit the deadline's authority.
    match &action.body {
        PageBody::Patches { items } => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].deadline.as_deref(), Some("2099-01-20"));
            assert!(items[0].advisory_id.starts_with("EX-SA-2099-000"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(action.credits, ["Example Corp PSIRT"]);

    // Deadlines in the past are not advice; use reviewed guidance instead.
    let mut past = publication(3);
    for patch in &mut past.views.patches {
        patch.deadline = Some("2098-12-01".into());
    }
    for card in &mut past.views.vulnerabilities {
        card.kev_due_date = Some("not a date".into());
    }
    let plan_past = plan(BLOCK, Some(&past), NOW);
    let action = &scene(&plan_past, "briefing").pages[3];
    assert_eq!(action.credits, Vec::<String>::new());
    let station = station();
    match &action.body {
        PageBody::Tip { heading, .. } => {
            assert!(station.tips.iter().any(|t| &t.heading == heading));
        }
        other => panic!("{other:?}"),
    }
}

/// The 15 s recap summarises the briefing's own items (04 "Programming
/// clock"); it never repeats the conditions page of part 2.
#[test]
fn briefing_recap_summarises_the_parts_instead_of_repeating_one() {
    let plan = plan(BLOCK, Some(&publication(6)), NOW);
    let briefing = scene(&plan, "briefing");
    let forecast = briefing
        .pages
        .iter()
        .find(|p| kind(&p.body) == "local_forecast")
        .unwrap();
    let vulnerability = briefing
        .pages
        .iter()
        .find_map(|p| match &p.body {
            PageBody::Vulnerabilities { cards } => cards.first(),
            _ => None,
        })
        .unwrap();
    let action = briefing
        .pages
        .iter()
        .find_map(|p| match &p.body {
            PageBody::Patches { items } => items.first(),
            _ => None,
        })
        .unwrap();
    let recap = briefing.pages.last().unwrap();
    assert_ne!(recap.body, forecast.body);
    match &recap.body {
        PageBody::Recap {
            conditions: rows,
            vulnerability: card,
            action: patch,
            ..
        } => {
            // The forecast restated the board; the recap names the board's
            // lead audience.
            assert_eq!(rows.len(), 1);
            assert_eq!(card.as_deref(), Some(vulnerability));
            assert_eq!(patch.as_deref(), Some(action));
        }
        other => panic!("{other:?}"),
    }
    // Credited to the sources of the action it restates.
    for name in &briefing.pages[3].credits {
        assert!(
            recap.credits.contains(name),
            "{name} missing from the recap"
        );
    }
}

/// A briefing part is one fixed page with no continuation: when the
/// presenter cannot show its whole record set, the part keeps the leading
/// records one page holds rather than airing a "not shown" remainder.
#[test]
fn a_briefing_part_keeps_only_what_one_page_shows() {
    let publication = publication(6);
    let mut checks = Checks {
        max_items: Some(1),
        ..Checks::default()
    };
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let briefing = scene(&plan, "briefing");
    assert_eq!(briefing.fallback, None, "{:?}", plan.rejected);
    let kinds: Vec<&str> = briefing.pages.iter().map(|p| kind(&p.body)).collect();
    assert!(kinds.contains(&"vulnerabilities"), "{kinds:?}");
    for page in &briefing.pages {
        assert!(items_on(&page.body) <= 1, "{:?}", page.body);
    }
    assert!(
        plan.rejected.iter().all(|r| r.product_id != "briefing"),
        "halving a part is not a refusal: {:?}",
        plan.rejected
    );
}
