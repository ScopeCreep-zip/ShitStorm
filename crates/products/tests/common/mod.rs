//! Fixtures shared by the product compiler tests: the repository contracts
//! and a synthetic publication.

pub use std::path::PathBuf;

pub use station_contracts::publication::*;
pub use station_contracts::scene::{BlockPlan, Page, PageBody, Scene, SourceRow, SourceState};
pub use station_contracts::{Design, Fallback};
pub use station_playout::compile_block;
pub use station_products::{
    AiredHistory, BULLETIN_COOLDOWN_SECONDS, BULLETIN_MAX_SECONDS, LIMITS, PageCheck, Presenter,
    Station, check_plan, compile, compile_with_history, needs_credit,
};

/// A presenter for compiler tests: accepts every page and asks no narration
/// time, unless a rule says otherwise.
#[derive(Debug, Default, Clone)]
pub struct Checks {
    /// Refuse pages with more items than this.
    pub max_items: Option<usize>,
    /// Refuse pages whose items mention this text anywhere.
    pub refuse_text: Option<String>,
    /// Narration each page asks for, in frames.
    pub narration_frames: u64,
    /// Every page checked, as (product, title, items).
    pub seen: Vec<(String, String, usize)>,
}

/// Up next's rows a page in the renderer (`pages/mod.rs`).
pub const UP_NEXT_ROWS: usize = 6;

pub fn items_on(body: &PageBody) -> usize {
    item_count(body).0.max(1)
}

impl Presenter for Checks {
    fn check(&mut self, page: &PageCheck<'_>) -> Result<(), Vec<String>> {
        let p = page.page();
        let items = items_on(&p.body);
        self.seen
            .push((page.product_id.to_string(), p.title.clone(), items));
        if self.max_items.is_some_and(|max| items > max) {
            return Err(vec![format!("{items} items")]);
        }
        // The renderer draws six up-next rows a page.
        if matches!(&p.body, PageBody::UpNext { entries } if entries.len() > UP_NEXT_ROWS) {
            return Err(vec![format!("{items} rows")]);
        }
        if let Some(text) = &self.refuse_text
            && format!("{:?}", p.body).contains(text.as_str())
        {
            return Err(vec![format!("text does not fit: `{text}`")]);
        }
        Ok(())
    }

    fn narration_frames(&mut self, _page: &PageCheck<'_>) -> u64 {
        self.narration_frames
    }

    fn on_map(&self, _alpha2: &str) -> bool {
        true
    }
}

/// 2099-01-02 12:00:00 UTC, a block boundary.
pub const NOW: i64 = 4_070_908_800 + 86_400 + 12 * 3600;
pub const BLOCK: u64 = NOW as u64 / 600;

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn design() -> Design {
    let design = Design::load(&root()).expect("contracts load");
    design.validate().expect("contracts are consistent");
    design
}

pub fn station() -> Station {
    Station::load(&root()).expect("station and evergreen load")
}

pub fn ids(id: &str) -> Vec<String> {
    vec![id.to_string()]
}

pub fn credit(id: &str, name: &str) -> Credit {
    Credit {
        id: id.into(),
        source_id: id.into(),
        display_name: name.into(),
        spoken_name: format!("{name} spoken"),
        evidence_unix: Some(NOW - 900),
        advisory_id: None,
        public_url: None,
        retrospective: false,
    }
}

/// Every third advisory is for home users, with its station claims.
fn with_consumer_advisories(mut p: Publication) -> Publication {
    for i in (0..p.views.advisories.len()).step_by(3) {
        let (page, claims) = consumer_advisory(i);
        p.views.consumer_advisories.push(page);
        p.claims.extend(claims);
    }
    p
}

/// The consumer page of synthetic advisory `i`, with its title and action
/// claims.
fn consumer_advisory(i: usize) -> (ConsumerAdvisory, [PublishedClaim; 2]) {
    let claim = |part: &str, text: String| PublishedClaim {
        claim_id: format!("consumer-{i}-{part}"),
        text,
        kind: "external".into(),
        verification: "attributed".into(),
        credit_ids: ids("kev"),
    };
    let page = ConsumerAdvisory {
        advisory_id: format!("EX-ADV-{i:03}"),
        title_claim_id: format!("consumer-{i}-title"),
        body_claim_ids: vec![],
        action_claim_ids: vec![format!("consumer-{i}-action")],
    };
    let claims = [
        claim(
            "title",
            format!("On the radar for example phones: a security advisory {i}."),
        ),
        claim("action", "Install the latest system update.".into()),
    ];
    (page, claims)
}

/// Synthetic advisory and headline `i`.
fn text_items(views: &mut Views, i: usize) {
    views.advisories.push(AdvisoryItem {
        display: None,
        advisory_id: format!("EX-ADV-{i:03}"),
        title: format!("Synthetic advisory number {i} about an example product line"),
        cve_ids: vec![],
        published_unix: Some(NOW - 7200 - i64::try_from(i).unwrap()),
        overflow_credit_ids: vec![],
        credit_ids: ids("kev"),
        consumer: None,
    });
    views.news.push(NewsItem {
        display: None,
        kicker: None,
        product: None,
        story_id: format!("story-{i:03}"),
        title: format!("Synthetic headline {i}: example vendor ships a fix for an example flaw"),
        cve_ids: vec![],
        published_unix: Some(NOW - 1800 - i64::try_from(i).unwrap()),
        overflow_credit_ids: vec![],
        unconfirmed: None,
        credit_ids: ids("news"),
    });
}

/// A synthetic publication with `n` items in every list view.
pub fn publication(n: usize) -> Publication {
    let mut views = Views::default();
    if n > 0 {
        for (i, scope) in Scope::ALL.into_iter().enumerate() {
            views.conditions.push(ScopeAssessment {
                current: if i % 2 == 0 {
                    CurrentCondition::NoNewReports
                } else {
                    CurrentCondition::LocalizedIncident
                },
                outlook: if i % 3 == 0 {
                    ThreatOutlook::Watch
                } else {
                    ThreatOutlook::Unknown
                },
                current_event_count: u32::try_from(i).unwrap(),
                outlook_event_count: 1,
                evidence_unix: Some(NOW - 600),
                credit_ids: ids("kev"),
                // The condition rests on the status monitor, the watch on
                // the catalog, whose evidence holds for a day.
                current_credit_ids: ids("status"),
                outlook_credit_ids: if i % 3 == 0 { ids("kev") } else { vec![] },
                outlook_valid_until_unix: (i % 3 == 0).then_some(NOW + 86_400),
                unknown_reason: None,
                ..ScopeAssessment::unknown(scope)
            });
        }
        views.kev_trend = Some(KevTrend {
            days: (1..=7)
                .map(|d| KevDay {
                    date: format!("2098-12-{:02}", 24 + d),
                    additions: d,
                    complete: true,
                })
                .collect(),
            last_7_days: 28,
            previous_7_days: 12,
            catalog_total: 1500,
            credit_ids: ids("kev"),
        });
    }
    for i in 0..n {
        views.vulnerabilities.push(VulnerabilityCard {
            cve_id: format!("CVE-2099-{:04}", 1000 + i),
            vendor: Some("Example Corp".into()),
            product: Some(format!("Gateway {i}")),
            name: Some("Synthetic test vulnerability".into()),
            kev_date_added: Some(format!("2099-01-{:02}", 1 + i % 2)),
            kev_due_date: Some("2099-01-23".into()),
            known_ransomware_use: (i % 5 == 0).then_some(true),
            cvss_score: Some(9.8),
            cvss_version: Some("3.1".into()),
            cvss_issuer: Some("Example CNA".into()),
            epss_probability: Some(0.5),
            epss_date: Some("2099-01-01".into()),
            fix_available: Some(true),
            credit_ids: vec!["kev".into(), "epss".into()],
            ..Default::default()
        });
        views.patches.push(PatchItem {
            vendor: "Example Corp".into(),
            product: format!("Router {i}"),
            advisory_id: format!("EX-SA-2099-{i:03}"),
            cve_ids: ids("CVE-2099-1000"),
            fixed_version: Some("2.0.1".into()),
            deadline: (i % 2 == 0).then(|| "2099-01-20".to_string()),
            published_unix: Some(NOW - 3600 - i64::try_from(i).unwrap()),
            credit_ids: ids("vendor"),
            ..Default::default()
        });
        text_items(&mut views, i);
        views.incidents.push(IncidentItem {
            incident_id: format!("inc-{i:03}"),
            provider: format!("Example Cloud {i}"),
            title: "Synthetic elevated error rates".into(),
            phase: IncidentPhase::Disruption,
            provider_severity: Some(IncidentSeverity::Major),
            components: vec!["API".into()],
            component_states: vec![station_contracts::extension::ComponentState {
                name: "API".into(),
                status: station_contracts::extension::ComponentStatus::PartialOutage,
            }],
            started_unix: Some(NOW - 5000),
            updated_unix: Some(NOW - 1000),
            overflow_credit_ids: vec![],
            credit_ids: ids("status"),
        });
        views.outages.push(OutageItem {
            event_id: format!("out-{i:03}"),
            entity_type: "country".into(),
            entity_code: "XX".into(),
            entity_name: format!("Exampleland {i}"),
            scope: Some("national".into()),
            cause: None,
            ongoing: true,
            started_unix: Some(NOW - 4000),
            ended_unix: None,
            credit_ids: ids("outages"),
            overflow_credit_ids: vec![],
            coverage: None,
            units: None,
            measured_by: None,
            window_start_unix: None,
            window_end_unix: None,
            countries: Vec::new(),
        });
        views.media.push(MediaItem {
            query_id: format!("q-{i}"),
            label: format!("Synthetic topic {i}"),
            matched: 10 + i as u64,
            total: 5000,
            window_start_unix: NOW - 86_400,
            window_end_unix: NOW - 3600,
            credit_ids: ids("media"),
            points: Vec::new(),
        });
    }
    views.source_health.push(SourceHealth {
        source_id: "kev".into(),
        display_name: "Example KEV".into(),
        freshness: Freshness::Current,
        last_success_unix: Some(NOW - 900),
    });
    with_consumer_advisories(Publication {
        schema_version: PUBLICATION_SCHEMA_VERSION,
        publication_id: "synthetic-test".into(),
        revision: 7,
        created_unix: NOW - 300,
        valid_until_unix: NOW + 86_400,
        policy_version: "test".into(),
        credits: vec![
            credit("kev", "Example KEV"),
            credit("epss", "Example EPSS"),
            credit("vendor", "Example Corp PSIRT"),
            credit("news", "Example News"),
            credit("status", "Example Cloud Status"),
            credit("outages", "Example Outage Monitor"),
            credit("media", "Example Media Index"),
        ],
        claims: Vec::new(),
        views,
    })
}

pub fn plan(block: u64, publication: Option<&Publication>, now: i64) -> BlockPlan {
    plan_checked(block, publication, now, &mut Checks::default())
}

pub fn plan_checked(
    block: u64,
    publication: Option<&Publication>,
    now: i64,
    checks: &mut Checks,
) -> BlockPlan {
    let design = design();
    compile(
        &design,
        &station(),
        &compile_block(&design, block, block * 600),
        publication,
        now,
        checks,
    )
}

pub fn scene<'a>(plan: &'a BlockPlan, slot_product: &str) -> &'a Scene {
    let design = design();
    let index = design
        .flavor
        .slots
        .iter()
        .position(|s| s.product_id == slot_product)
        .unwrap();
    &plan.scenes[index]
}

pub fn kind(body: &PageBody) -> &'static str {
    match body {
        PageBody::Ident { .. } => "ident",
        PageBody::Conditions { .. } => "conditions",
        PageBody::Incidents { .. } => "incidents",
        PageBody::Outages { .. } => "outages",
        PageBody::Vulnerabilities { .. } => "vulnerabilities",
        PageBody::Patches { .. } => "patches",
        PageBody::Advisories { .. } => "advisories",
        PageBody::ConsumerAdvisories { .. } => "consumer_advisories",
        PageBody::News { .. } => "news",
        PageBody::Media { .. } => "media",
        PageBody::Trend { .. } => "trend",
        PageBody::History { .. } => "history",
        PageBody::Tip { .. } => "tip",
        PageBody::UpNext { .. } => "up_next",
        PageBody::SourceStatus { .. } => "source_status",
        PageBody::Bulletin { .. } => "bulletin",
        PageBody::Correction { .. } => "correction",
        PageBody::Recap { .. } => "recap",
        PageBody::LocalForecast { .. } => "local_forecast",
        PageBody::ExtendedForecast { .. } => "extended_forecast",
    }
}

pub fn item_count(body: &PageBody) -> (usize, usize) {
    match body {
        PageBody::Conditions { rows } => (rows.len(), LIMITS.condition_rows),
        PageBody::Incidents { items } => (items.len(), LIMITS.incidents),
        PageBody::Outages { items } => (items.len(), LIMITS.outages),
        PageBody::Vulnerabilities { cards } => (cards.len(), LIMITS.vulnerability_cards),
        PageBody::Patches { items } => (items.len(), LIMITS.patches),
        PageBody::Advisories { items } => (items.len(), LIMITS.advisories),
        PageBody::ConsumerAdvisories { items } => (items.len(), LIMITS.advisories),
        PageBody::News { items } => (items.len(), LIMITS.headlines),
        PageBody::Media { items } => (items.len(), LIMITS.media_rows),
        PageBody::UpNext { entries } => (entries.len(), UP_NEXT_ROWS),
        PageBody::SourceStatus { sources, .. } => (sources.len(), LIMITS.source_rows),
        _ => (0, 0),
    }
}

/// A scoped, credited synthetic bulletin valid for an hour from `NOW`.
pub fn bulletin() -> BulletinItem {
    BulletinItem {
        bulletin_id: "bul-1".into(),
        headline: "Synthetic test bulletin: example agency urges immediate update".into(),
        action: Some("Update Example Gateway to version 2.0.1.".into()),
        expires_unix: NOW + 3600,
        credit_ids: ids("kev"),
        scope: Some(Scope::Enterprise),
        ..Default::default()
    }
}
