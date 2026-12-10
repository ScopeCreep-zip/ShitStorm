//! Screen forms (docs/08 "Display forms"): every text item that airs on a
//! text page carries a short upper-case form built from its typed fields,
//! at most 32 characters a line, while its full sentence stays the spoken
//! text.

pub mod common;

use common::*;
use station_contracts::scene::ConsumerItem;

fn fits(text: &str, max_lines: usize) -> bool {
    let lines: Vec<&str> = text.split('\n').collect();
    lines.len() <= max_lines
        && lines
            .iter()
            .all(|l| !l.is_empty() && l.chars().count() <= 32)
        && text == text.to_uppercase()
}

fn pages(plan: &BlockPlan) -> impl Iterator<Item = &PageBody> {
    plan.scenes
        .iter()
        .flat_map(|s| s.pages.iter().map(|p| &p.body))
}

#[test]
fn text_items_carry_a_short_form_from_their_typed_fields() {
    let mut publication = publication(6);
    publication.views.advisories[0].cve_ids = ids("CVE-2099-1000");
    publication.views.advisories[0].consumer = Some(ConsumerAdvice {
        category: "Phone or tablet".into(),
        action: "Install the latest system update on your phone or tablet.".into(),
        display_action: Some("INSTALL THE SYSTEM UPDATE".into()),
    });
    // Without vulnerability cards the briefing airs an official advisory.
    let mut no_cards = publication.clone();
    no_cards.views.vulnerabilities.clear();
    let plans = [
        plan(BLOCK, Some(&publication), NOW),
        plan(BLOCK, Some(&no_cards), NOW),
    ];
    let (mut advisories, mut news, mut consumer, mut tips) = (0, 0, 0, 0);
    for body in plans.iter().flat_map(pages) {
        match body {
            PageBody::Advisories { items } => {
                for a in items {
                    let shown = a.display.as_deref().unwrap();
                    assert!(fits(shown, 4), "{shown:?}");
                    let id = a.cve_ids.first().unwrap_or(&a.advisory_id);
                    assert!(shown.ends_with(&id.to_uppercase()), "{shown:?}");
                    advisories += 1;
                }
            }
            PageBody::News { items } => {
                for n in items {
                    // The headline whole: a single outlet is named by the
                    // page's kicker, so no outlet line follows it.
                    let shown = n.display.as_deref().unwrap();
                    assert!(fits(shown, 5), "{shown:?}");
                    assert_eq!(shown.replace('\n', " "), n.title.to_uppercase());
                    news += 1;
                }
            }
            PageBody::ConsumerAdvisories { items } => {
                for c in items
                    .iter()
                    .filter_map(|c: &ConsumerItem| c.display.as_ref())
                {
                    assert_eq!(c.title.split('\n').next(), Some("PHONE OR TABLET ADVISORY"));
                    assert!(fits(&c.title, 4), "{:?}", c.title);
                    assert_eq!(c.body.as_deref(), Some("COVERS 1 CVE"));
                    assert_eq!(c.action, "INSTALL THE SYSTEM UPDATE");
                    consumer += 1;
                }
            }
            PageBody::Tip {
                display: Some(shown),
                text,
                ..
            } => {
                assert!(fits(shown, 3), "{shown:?}");
                assert_ne!(shown, text, "the spoken text stays whole");
                tips += 1;
            }
            _ => {}
        }
    }
    assert!(
        advisories > 0 && news > 0 && tips > 0,
        "{advisories} {news} {tips}"
    );
    assert!(consumer > 0, "the consumer page carries its short form");
}

/// A consumer advisory from a library without a screen action has no
/// short form rather than one cut from the spoken action.
#[test]
fn no_screen_action_means_no_consumer_short_form() {
    let mut publication = publication(6);
    publication.views.advisories[0].consumer = Some(ConsumerAdvice {
        category: "Phone or tablet".into(),
        action: "Install the latest system update on your phone or tablet.".into(),
        display_action: None,
    });
    let plan = plan(BLOCK, Some(&publication), NOW);
    let mut seen = 0;
    for body in pages(&plan) {
        if let PageBody::ConsumerAdvisories { items } = body {
            for c in items.iter().filter(|c| c.advisory_id == "EX-ADV-000") {
                assert_eq!(c.display, None);
                seen += 1;
            }
        }
    }
    assert!(seen > 0);
}
