//! Plans compiled from a publication captured on air (revision 2034 of
//! 10 December 2026, `fixtures/live-rev2034.json`): six audiences, half of
//! them unknown, seven headlines, six of them structured briefs whose CVE
//! the publication carries a card for.

pub mod common;

use common::*;
use station_contracts::scene::RejectedPage;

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

#[test]
fn a_structured_story_shows_its_cves_facts_and_names_its_outlets() {
    let plan = live_plan(&live(), 0);
    let aired = headlines(&plan);
    let (_, shown, credits) = aired
        .iter()
        .find(|(id, ..)| id == "story-ef7bddbc9efc51ff")
        .expect("the .NET Framework story airs");
    assert_eq!(
        shown,
        "MICROSOFT .NET FRAMEWORK\nCVE-2026-142748 · CVSS 9.8\nEXPLOITED 9 DEC · DUE 12 DEC\n\
         REPORTED BY SANS INTERNET STORM\nCENTER AND THE HACKER NEWS"
    );
    // The card's facts are credited beside the outlets.
    for name in [
        "SANS Internet Storm Center",
        "The Hacker News",
        "CISA",
        "CVE Program",
    ] {
        assert!(credits.contains(&name.to_string()), "{name}: {credits:?}");
    }
    // Two outlets that do not fit by name beside a two-line product: the
    // first is named, the other counted.
    let (_, fortinet, _) = aired
        .iter()
        .find(|(id, ..)| id == "story-3c3532fedf54ae06")
        .expect("the Fortinet story airs");
    assert!(
        fortinet.ends_with("BY THE HACKER NEWS AND 1 MORE"),
        "{fortinet}"
    );
    assert!(fortinet.contains("CVSS 9.6"), "{fortinet}");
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
