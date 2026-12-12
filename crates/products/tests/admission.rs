//! Admission against the presenter (04 "Scene grammar": reject a page that
//! cannot be presented accurately; page count from reading speed and
//! narration), the no-data ticker, feature choice by eligibility and
//! history, and urgent-first ranking.

pub mod common;

use common::*;

fn vulnerability_cards(plan: &BlockPlan) -> Vec<Vec<String>> {
    scene(plan, "vulnerabilities")
        .pages
        .iter()
        .filter_map(|p| match &p.body {
            PageBody::Vulnerabilities { cards } => {
                Some(cards.iter().map(|c| c.cve_id.clone()).collect())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_refused_page_is_split_and_a_refused_single_item_does_not_air() {
    let publication = publication(6);
    // A board of six cannot be shown whole: it airs as smaller pages.
    let mut checks = Checks {
        max_items: Some(3),
        ..Checks::default()
    };
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let pages = vulnerability_cards(&plan);
    assert_ne!(pages, Vec::<Vec<String>>::new());
    assert!(pages.iter().all(|p| p.len() <= 3), "{pages:?}");
    assert!(
        plan.rejected
            .iter()
            .all(|r| r.product_id != "vulnerabilities"),
        "splitting is not a rejection: {:?}",
        plan.rejected
    );

    // One card whose text cannot be shown never airs, on any page; the
    // refusal is logged with its reason.
    let mut checks = Checks {
        refuse_text: Some("CVE-2099-1002".into()),
        ..Checks::default()
    };
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let pages = vulnerability_cards(&plan);
    assert_ne!(pages, Vec::<Vec<String>>::new());
    assert!(
        pages.iter().flatten().all(|id| id != "CVE-2099-1002"),
        "{pages:?}"
    );
    let rejected = plan
        .rejected
        .iter()
        .find(|r| r.evidence_ids.contains(&"cve:CVE-2099-1002".to_string()))
        .expect("the refusal is recorded");
    assert!(rejected.reasons[0].contains("does not fit"));

    // Nothing presentable: not a cut page, and not source status either,
    // which would say nothing is observed: local continuity guidance.
    let mut checks = Checks {
        refuse_text: Some("CVE-2099".into()),
        ..Checks::default()
    };
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let vulns = scene(&plan, "vulnerabilities");
    assert_eq!(vulns.fallback, Some(Fallback::Continuity));
    assert!(
        vulns.pages.iter().all(|p| kind(&p.body) == "tip"),
        "{vulns:?}"
    );
}

/// Each page lasts what its narration needs (docs/08 "Content sets the
/// pace"): narration that wants 20 s a page lengthens every page, and the
/// pages past the product's 180 s pass cap rotate into the next pass,
/// logged, instead of being cut short.
#[test]
fn narration_sets_each_pages_length_and_the_pass_cap_rotates_the_rest() {
    let publication = publication(30);
    let quick = plan(BLOCK, Some(&publication), NOW);
    let mut checks = Checks {
        narration_frames: 20 * 30,
        ..Checks::default()
    };
    let spoken = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let vulns = |plan: &BlockPlan| scene(plan, "vulnerabilities").clone();
    for page in &vulns(&spoken).pages {
        assert!(page.end_frame - page.start_frame >= 20 * 30, "{page:?}");
    }
    assert!(vulns(&spoken).pages.len() < vulns(&quick).pages.len());
    let rotated = spoken
        .rejected
        .iter()
        .filter(|r| r.product_id == "vulnerabilities")
        .all(|r| r.reasons[0].starts_with("rotated to the next pass"));
    assert!(
        rotated && !spoken.rejected.is_empty(),
        "{:?}",
        spoken.rejected
    );
}

#[test]
fn every_checked_page_is_the_page_that_airs() {
    let publication = publication(9);
    let mut checks = Checks::default();
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    for scene in &plan.scenes {
        for page in &scene.pages {
            assert!(
                checks
                    .seen
                    .iter()
                    .any(|(_, title, items)| title == &page.title && *items == items_on(&page.body)),
                "{} `{}` aired unchecked",
                scene.product_id,
                page.title
            );
        }
    }
}

#[test]
fn no_data_ticker_speaks_to_viewers_with_attributed_guidance() {
    let plan = plan(BLOCK, None, NOW);
    let station = station();
    assert_eq!(
        plan.ticker[0],
        format!(
            "Calm, with no new reports from monitored sources. No report is not the same as no risk. - {}",
            station.name
        )
    );
    assert!(plan.ticker.len() >= 3, "{:?}", plan.ticker);
    for entry in &plan.ticker {
        assert!(!entry.to_lowercase().contains("publication"), "{entry}");
        assert!(!entry.contains('\u{2026}'), "{entry}");
        assert!(entry.ends_with(&format!(" - {}", station.name)), "{entry}");
    }
    // Tips appear whole: every sentence of a tip is somewhere on the line.
    let tips: Vec<&String> = plan
        .ticker
        .iter()
        .filter(|t| t.starts_with("Tip: "))
        .collect();
    assert_ne!(tips, Vec::<&String>::new());
    let heading = tips[0]
        .trim_start_matches("Tip: ")
        .split(". ")
        .next()
        .unwrap();
    let tip = station
        .tips
        .iter()
        .find(|t| t.heading == heading)
        .expect("a reviewed tip");
    let line = plan.ticker.join(" ");
    for sentence in tip.text.split(". ") {
        assert!(line.contains(sentence.trim_end_matches('.')), "{sentence}");
    }
    // Rotates with the block.
    assert_ne!(plan.ticker, plan_at_none(BLOCK + 1).ticker);
}

fn plan_at_none(block: u64) -> BlockPlan {
    plan(block, None, (block * 600).cast_signed())
}

fn feature_block(mode: &str) -> u64 {
    let design = design();
    (BLOCK..BLOCK + 6)
        .find(|b| {
            station_playout::feature_mode(&design, *b) == station_playout::FeatureMode::named(mode)
        })
        .unwrap()
}

#[test]
fn every_feature_mode_keeps_its_minute_and_airs_its_fallback_when_empty() {
    let design = design();
    let station = station();
    let block = feature_block("media");
    let compile_at = |publication: Option<&Publication>| {
        compile_with_history(
            &design,
            &station,
            &compile_block(&design, block, block * 600),
            publication,
            (block * 600).cast_signed(),
            &AiredHistory::default(),
            &mut Checks::default(),
        )
    };
    let with_media = compile_at(Some(&publication(4)));
    assert_eq!(scene(&with_media, "feature").product_id, "media");
    assert_eq!(scene(&with_media, "feature").fallback, None);
    // Without data the turn stays media's: its own fallback, source
    // status, says so, and no other mode takes the minute.
    let empty = compile_at(None);
    let feature = scene(&empty, "feature");
    assert_eq!(feature.product_id, "media");
    assert_eq!(feature.fallback, Some(Fallback::SourceStatus));
}

#[test]
fn a_feature_product_with_records_that_cannot_be_shown_airs_guidance_not_source_status() {
    let publication = publication(4);
    let block = feature_block("media");
    let mut checks = Checks {
        refuse_text: Some("Synthetic topic".into()),
        ..Checks::default()
    };
    let plan = plan_checked(
        block,
        Some(&publication),
        (block * 600).cast_signed(),
        &mut checks,
    );
    let feature = scene(&plan, "feature");
    assert_eq!(feature.product_id, "media");
    // Media's catalog fallback is source status, which would say nothing
    // is observed; its records exist, so local continuity airs instead.
    assert_eq!(feature.fallback, Some(Fallback::Continuity));
    assert!(
        feature.pages.iter().all(|p| kind(&p.body) == "tip"),
        "{feature:?}"
    );
}

/// The vulnerability board rotates every card in turn (user review: urgent
/// cards that led every block froze the board): a ransomware card that
/// aired a minute ago waits behind every card that aired before it. The
/// urgency rule for other records is `rotation`'s own test.
#[test]
fn the_board_rotates_an_urgent_card_that_just_aired_behind_the_rest() {
    let design = design();
    let mut publication = publication(12);
    for card in &mut publication.views.vulnerabilities {
        card.known_ransomware_use = Some(false);
        card.kev_due_date = Some("2099-03-01".into());
    }
    // The stalest card is urgent (ransomware use) and aired a minute ago.
    let urgent = publication.views.vulnerabilities.len() - 1;
    publication.views.vulnerabilities[urgent].known_ransomware_use = Some(true);
    publication.views.vulnerabilities[urgent].kev_date_added = Some("2098-01-01".into());
    let urgent_id = publication.views.vulnerabilities[urgent].cve_id.clone();
    let mut history = AiredHistory::default();
    history.record(&format!("cve:{urgent_id}"), NOW - 60);
    let plan = compile_with_history(
        &design,
        &station(),
        &compile_block(&design, BLOCK, BLOCK * 600),
        Some(&publication),
        NOW,
        &history,
        &mut Checks::default(),
    );
    let pages = vulnerability_cards(&plan);
    let board: Vec<&String> = pages.iter().take(2).flatten().collect();
    assert_eq!(board.len(), 12, "{pages:?}");
    assert_eq!(board.last(), Some(&&urgent_id), "{pages:?}");
}

/// A vulnerability page credits only claims it draws: the board and
/// detail draw no guidance line, so a card's guidance claim is neither
/// credited nor said there (design report "Credits band").
#[test]
fn a_card_page_credits_no_guidance_it_does_not_draw() {
    let mut p = publication(1);
    p.credits.push(credit("owasp", "OWASP"));
    p.claims.push(PublishedClaim {
        claim_id: "claim-action".into(),
        text: "Apply the vendor update. Guidance: OWASP Cheat Sheet Series 2026.".into(),
        kind: "local".into(),
        verification: "local".into(),
        credit_ids: ids("owasp"),
    });
    p.views.vulnerabilities[0].action_claim_id = Some("claim-action".into());
    let aired = plan(BLOCK, Some(&p), NOW);
    let page = &scene(&aired, "vulnerabilities").pages[0];
    assert_eq!(page.claims, []);
    assert!(!page.credit_ids.contains(&"owasp".to_string()));
    assert!(!page.credits.contains(&"OWASP".to_string()));
    // The catalog and probability lines on the ticker name their own
    // sources only.
    let kev = aired
        .ticker
        .iter()
        .filter(|e| e.contains("known exploited"));
    assert!(kev.clone().count() > 0, "{:?}", aired.ticker);
    assert!(
        kev.chain(aired.ticker.iter().filter(|e| e.contains("chance")))
            .all(|e| !e.contains("OWASP"))
    );

    // A claim id the publication does not hold puts nothing on the page.
    p.views.vulnerabilities[0].action_claim_id = Some("missing".into());
    p.claims.clear();
    let aired = plan(BLOCK, Some(&p), NOW);
    let page = &scene(&aired, "vulnerabilities").pages[0];
    assert_eq!(page.claims, []);
    assert!(!page.credit_ids.contains(&"owasp".to_string()));
}

/// The consumer page airs only advisories the newsroom matched to a
/// reviewed consumer category, as their station claims with the reviewed
/// action; never an issuer's own title or identifier. With none it airs
/// its catalog fallback instead of the general advisory list.
#[test]
fn the_consumer_page_airs_only_consumer_advisories_as_station_claims() {
    let publication = publication(6);
    let live = plan(BLOCK, Some(&publication), NOW);
    let consumer = scene(&live, "consumer");
    assert_eq!(consumer.fallback, None);
    let items: Vec<_> = consumer
        .pages
        .iter()
        .flat_map(|p| match &p.body {
            PageBody::ConsumerAdvisories { items } => items.clone(),
            other => panic!("not a consumer page: {}", kind(other)),
        })
        .collect();
    let mut ids: Vec<&str> = items.iter().map(|i| i.advisory_id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["EX-ADV-000", "EX-ADV-003"]);
    for item in &items {
        assert!(
            item.title.starts_with("On the radar for example phones"),
            "{item:?}"
        );
        let actions: Vec<&str> = item.actions.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(actions, ["Install the latest system update."]);
        assert!(!item.title.contains("Synthetic advisory"), "{item:?}");
    }

    let mut general_only = publication.clone();
    general_only.views.consumer_advisories.clear();
    let fallback = plan(BLOCK, Some(&general_only), NOW);
    let consumer = scene(&fallback, "consumer");
    assert_eq!(consumer.fallback, Some(Fallback::Evergreen));
    assert!(
        consumer.pages.iter().all(|p| !matches!(
            p.body,
            PageBody::Advisories { .. } | PageBody::ConsumerAdvisories { .. }
        )),
        "the general advisory list never stands in"
    );
}

/// A brief that names the outlet it credits is not credited twice on the
/// ticker; one that does not name it keeps its " - Outlet" credit.
#[test]
fn a_ticker_headline_that_names_its_outlet_is_not_credited_twice() {
    let mut p = publication(2);
    p.views.news[0].title =
        "Patch news for Example Corp: new security updates, reported by Example News.".into();
    let aired = plan(BLOCK, Some(&p), NOW);
    let entry = |start: &str| {
        aired
            .ticker
            .iter()
            .find(|e| e.starts_with(start))
            .unwrap_or_else(|| panic!("{start}: {:?}", aired.ticker))
            .clone()
    };
    assert_eq!(
        entry("Patch news for Example Corp"),
        "Patch news for Example Corp: new security updates, reported by Example News."
    );
    assert!(entry("Synthetic headline 1").ends_with(" - Example News"));
}
