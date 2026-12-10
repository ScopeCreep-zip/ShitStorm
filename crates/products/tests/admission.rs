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
    assert!(!pages.is_empty());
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
    assert!(!pages.is_empty());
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

    // Nothing presentable: the product's own source status, not a cut page.
    let mut checks = Checks {
        refuse_text: Some("CVE-2099".into()),
        ..Checks::default()
    };
    let plan = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let vulns = scene(&plan, "vulnerabilities");
    assert_eq!(vulns.fallback, Some(Fallback::SourceStatus));
    assert!(vulns.pages.iter().all(|p| kind(&p.body) == "source_status"));
}

#[test]
fn narration_time_sizes_pages_so_fewer_fit_the_slot() {
    let publication = publication(30);
    let quick = plan(BLOCK, Some(&publication), NOW);
    let mut checks = Checks {
        narration_frames: 20 * 30,
        ..Checks::default()
    };
    let spoken = plan_checked(BLOCK, Some(&publication), NOW, &mut checks);
    let count = |plan: &BlockPlan| scene(plan, "vulnerabilities").pages.len();
    assert!(count(&spoken) < count(&quick));
    for page in &scene(&spoken, "vulnerabilities").pages {
        assert!(page.end_frame - page.start_frame >= 20 * 30);
    }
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
    assert!(!tips.is_empty());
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
    (BLOCK..BLOCK + 5)
        .find(|b| design.flavor.feature_rotation[usize::try_from(b % 5).unwrap()] == mode)
        .unwrap()
}

#[test]
fn feature_airs_the_eligible_mode_that_aired_least_recently() {
    let design = design();
    let station = station();
    let publication = publication(4);
    let block = feature_block("media");
    let compile_at = |history: &AiredHistory| {
        compile_with_history(
            &design,
            &station,
            &compile_block(&design, block),
            Some(&publication),
            (block * 600).cast_signed(),
            history,
            &mut Checks::default(),
        )
    };
    // No history: the clock's mode, since it is eligible.
    assert_eq!(
        scene(&compile_at(&AiredHistory::default()), "feature").product_id,
        "media"
    );
    // Media aired recently and trends never: trends.
    let mut history = AiredHistory::default();
    for product in ["media", "regional", "education", "feature"] {
        history.record_product(product, NOW - 60);
    }
    assert_eq!(scene(&compile_at(&history), "feature").product_id, "trends");
    // With no data, only education is eligible, whatever the clock says.
    let empty = compile_with_history(
        &design,
        &station,
        &compile_block(&design, block),
        None,
        (block * 600).cast_signed(),
        &AiredHistory::default(),
        &mut Checks::default(),
    );
    assert_eq!(scene(&empty, "feature").product_id, "education");
}

#[test]
fn a_feature_product_that_cannot_be_shown_uses_its_own_catalog_fallback() {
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
    // Media's catalog fallback is source status, not the slot's evergreen.
    assert_eq!(feature.fallback, Some(Fallback::SourceStatus));
    let media_sources: Vec<String> = station()
        .sources
        .rows("media", &[])
        .into_iter()
        .map(|r| r.source_id)
        .collect();
    for page in &feature.pages {
        match &page.body {
            PageBody::SourceStatus { sources, .. } => {
                assert!(sources.iter().all(|s| media_sources.contains(&s.source_id)));
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn an_urgent_record_is_never_held_behind_routine_ones_by_the_cooldown() {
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
        &compile_block(&design, BLOCK),
        Some(&publication),
        NOW,
        &history,
        &mut Checks::default(),
    );
    let pages = vulnerability_cards(&plan);
    assert_eq!(pages[0][0], urgent_id, "{pages:?}");
}

#[test]
fn a_card_carries_its_resolved_action_claim_and_its_credit() {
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
    assert_eq!(page.claims, p.claims);
    assert!(page.credit_ids.contains(&"owasp".to_string()));
    assert!(page.credits.contains(&"OWASP".to_string()));
    // The action's credit stays with the action: the catalog and
    // probability lines on the ticker name their own sources only.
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
    assert!(page.claims.is_empty());
    assert!(!page.credit_ids.contains(&"owasp".to_string()));
}
