//! Editorial gates: strategic outlook, bulletin scope, page provenance and
//! least-recently-aired rotation.

use std::path::PathBuf;

use station_contracts::Design;
use station_contracts::publication::{
    BulletinItem, Credit, NewsItem, PUBLICATION_SCHEMA_VERSION, Publication, Scope,
    ScopeAssessment, StrategicSignificance, ThreatOutlook, Views,
};
use station_contracts::scene::{BlockPlan, PageBody, Scene};
use station_playout::compile_block;

use crate::{AiredHistory, PageCheck, Presenter, Station, compile, compile_with_history};

/// Every page can be presented and narration asks no time.
struct AcceptAll;

impl Presenter for AcceptAll {
    fn check(&mut self, _page: &PageCheck<'_>) -> Result<(), Vec<String>> {
        Ok(())
    }

    fn narration_frames(&mut self, _page: &PageCheck<'_>) -> u64 {
        0
    }

    fn on_map(&self, _alpha2: &str) -> bool {
        true
    }
}

/// 2099-01-02 12:00:00 UTC, a block boundary.
const NOW: i64 = 4_070_908_800 + 86_400 + 12 * 3600;
const BLOCK: u64 = NOW.cast_unsigned() / 600;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn design() -> Design {
    Design::load(&root()).expect("contracts load")
}

fn publication(news: usize) -> Publication {
    let mut views = Views::default();
    for scope in Scope::ALL {
        views.conditions.push(ScopeAssessment {
            outlook: ThreatOutlook::Watch,
            credit_ids: vec!["kev".into()],
            ..ScopeAssessment::unknown(scope)
        });
    }
    for i in 0..news {
        views.news.push(NewsItem {
            display: None,
            kicker: None,
            product: None,
            story_id: format!("story-{i:02}"),
            // Long enough that not every headline fits the slot, short
            // enough for the page's five headline lines.
            title: format!("Synthetic headline {i} {}", "word ".repeat(18)),
            cve_ids: vec![],
            published_unix: Some(NOW - 600 - i64::try_from(i).unwrap()),
            credit_ids: vec!["news".into()],
            overflow_credit_ids: vec![],
            unconfirmed: None,
        });
    }
    let credit = |id: &str| Credit {
        id: id.into(),
        source_id: id.into(),
        display_name: format!("Example {id}"),
        spoken_name: format!("Example {id}"),
        evidence_unix: Some(NOW - 900),
        advisory_id: None,
        public_url: None,
        retrospective: false,
    };
    Publication {
        schema_version: PUBLICATION_SCHEMA_VERSION,
        publication_id: "editorial-test".into(),
        revision: 4,
        created_unix: NOW - 300,
        valid_until_unix: NOW + 7200,
        policy_version: "test".into(),
        credits: vec![credit("kev"), credit("news")],
        claims: Vec::new(),
        views,
    }
}

fn plan_with(block: u64, publication: &Publication, history: &AiredHistory) -> BlockPlan {
    let design = design();
    let station = Station::load(&root()).expect("station loads");
    compile_with_history(
        &design,
        &station,
        &compile_block(&design, block, block * 600),
        Some(publication),
        (block * 600).cast_signed(),
        history,
        &mut AcceptAll,
    )
}

fn plan(block: u64, publication: &Publication) -> BlockPlan {
    let design = design();
    let station = Station::load(&root()).expect("station loads");
    let rundown = compile_block(&design, block, block * 600);
    compile(
        &design,
        &station,
        &rundown,
        Some(publication),
        (block * 600).cast_signed(),
        &mut AcceptAll,
    )
}

fn scene<'a>(plan: &'a BlockPlan, slot_product: &str) -> &'a Scene {
    let index = design()
        .flavor
        .slots
        .iter()
        .position(|s| s.product_id == slot_product)
        .expect("slot exists");
    &plan.scenes[index]
}

fn strategic_block() -> u64 {
    let design = design();
    (BLOCK..BLOCK + 6)
        .find(|b| {
            station_playout::feature_mode(&design, *b) == station_playout::FeatureMode::Strategic
        })
        .expect("strategic mode in rotation")
}

#[test]
fn strategic_outlook_airs_only_strategic_assessments() {
    let block = strategic_block();
    // Threat outlooks alone never fill the strategic feature: the turn
    // keeps its minute and airs the slot's evergreen fallback, under a
    // title of its own, never the education turn's (docs/08 "Strategic
    // fallback title").
    let mut publication = publication(0);
    let feature = scene(&plan(block, &publication), "feature").clone();
    assert_eq!(feature.product_id, "feature");
    assert_eq!(feature.fallback, Some(crate::Fallback::Evergreen));
    assert!(
        feature
            .pages
            .iter()
            .all(|p| matches!(p.body, PageBody::Tip { .. }) && p.title == "Security basics")
    );

    publication.views.conditions[2].strategic_significance = StrategicSignificance::Realized;
    let aired = plan(block, &publication);
    let feature = scene(&aired, "feature");
    assert_eq!(feature.fallback, None);
    match &feature.pages[0].body {
        PageBody::Conditions { rows } => {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].scope, Scope::ALL[2]);
            assert_eq!(
                rows[0].strategic_significance,
                StrategicSignificance::Realized
            );
            assert_eq!(
                rows[0].outlook,
                ThreatOutlook::Unknown,
                "outlook is not restated"
            );
        }
        other => panic!("{other:?}"),
    }
}

fn bulletin(scope: Option<Scope>) -> BulletinItem {
    BulletinItem {
        bulletin_id: "b-1".into(),
        headline: "Example agency urges an update".into(),
        action: None,
        expires_unix: NOW + 1800,
        credit_ids: vec!["kev".into()],
        scope,
        issued_unix: Some(NOW - 240),
        issuer: Some("Example kev".into()),
    }
}

#[test]
fn bulletin_without_scope_does_not_air_and_scope_and_issue_time_reach_the_page() {
    let mut publication = publication(3);
    publication.views.bulletins.push(bulletin(None));
    let unscoped = plan(BLOCK, &publication);
    assert!(unscoped.alert.is_none());
    assert!(
        unscoped
            .scenes
            .iter()
            .flat_map(|s| &s.pages)
            .all(|p| !matches!(p.body, PageBody::Bulletin { .. }))
    );

    publication.views.bulletins[0] = bulletin(Some(Scope::Enterprise));
    let aired = plan(BLOCK, &publication);
    let page = aired
        .scenes
        .iter()
        .flat_map(|s| &s.pages)
        .find(|p| matches!(p.body, PageBody::Bulletin { .. }))
        .expect("the scoped bulletin airs");
    match &page.body {
        PageBody::Bulletin { item } => {
            assert!(
                item.headline.starts_with("Scope: Enterprise. "),
                "{}",
                item.headline
            );
            assert_eq!(item.scope, Some(Scope::Enterprise));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(page.as_of_unix, Some(NOW - 240), "issue time is the as-of");
    assert_eq!(
        page.expires_unix,
        Some(NOW + 1800),
        "the bulletin's own expiry"
    );
    assert_eq!(page.evidence_ids, ["bulletin:b-1"]);
    assert_eq!(page.credit_ids, ["kev"]);
}

#[test]
fn pages_carry_provenance_and_local_pages_none() {
    let aired = plan(BLOCK, &publication(2));
    let news = scene(&aired, "news");
    let page = news
        .pages
        .iter()
        .find(|p| matches!(p.body, PageBody::News { .. }))
        .expect("news page");
    assert_eq!(page.credit_ids, ["news"]);
    // One headline a page, as the renderer's news page draws.
    assert_eq!(page.evidence_ids, ["news:story-00"]);
    assert_eq!(page.expires_unix, Some(NOW + 7200));
    let ident = &scene(&aired, "station-id").pages[0];
    assert!(ident.credit_ids.is_empty() && ident.evidence_ids.is_empty());
    assert_eq!(ident.expires_unix, None);
}

fn news_ids(plan: &BlockPlan) -> Vec<String> {
    scene(plan, "news")
        .pages
        .iter()
        .flat_map(|p| p.evidence_ids.clone())
        .collect()
}

#[test]
fn recently_aired_records_rotate_behind_fresh_ones() {
    // More than twice the headlines the pass cap lets one pass air, so a
    // second pass can be filled from those the first left out.
    const N: usize = 40;
    let publication = publication(N);
    let first = news_ids(&plan_with(BLOCK, &publication, &AiredHistory::default()));
    assert!(!first.is_empty() && 2 * first.len() <= N, "{first:?}");

    // Everything that aired 10 minutes ago waits behind what did not.
    let mut history = AiredHistory::default();
    for id in &first {
        history.record(id, NOW - 600);
    }
    let second = news_ids(&plan_with(BLOCK, &publication, &history));
    assert!(second.iter().all(|id| !first.contains(id)), "{second:?}");

    // Once everything has aired inside the cooldown, the least recently
    // aired comes back first.
    let mut history = AiredHistory::default();
    for (n, id) in (0..N).map(|i| format!("news:story-{i:02}")).enumerate() {
        history.record(&id, NOW - 1000 + i64::try_from(n).unwrap());
    }
    let third = news_ids(&plan_with(BLOCK, &publication, &history));
    assert_eq!(third[0], "news:story-00");
}
