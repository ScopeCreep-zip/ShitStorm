//! Plans compiled from a publication captured on air (revision 2034 of
//! 10 December 2026, `fixtures/live-rev2034.json`): six audiences, half of
//! them unknown, seven headlines, six of them structured briefs whose CVE
//! the publication carries a card for.

pub mod common;

use common::*;
use station_contracts::scene::{ConsumerItem, RejectedPage};

fn live() -> Publication {
    serde_json::from_str(include_str!("fixtures/live-rev2034.json")).unwrap()
}

/// The plan of the block the publication aired in, under a presenter that
/// asks `narration_frames` of every page.
fn live_plan(p: &Publication, narration_frames: u64) -> BlockPlan {
    let now = p.created_unix;
    let mut checks = Checks {
        narration_frames,
        ..Checks::default()
    };
    plan_checked(now.cast_unsigned() / 600, Some(p), now, &mut checks)
}

#[test]
fn all_six_live_audiences_air_in_the_conditions_slot() {
    // 23 s of narration a page: a lead page of its own and two more pages
    // would need 69 s of the 52 s slot.
    let p = live();
    let plan = live_plan(&p, 690);
    let aired: Vec<Scope> = scene(&plan, "conditions")
        .pages
        .iter()
        .filter_map(|page| match &page.body {
            PageBody::Conditions { rows } => Some(rows.iter().map(|r| r.scope)),
            _ => None,
        })
        .flatten()
        .collect();
    for scope in Scope::ALL {
        assert!(
            aired.contains(&scope),
            "{scope:?} is off the board: {aired:?}"
        );
    }
    assert!(
        !plan
            .rejected
            .iter()
            .any(|r| r.title == "Current conditions"),
        "{:?}",
        plan.rejected
    );
}

/// The screen form of every live headline that aired, by story id, with
/// its page's credits.
fn headlines(plan: &BlockPlan) -> Vec<(String, String, Vec<String>)> {
    scene(plan, "news")
        .pages
        .iter()
        .filter_map(|page| match &page.body {
            PageBody::News { items } => Some(items.iter().map(|i| {
                (
                    i.story_id.clone(),
                    i.display.clone().unwrap_or_default(),
                    page.credits.clone(),
                )
            })),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The news desk names up to two outlets in the kicker with the date and
/// never counts them; the body is the card's facts, product and status
/// first, every due date naming whom it binds (design report "News desk").
#[test]
fn a_structured_story_shows_its_cves_facts_and_names_its_outlets() {
    let plan = live_plan(&live(), 0);
    let aired = headlines(&plan);
    let item = |story: &str| -> NewsItem {
        scene(&plan, "news")
            .pages
            .iter()
            .find_map(|page| match &page.body {
                PageBody::News { items } => items.iter().find(|i| i.story_id == story).cloned(),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{story} airs"))
    };
    let net = item("story-ef7bddbc9efc51ff");
    assert_eq!(
        net.kicker.as_deref(),
        Some("SANS INTERNET STORM CENTER AND\nTHE HACKER NEWS · 10 DEC")
    );
    assert_eq!(
        net.display.as_deref(),
        Some(
            "MICROSOFT .NET FRAMEWORK:\nKNOWN EXPLOITED\nCVE-2026-142748 · CVSS 9.8\nLISTED 9 DEC · US DUE 12 DEC"
        )
    );
    let (_, _, credits) = aired
        .iter()
        .find(|(id, ..)| id == "story-ef7bddbc9efc51ff")
        .unwrap();
    // The card's facts are credited beside the outlets.
    for name in [
        "SANS Internet Storm Center",
        "The Hacker News",
        "CISA",
        "CVE Program",
    ] {
        assert!(credits.contains(&name.to_string()), "{name}: {credits:?}");
    }
    let fortinet = item("story-3c3532fedf54ae06");
    assert_eq!(
        fortinet.kicker.as_deref(),
        Some("THE HACKER NEWS AND\nBLEEPINGCOMPUTER · 10 DEC")
    );
    assert_eq!(
        fortinet.display.as_deref(),
        Some(
            "FORTINET FORTIANALYZER AND\nFORTIMANAGER: KNOWN EXPLOITED\nCVE-2026-147577 · CVSS 9.6\nLISTED 10 DEC · US DUE 13 DEC"
        )
    );
    // No outlet is counted on any news page, and a story without a card
    // keeps its headline whole.
    for (_, shown, _) in &aired {
        assert_eq!(station_contracts::on_air::refusal(shown), None);
    }
    let record = aired
        .iter()
        .find(|(_, shown, _)| shown.starts_with("PATCH NEWS FOR MICROSOFT"))
        .expect("the non-CVE story airs");
    assert!(
        record.1.replace('\n', " ").contains("NEW SECURITY UPDATES"),
        "{}",
        record.1
    );
}

#[test]
fn every_live_story_airs_with_its_headline_or_is_refused_by_name() {
    let mut p = live();
    // A headline no page can hold.
    let long = p
        .views
        .news
        .iter_mut()
        .find(|n| n.story_id == "story-fc01287894ee08d1")
        .unwrap();
    long.title = format!(
        "Patch news for Microsoft: {}",
        "new security updates ".repeat(12)
    );
    let plan = live_plan(&p, 0);
    let aired = headlines(&plan);
    assert!(
        aired.iter().all(|(_, shown, _)| !shown.is_empty()),
        "{aired:?}"
    );
    let refused: Vec<&RejectedPage> = plan
        .rejected
        .iter()
        .filter(|r| r.product_id == "news")
        .collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].evidence_ids, ["news:story-fc01287894ee08d1"]);
    assert!(
        !aired.iter().any(|(id, ..)| id == "story-fc01287894ee08d1"),
        "a story without its headline never airs"
    );
}

#[test]
fn the_measured_tunisia_outage_airs_beside_the_provider_incidents() {
    let plan = live_plan(&live(), 0);
    let radar = scene(&plan, "radar");
    let mapped: Vec<&str> = radar
        .pages
        .iter()
        .filter_map(|page| match &page.body {
            PageBody::Outages { items } => Some(items.iter().map(|o| o.entity_code.as_str())),
            _ => None,
        })
        .flatten()
        .collect();
    // One page: the renderer opens it wide and zooms in on Tunisia
    // (docs/08 "Radar zoom").
    assert_eq!(mapped, ["TN"], "{:?}", radar.pages);
    assert!(
        radar
            .pages
            .iter()
            .any(|p| matches!(&p.body, PageBody::Incidents { items } if items.len() == 2)),
        "{:?}",
        radar.pages
    );
}

#[test]
fn the_stored_vector_only_correction_never_airs() {
    // Revision 2034 carries the correction issued before the fix: the
    // same 9.8 with the vector's E:U revised to E:F.
    let p = live();
    assert_eq!(p.views.corrections.len(), 1);
    let plan = live_plan(&p, 0);
    // Cards keep their vector as data; no text that airs carries one.
    assert!(
        plan.ticker.iter().all(|t| !t.contains("CVSS:")),
        "{:?}",
        plan.ticker
    );
    let mut claims = plan
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .flat_map(|p| &p.claims);
    assert!(claims.all(|c| !c.text.contains("CVSS:")));
    assert!(
        !plan
            .scenes
            .iter()
            .flat_map(|s| &s.pages)
            .any(|p| matches!(p.body, PageBody::Correction { .. })),
        "nothing the station said changed"
    );
}

/// The live consumer advisories name what is affected as the advisory
/// does, who says so and when, and the whole reviewed action, never the
/// category's stock words; what does not fit one page under a correction
/// strip continues on a second, each page crediting what it draws.
#[test]
fn the_live_consumer_advisories_name_the_product_and_the_whole_action() {
    let plan = live_plan(&live(), 0);
    let pages: Vec<(ConsumerItem, Vec<String>)> = scene(&plan, "consumer")
        .pages
        .iter()
        .filter_map(|page| match &page.body {
            PageBody::ConsumerAdvisories { items } => Some(
                items
                    .iter()
                    .map(|i| (i.clone(), page.credits.clone()))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    let flat = |t: &Option<String>| t.as_deref().map(|t| t.replace('\n', " "));
    let adobe: Vec<_> = pages
        .iter()
        .filter(|(i, _)| i.advisory_id.contains("jpcert"))
        .collect();
    let [(adobe, _)] = adobe.as_slice() else {
        panic!("one Adobe page: {adobe:?}")
    };
    let shown = adobe.display.as_ref().unwrap();
    assert_eq!(shown.kicker, "JPCERT/CC · 9 DEC");
    assert_eq!(
        flat(&shown.title).as_deref(),
        Some(
            "SECURITY ALERT: ALERT REGARDING VULNERABILITIES IN ADOBE ACROBAT AND READER (APSB26-204)"
        )
    );
    assert_eq!(
        flat(&shown.action).as_deref(),
        Some("UPDATE ADOBE ACROBAT READER FROM ITS HELP MENU.")
    );
    let router: Vec<_> = pages
        .iter()
        .filter(|(i, _)| i.advisory_id.contains("cert.pl"))
        .collect();
    let [(first_item, _), (second_item, _)] = router.as_slice() else {
        panic!("the router advisory takes two pages: {router:?}")
    };
    let (first, second) = (
        first_item.display.as_ref().unwrap(),
        second_item.display.as_ref().unwrap(),
    );
    assert_eq!(first.kicker, "CERT POLSKA · 8 DEC");
    assert_eq!(
        flat(&first.title).as_deref(),
        Some("VULNERABILITIES IN SDMC NME5410_MESH ROUTER SOFTWARE")
    );
    assert_eq!((first.action.as_ref(), second.title.as_ref()), (None, None));
    assert_eq!(
        flat(&second.action).as_deref(),
        Some(
            "CHECK THE MAKER'S WEBSITE OR APP FOR A FIRMWARE UPDATE FOR THE SDMC NME5410_MESH ROUTER AND INSTALL IT."
        )
    );
    // The first page credits its issuer; the action's page the library too.
    assert_eq!(first_item.credit_ids, first_item.issuer_credit_ids);
    assert!(
        second_item.credit_ids.len() == 2
            && second_item.credit_ids[0] == second_item.issuer_credit_ids[0]
            && second_item.credit_ids[1].starts_with("consumer_actions:"),
        "{:?}",
        second_item.credit_ids
    );
}
