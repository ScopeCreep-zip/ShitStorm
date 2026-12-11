//! The v0.21 design rules the layout must keep: minimum type sizes, the
//! caption band left alone, the correction strip as an overlay, and honest
//! page capacity with a visible "continued" count.

use super::common::{
    NOW, assert_opaque, count_color, dump, fixture_plan, frame, ink, region, renderer,
    single_page_plan,
};
use station_contracts::publication::{
    ActionUrgency, BulletinItem, CurrentCondition, IncidentItem, IncidentPhase, IncidentSeverity,
    OutageItem, Scope, ScopeAssessment, StrategicSignificance, ThreatOutlook, VulnerabilityCard,
};
use station_contracts::scene::{BlockPlan, PageBody};
use station_renderer::canvas::{CREAM, GOLD};
use station_renderer::{
    CAPTION_BOTTOM, CAPTION_TOP, CREDITS_BOTTOM, PANEL_BOTTOM, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM,
    STRIP_TOP, TICKER_TOP, active_correction,
};

fn mid(plan: &BlockPlan, scene: usize, page: usize) -> u64 {
    let page = &plan.scenes[scene].pages[page];
    page.start_frame + (page.end_frame - page.start_frame) / 2
}

pub(super) fn card(index: usize) -> VulnerabilityCard {
    VulnerabilityCard {
        cve_id: format!("CVE-2099-{:04}", 1000 + index),
        vendor: Some("Example Corp".into()),
        product: Some("Edge Gateway".into()),
        name: Some("Synthetic authentication bypass in the management interface".into()),
        kev_date_added: Some("2099-01-02".into()),
        kev_due_date: Some("2099-01-23".into()),
        known_ransomware_use: Some(index == 0),
        cvss_score: Some(9.8),
        cvss_version: Some("3.1".into()),
        cvss_issuer: Some("Example CNA".into()),
        epss_probability: Some(0.872),
        epss_date: Some("2099-01-01".into()),
        fix_available: Some(true),
        credit_ids: vec!["kev".into()],
        ..VulnerabilityCard::default()
    }
}

fn assessment(scope: Scope, current: CurrentCondition, outlook: ThreatOutlook) -> ScopeAssessment {
    ScopeAssessment {
        scope,
        current,
        unknown_reason: None,
        outlook,
        action_urgency: ActionUrgency::Recommended,
        strategic_significance: StrategicSignificance::Potential,
        current_event_count: 3,
        outlook_event_count: 4,
        evidence_unix: Some(NOW - 900),
        credit_ids: vec!["kev".into()],
        overflow_credit_ids: vec![],
        potential_severity: None,
        current_credit_ids: vec![],
        ..ScopeAssessment::unknown(scope)
    }
}

/// 04 "Graphics composition": metadata 30 px is the smallest role. No
/// glyph on any page of the fixture blocks, live or fallback, is drawn
/// smaller, the clock, ticker, bug and captions included.
#[test]
fn no_text_on_air_is_smaller_than_thirty_pixels() {
    let mut renderer = renderer();
    for (offset, live) in [(0, true), (1, true), (2, true), (3, true), (0, false)] {
        let plan = fixture_plan(offset, live);
        for (s, scene) in plan.scenes.iter().enumerate() {
            for p in 0..scene.pages.len() {
                frame(
                    &mut renderer,
                    &plan,
                    mid(&plan, s, p),
                    Some("Caption."),
                    NOW,
                );
            }
        }
    }
    let smallest = renderer.smallest_text_px().unwrap();
    assert!(smallest >= 30.0, "text drawn at {smallest} px");
}

/// The caption band (z75) is drawn last over a reserved strip: no page,
/// map or correction strip draws into it, with or without a caption.
#[test]
fn caption_band_is_never_overdrawn() {
    let mut renderer = renderer();
    let plan = fixture_plan(0, true);
    assert!(
        active_correction(&plan).is_some(),
        "fixture carries a correction"
    );
    let band = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, CAPTION_TOP, CAPTION_BOTTOM);
    let mut captioned: Option<Vec<u8>> = None;
    let mut bare: Option<Vec<u8>> = None;
    for (s, scene) in plan.scenes.iter().enumerate() {
        for (p, page) in scene.pages.iter().enumerate() {
            let at = mid(&plan, s, p);
            let with = band(&frame(
                &mut renderer,
                &plan,
                at,
                Some("Synthetic caption."),
                NOW,
            ));
            assert!(
                *captioned.get_or_insert_with(|| with.clone()) == with,
                "{}",
                page.title
            );
            if !matches!(page.body, PageBody::Bulletin { .. }) {
                let without = band(&frame(&mut renderer, &plan, at, None, NOW));
                assert!(
                    *bare.get_or_insert_with(|| without.clone()) == without,
                    "{}",
                    page.title
                );
            }
        }
    }
    const { assert!(PANEL_BOTTOM <= CAPTION_TOP && CAPTION_BOTTOM <= TICKER_TOP) };
    const { assert!(STRIP_BOTTOM <= PANEL_BOTTOM && STRIP_TOP < STRIP_BOTTOM) };
}

/// A correction in the block is a persistent strip (z80) over routine
/// pages, naming the withdrawn and the corrected claim in turn; it is not
/// drawn on the correction page itself or without a correction.
#[test]
fn correction_strip_overlays_routine_pages_while_a_correction_is_active() {
    let mut renderer = renderer();
    let live = fixture_plan(0, true);
    let quiet = fixture_plan(0, false);
    assert!(active_correction(&quiet).is_none());
    let strip = |f: &[u8]| count_color(f, SAFE_LEFT, SAFE_RIGHT, STRIP_TOP, STRIP_BOTTOM, CREAM);
    let conditions = mid(&live, 1, 0);
    let on = frame(&mut renderer, &live, conditions, None, NOW);
    dump("design-correction-strip", &on);
    assert!(strip(&on) > 20_000, "strip drawn: {}", strip(&on));
    let gold = count_color(&on, SAFE_LEFT, SAFE_RIGHT, STRIP_TOP, STRIP_BOTTOM, GOLD);
    assert!(gold > 2_000, "tag drawn: {gold}");
    let off = frame(&mut renderer, &quiet, mid(&quiet, 1, 0), None, NOW);
    assert!(strip(&off) < 2_000, "no strip without a correction");
    // The parts change on the six-second boundary: earlier, then corrected.
    let later = frame(&mut renderer, &live, conditions + 6 * 30, None, NOW);
    let band = |f: &[u8]| region(f, SAFE_LEFT, SAFE_RIGHT, STRIP_TOP, STRIP_BOTTOM);
    assert!(band(&on) != band(&later), "strip shows the next part");
    // Not on the correction page itself.
    for (s, scene) in live.scenes.iter().enumerate() {
        for (p, page) in scene.pages.iter().enumerate() {
            if matches!(page.body, PageBody::Correction { .. }) {
                let out = frame(&mut renderer, &live, mid(&live, s, p), None, NOW);
                assert!(strip(&out) < 2_000, "{}", page.title);
            }
        }
    }
}

/// A board holds the cards whose rows fit its six rows in the period
/// lettering (identifier, then product) and counts the rest; one card is
/// its own detail page.
#[test]
fn pages_draw_what_fits_and_say_how_many_more() {
    let mut renderer = renderer();
    let board = single_page_plan(
        "Vulnerability board",
        PageBody::Vulnerabilities {
            cards: (0..9).map(card).collect(),
        },
        &["Example KEV Catalog (synthetic)"],
        None,
    );
    let page = &board.scenes[0].pages[0];
    assert_eq!(renderer.page_capacity("vulnerability.table", page), 3);
    let out = frame(&mut renderer, &board, 150, None, NOW);
    dump("design-board-continued", &out);
    // The gold "continued" count sits on the credits band's second line.
    let marker = count_color(&out, 900, SAFE_RIGHT - 8, 822, CREDITS_BOTTOM, GOLD);
    assert!(marker > 300, "continued marker: {marker}");

    let detail = single_page_plan(
        "Vulnerability board",
        PageBody::Vulnerabilities {
            cards: vec![card(0)],
        },
        &["Example KEV Catalog (synthetic)"],
        None,
    );
    let out = frame(&mut renderer, &detail, 150, None, NOW);
    dump("design-vulnerability-detail", &out);
    assert_eq!(count_color(&out, 900, SAFE_RIGHT - 8, 770, 800, GOLD), 0);
    assert!(ink(&out, SAFE_LEFT + 8, SAFE_RIGHT - 8, 200, 700) > 4000);
}

/// Review frames for the remaining reference families; each must draw.
#[test]
fn reference_family_pages_render() {
    let mut renderer = renderer();
    let mut pages = vec![
        (
            "design-conditions-dominant",
            "conditions.board",
            PageBody::Conditions {
                rows: vec![assessment(
                    Scope::CriticalInfrastructure,
                    CurrentCondition::SevereObserved,
                    ThreatOutlook::SevereThreatWarning,
                )],
            },
        ),
        (
            "design-conditions-unknown",
            "conditions.board",
            PageBody::Conditions {
                rows: vec![
                    ScopeAssessment::unknown(Scope::CriticalInfrastructure),
                    assessment(
                        Scope::InternetInfrastructure,
                        CurrentCondition::Recovering,
                        ThreatOutlook::Unknown,
                    ),
                    assessment(
                        Scope::EmergingTechnology,
                        CurrentCondition::NoWidespreadHarmEstablished,
                        ThreatOutlook::SevereThreatWarning,
                    ),
                ],
            },
        ),
        (
            "design-radar-map",
            "map.timeline",
            PageBody::Outages {
                items: vec![
                    outage("BR", "country", "Brazil", true),
                    outage("DE-BY", "region", "Bavaria", true),
                    outage("IN", "country", "India", false),
                    outage("AS64500", "asn", "Example Telecom", true),
                ],
            },
        ),
        (
            "design-regional-map",
            "map.regional",
            PageBody::Outages {
                items: vec![
                    outage("FR", "country", "France", true),
                    outage("DE-BY", "region", "Bavaria", true),
                    outage("PL", "country", "Poland", false),
                ],
            },
        ),
        (
            "design-incidents",
            "map.timeline",
            PageBody::Incidents {
                items: (0..3)
                    .map(|i| IncidentItem {
                        component_states: vec![],
                        incident_id: format!("inc-{i}"),
                        provider: "Example Cloud Status (synthetic)".into(),
                        title: "Synthetic: elevated error rates for object storage in one region"
                            .into(),
                        phase: IncidentPhase::Disruption,
                        provider_severity: Some(IncidentSeverity::Major),
                        components: vec![],
                        started_unix: Some(NOW - 3600),
                        updated_unix: Some(NOW - 600),
                        credit_ids: vec!["status".into()],
                        overflow_credit_ids: vec![],
                    })
                    .collect(),
            },
        ),
    ];
    pages.push((
        "design-bulletin",
        "bulletin.full",
        PageBody::Bulletin {
            item: BulletinItem {
                bulletin_id: "syn".into(),
                headline: "Synthetic test bulletin: Example CERT urges immediate update of Example Corp Edge Gateway".into(),
                action: Some("Update Edge Gateway to version 4.2.1 or disable remote management until the update is applied.".into()),
                expires_unix: NOW + 6 * 3600,
                credit_ids: vec!["cert".into()],
                scope: Some(Scope::Enterprise),
                issued_unix: Some(NOW - 600),
                issuer: Some("Example CERT (synthetic)".into()),
            },
        },
    ));
    for (name, template, body) in pages {
        let mut plan = single_page_plan("Synthetic page", body, &["Example Source"], None);
        plan.scenes[0].template = template.into();
        let out = frame(&mut renderer, &plan, 150, None, NOW);
        assert_opaque(&out);
        dump(name, &out);
    }
    assert!(renderer.smallest_text_px().unwrap() >= 30.0);
}

fn outage(code: &str, kind: &str, name: &str, ongoing: bool) -> OutageItem {
    OutageItem {
        event_id: format!("syn-{code}"),
        entity_type: kind.into(),
        entity_code: code.into(),
        entity_name: name.into(),
        scope: None,
        cause: None,
        ongoing,
        started_unix: Some(NOW - 3600),
        ended_unix: if ongoing { None } else { Some(NOW - 600) },
        credit_ids: vec!["outage".into()],
        overflow_credit_ids: vec![],
        coverage: None,
        units: None,
        measured_by: None,
        window_start_unix: None,
        window_end_unix: None,
        countries: Vec::new(),
    }
}
