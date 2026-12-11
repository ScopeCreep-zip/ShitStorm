//! Urgent bulletins: the alert strip at once, the full screen at the next
//! flexible page boundary, never inside the station ID or the briefing,
//! with a cooldown.

pub mod common;

use common::*;

fn bulletin_page(plan: &BlockPlan) -> Option<(&Scene, &Page)> {
    plan.scenes.iter().find_map(|scene| {
        scene
            .pages
            .iter()
            .find(|p| kind(&p.body) == "bulletin")
            .map(|p| (scene, p))
    })
}

#[test]
fn bulletin_takes_the_next_flexible_page_boundary_and_cuts_nothing_after_it() {
    let mut publication = publication(9);
    let without = plan(BLOCK, Some(&publication), NOW);
    publication.views.bulletins.push(bulletin());
    let with = plan(BLOCK, Some(&publication), NOW);

    // The alert strip carries it from the first frame, scope included.
    let alert = with.alert.as_ref().expect("the alert strip is set");
    assert_eq!(alert.scope, Scope::Enterprise);
    assert_eq!(alert.from_frame, 0);

    // The full screen takes the first page boundary of a flexible slot:
    // straight after the station ID, never inside it or the briefing.
    let (host, page) = bulletin_page(&with).expect("the bulletin airs");
    assert_eq!(host.product_id, "conditions");
    assert_eq!(page.start_frame, host.start_frame);
    assert_eq!(page.end_frame - page.start_frame, BULLETIN_MAX_SECONDS * 30);
    assert_eq!(page.credits, ["Example KEV"]);
    // Nothing is cut for it: every scene after it airs whole, its length
    // later (docs/08 "Content sets the pace").
    let length = BULLETIN_MAX_SECONDS * 30;
    for (a, b) in without.scenes.iter().zip(&with.scenes) {
        let shift = if a.slot_index > host.slot_index {
            length
        } else {
            0
        };
        assert_eq!(b.start_frame, a.start_frame + shift, "{}", a.product_id);
        if a.product_id == host.product_id {
            assert_eq!(b.end_frame, a.end_frame + length);
            assert_eq!(b.pages.len(), a.pages.len() + 1);
        } else {
            assert_eq!(b.end_frame, a.end_frame + shift, "{}", a.product_id);
            assert_eq!(b.pages.len(), a.pages.len(), "{}", a.product_id);
        }
    }
    assert_eq!(with.frames(), without.frames() + length);
    assert_eq!(scene(&with, "station-id"), scene(&without, "station-id"));

    // Approved mid-block, it waits for the first boundary after that.
    let later = plan(BLOCK, Some(&publication), NOW + 100);
    let (_, page) = bulletin_page(&later).expect("the bulletin airs later");
    assert!(page.start_frame >= 3_000, "{}", page.start_frame);
    assert_eq!(later.alert.as_ref().unwrap().from_frame, 3_000);

    // An expired bulletin, or one without a credit, does not air at all.
    publication.views.bulletins[0].expires_unix = NOW;
    let expired = plan(BLOCK, Some(&publication), NOW);
    assert!(expired.alert.is_none() && bulletin_page(&expired).is_none());
    publication.views.bulletins[0].expires_unix = NOW + 3600;
    publication.views.bulletins[0].credit_ids = ids("nobody");
    let uncredited = plan(BLOCK, Some(&publication), NOW);
    assert!(uncredited.alert.is_none() && bulletin_page(&uncredited).is_none());
}

#[test]
fn bulletin_full_screen_waits_out_its_cooldown_while_the_strip_stays() {
    let design = design();
    let mut publication = publication(4);
    publication.views.bulletins.push(bulletin());
    let first = plan(BLOCK, Some(&publication), NOW);
    let mut history = AiredHistory::default();
    history.add_plan(&first, 30);
    let next = compile_with_history(
        &design,
        &station(),
        &compile_block(&design, BLOCK + 1, (BLOCK + 1) * 600),
        Some(&publication),
        NOW + 600,
        &history,
        &mut Checks::default(),
    );
    let unix = |plan: &BlockPlan, page: &Page| {
        plan.block_start_unix.cast_signed() + (page.start_frame / 30).cast_signed()
    };
    let (_, first_page) = bulletin_page(&first).unwrap();
    let (_, again) = bulletin_page(&next).expect("re-airs once the cooldown has passed");
    assert!(
        unix(&next, again) - unix(&first, first_page) >= BULLETIN_COOLDOWN_SECONDS,
        "re-aired within the cooldown"
    );
    assert!(next.alert.is_some(), "the strip keeps the notice on screen");
}

#[test]
fn bulletin_still_airs_when_news_is_empty() {
    let mut publication = publication(0);
    publication.views.bulletins.push(bulletin());
    let plan = plan(BLOCK, Some(&publication), NOW);
    let (host, _) = bulletin_page(&plan).expect("the bulletin airs");
    assert_ne!(host.product_id, "briefing");
    assert!(plan.alert.is_some());
}
