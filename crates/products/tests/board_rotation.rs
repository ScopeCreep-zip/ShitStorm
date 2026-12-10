//! The vulnerability board over consecutive blocks on the live
//! publication (revision 2034): a new listing leads the next block, every
//! card airs within a bounded number of blocks, and a card the slot has no
//! time for is logged as rotated, never dropped unseen.

pub mod common;

use common::*;

fn live() -> Publication {
    serde_json::from_str(include_str!("fixtures/live-rev2034.json")).unwrap()
}

/// Board cards on the vulnerability slot's pages, in airing order.
fn board(plan: &BlockPlan) -> Vec<String> {
    let mut out = Vec::new();
    for page in &scene(plan, "vulnerabilities").pages {
        if let PageBody::Vulnerabilities { cards } = &page.body {
            for card in cards {
                if !out.contains(&card.cve_id) {
                    out.push(card.cve_id.clone());
                }
            }
        }
    }
    out
}

/// Cards logged as rotated to a later block.
fn rotated(plan: &BlockPlan) -> Vec<String> {
    plan.rejected
        .iter()
        .filter(|r| r.reasons.iter().any(|reason| reason.starts_with("rotated")))
        .flat_map(|r| {
            r.evidence_ids
                .iter()
                .map(|id| id.trim_start_matches("cve:").to_string())
        })
        .collect()
}

#[test]
fn the_board_leads_with_new_listings_and_airs_every_card_in_turn() {
    let design = design();
    let mut publication = live();
    let start = publication.created_unix;
    let valid_until = publication.valid_until_unix;
    let block = start.cast_unsigned() / 600;
    // Three cards a board, as the renderer fits them, and 23 s of narration
    // a page: the slot airs only some of the cards.
    let checks = || Checks {
        max_items: Some(3),
        narration_frames: 690,
        ..Checks::default()
    };
    let compile_at = |n: u64, p: &Publication, history: &AiredHistory| {
        compile_with_history(
            &design,
            &station(),
            &compile_block(&design, block + n),
            Some(p),
            start + 600 * n.cast_signed(),
            history,
            &mut checks(),
        )
    };
    let mut history = AiredHistory::default();
    let first = compile_at(0, &publication, &history);
    history.add_plan(&first, 30);

    // A listing added between the blocks leads the next one.
    let mut new = publication.views.vulnerabilities[0].clone();
    new.cve_id = "CVE-2026-105519".into();
    new.product = Some("Windows".into());
    publication.views.vulnerabilities.push(new);
    let all: Vec<String> = publication
        .views
        .vulnerabilities
        .iter()
        .map(|c| c.cve_id.clone())
        .collect();

    // The slot has room for only some of the cards: rotation is needed.
    assert!(board(&first).len() < all.len() - 1, "{:?}", board(&first));
    assert_ne!(rotated(&first), Vec::<String>::new());

    let mut aired: Vec<String> = Vec::new();
    let mut blocks = 0;
    for n in 1..=all.len() as u64 {
        // A fresh revision each block, as the newsroom republishes.
        let age = 600 * n.cast_signed();
        publication.created_unix = start + age;
        publication.valid_until_unix = valid_until + age;
        let plan = compile_at(n, &publication, &history);
        history.add_plan(&plan, 30);
        let shown = board(&plan);
        let held = rotated(&plan);
        if n == 1 {
            assert_eq!(shown.first().map(String::as_str), Some("CVE-2026-105519"));
            // Then the cards the first block did not show, before any it did.
            let before = board(&first);
            let first_repeat = shown.iter().position(|id| before.contains(id));
            let unseen = shown
                .iter()
                .position(|id| !before.contains(id) && id != "CVE-2026-105519");
            if let (Some(repeat), Some(fresh)) = (first_repeat, unseen) {
                assert!(fresh < repeat, "{shown:?} after {before:?}");
            }
        }
        // No card vanishes: each is on a page or logged as rotated.
        for id in &all {
            assert!(
                shown.contains(id) || held.contains(id),
                "block {n}: {id} skipped"
            );
        }
        assert!(!shown.is_empty(), "block {n} airs no card");
        aired.extend(shown);
        blocks = n;
        if all.iter().all(|id| aired.contains(id)) {
            break;
        }
    }
    let missing: Vec<&String> = all.iter().filter(|id| !aired.contains(id)).collect();
    assert!(missing.is_empty(), "{missing:?} never aired");
    assert!(blocks <= 3, "{blocks} blocks to air {} cards", all.len());
}
