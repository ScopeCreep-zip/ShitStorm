use super::common::{NOW, assert_opaque, dump, frame, ink, pixel, renderer, single_page_plan};
use station_contracts::Fallback;
use station_contracts::media::FRAME_BYTES;
use station_contracts::publication::{
    ActionUrgency, AdvisoryItem, BulletinItem, CorrectionItem, CurrentCondition, IncidentItem,
    IncidentPhase, IncidentSeverity, KevDay, KevTrend, MediaItem, NewsItem, OutageItem, PatchItem,
    Scope, ScopeAssessment, StrategicSignificance, ThreatOutlook, UnknownReason, VulnerabilityCard,
};
use station_contracts::scene::{PageBody, SourceRow, SourceState, UpNextEntry};
use station_renderer::canvas::BULLETIN_HI;
use station_renderer::{CLOCK_LEFT, SAFE_LEFT, TITLE_BOTTOM, TITLE_TOP, look};

/// Text chosen to break naive layout: very long, unbroken, non-Latin, with
/// control and bidirectional override characters.
fn hostile() -> Vec<String> {
    vec![
        String::new(),
        "word ".repeat(40).trim().to_string(),
        "W".repeat(200),
        "脆弱性に関する注意喚起 уязвимость في البرمجيات 취약점 🔥 ελληνικά".to_string(),
        "\u{202e}desrever\u{202c} \u{200f}rtl\u{200e} nul\u{0}tab\tnew\nline \u{2066}iso\u{2069}"
            .to_string(),
    ]
}

fn ids(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| format!("CVE-2099-{:05}", 10_000 + i))
        .collect()
}

#[expect(
    clippy::too_many_lines,
    reason = "the extreme-content fixture builds all 15 PageBody variants in one list for the same test matrix"
)]
fn every_body(text: &str, count: usize) -> Vec<PageBody> {
    let s = || text.to_string();
    let some = || Some(text.to_string());
    let c = || vec!["c".to_string()];
    let conditions: Vec<ScopeAssessment> = Scope::ALL
        .into_iter()
        .take(count)
        .enumerate()
        .map(|(i, scope)| ScopeAssessment {
            scope,
            current: [
                CurrentCondition::Unknown,
                CurrentCondition::NoNewReports,
                CurrentCondition::NoWidespreadHarmEstablished,
                CurrentCondition::LocalizedIncident,
                CurrentCondition::SevereObserved,
                CurrentCondition::Recovering,
            ][i % 6],
            // Only the first of every six is unknown.
            unknown_reason: (i % 6 == 0).then_some(UnknownReason::NoCoverage),
            outlook: [
                ThreatOutlook::SevereThreatWarning,
                ThreatOutlook::ScopedWarning,
                ThreatOutlook::Watch,
                ThreatOutlook::ResearchAdvisory,
                ThreatOutlook::Unknown,
            ][i % 5],
            action_urgency: ActionUrgency::Unknown,
            strategic_significance: StrategicSignificance::Unknown,
            current_event_count: u32::MAX,
            outlook_event_count: u32::try_from(i).unwrap(),
            evidence_unix: if i % 2 == 0 { Some(NOW - 60) } else { None },
            credit_ids: c(),
            overflow_credit_ids: vec![],
            potential_severity: None,
            current_credit_ids: vec![],
            ..ScopeAssessment::unknown(scope)
        })
        .collect();
    vec![
        PageBody::Ident { tagline: s() },
        PageBody::Conditions { rows: conditions },
        PageBody::Incidents {
            items: (0..count)
                .map(|i| IncidentItem {
                    component_states: vec![],
                    incident_id: s(),
                    provider: s(),
                    title: s(),
                    phase: [
                        IncidentPhase::Disruption,
                        IncidentPhase::Recovering,
                        IncidentPhase::Resolved,
                    ][i % 3],
                    provider_severity: Some(IncidentSeverity::Critical),
                    components: vec![s(); i],
                    started_unix: None,
                    updated_unix: Some(i64::MAX),
                    credit_ids: c(),
                    overflow_credit_ids: vec![],
                })
                .collect(),
        },
        PageBody::Outages {
            items: (0..count)
                .map(|i| OutageItem {
                    event_id: s(),
                    entity_type: s(),
                    entity_code: s(),
                    entity_name: s(),
                    scope: some(),
                    cause: if i % 2 == 0 { some() } else { None },
                    ongoing: i % 2 == 0,
                    started_unix: Some(i64::MIN),
                    ended_unix: None,
                    credit_ids: c(),
                    overflow_credit_ids: vec![],
                    coverage: None,
                    units: None,
                    measured_by: None,
                    window_start_unix: None,
                    window_end_unix: None,
                    countries: Vec::new(),
                })
                .collect(),
        },
        PageBody::Vulnerabilities {
            cards: (0..count)
                .map(|i| VulnerabilityCard {
                    epss_percentile: None,
                    cve_id: format!("CVE-2099-{i:07}"),
                    vendor: some(),
                    product: some(),
                    name: if i % 2 == 0 { some() } else { None },
                    kev_date_added: some(),
                    kev_due_date: some(),
                    known_ransomware_use: Some(true),
                    cvss_score: Some(if i % 2 == 0 { f64::NAN } else { 1e300 }),
                    cvss_version: some(),
                    cvss_issuer: some(),
                    epss_probability: Some(if i % 2 == 0 { f64::INFINITY } else { -3.0 }),
                    epss_date: some(),
                    epss_change_7d: None,
                    fix_available: [Some(true), Some(false), None][i % 3],
                    credit_ids: c(),
                    overflow_credit_ids: vec![],
                    withheld: vec![],
                    cvss_vector: None,
                    cvss_unknown: None,
                    epss_model_version: None,
                    ssvc: None,
                    kev_forensic_triage: None,
                    action_claim_id: None,
                    impact: None,
                    kev_action: None,
                })
                .collect(),
        },
        PageBody::Patches {
            items: (0..count)
                .map(|i| PatchItem {
                    organization_recommendation: None,
                    vendor: s(),
                    product: s(),
                    advisory_id: s(),
                    cve_ids: ids(i * 20),
                    fixed_version: if i % 2 == 0 { some() } else { None },
                    deadline: some(),
                    published_unix: Some(NOW),
                    credit_ids: c(),
                    recommendation: None,
                })
                .collect(),
        },
        PageBody::Advisories {
            items: (0..count)
                .map(|i| AdvisoryItem {
                    display: None,
                    advisory_id: s(),
                    title: s(),
                    cve_ids: ids(i * 9),
                    published_unix: None,
                    credit_ids: c(),
                    overflow_credit_ids: vec![],
                    consumer: None,
                })
                .collect(),
        },
        PageBody::News {
            items: (0..count)
                .map(|i| NewsItem {
                    display: None,
                    kicker: None,
                    product: None,
                    story_id: s(),
                    title: s(),
                    cve_ids: ids(i),
                    published_unix: if i % 2 == 0 { Some(NOW) } else { None },
                    credit_ids: c(),
                    overflow_credit_ids: vec![],
                    unconfirmed: None,
                })
                .collect(),
        },
        PageBody::Media {
            items: (0..count)
                .map(|i| MediaItem {
                    query_id: s(),
                    label: s(),
                    matched: if i % 2 == 0 { u64::MAX } else { 0 },
                    total: if i % 3 == 0 { 0 } else { u64::MAX },
                    window_start_unix: i64::MIN,
                    window_end_unix: i64::MAX,
                    credit_ids: c(),
                    points: vec![
                        station_contracts::publication::MediaPoint {
                            start_unix: i64::MIN,
                            end_unix: i64::MIN / 2,
                            matched: u64::MAX,
                            total: u64::MAX,
                        },
                        station_contracts::publication::MediaPoint {
                            start_unix: 0,
                            end_unix: i64::MAX,
                            matched: 0,
                            total: u64::MAX,
                        },
                    ],
                })
                .collect(),
        },
        PageBody::Trend {
            trend: KevTrend {
                days: (0..count * 9)
                    .map(|i| KevDay {
                        complete: true,
                        date: s(),
                        additions: if i % 2 == 0 { u32::MAX } else { 0 },
                    })
                    .collect(),
                last_7_days: u32::MAX,
                previous_7_days: 0,
                catalog_total: u32::MAX,
                credit_ids: c(),
            },
        },
        PageBody::Tip {
            display: None,
            heading: s(),
            text: s(),
        },
        PageBody::UpNext {
            entries: (0..count)
                .map(|_| UpNextEntry {
                    title: s(),
                    block_index: u64::MAX,
                    slot_index: usize::MAX,
                    starts_unix: Some(i64::MAX),
                })
                .collect(),
        },
        PageBody::SourceStatus {
            product_title: s(),
            sources: (0..count * 3)
                .map(|i| SourceRow {
                    source_id: s(),
                    display_name: s(),
                    state: [
                        SourceState::Ok,
                        SourceState::Stale,
                        SourceState::NotYetReported,
                        SourceState::Disabled,
                    ][i % 4],
                    last_success_unix: if i % 2 == 0 { Some(NOW) } else { None },
                })
                .collect(),
        },
        PageBody::Bulletin {
            item: BulletinItem {
                bulletin_id: s(),
                headline: s(),
                action: some(),
                expires_unix: i64::MAX,
                credit_ids: c(),
                scope: None,
                issued_unix: None,
                issuer: None,
            },
        },
        PageBody::Correction {
            item: CorrectionItem {
                correction_id: s(),
                withdrawn: s(),
                replacement: if count.is_multiple_of(2) {
                    some()
                } else {
                    None
                },
                issued_unix: i64::MIN,
                credit_ids: c(),
                prior_publication_id: None,
                prior_revision: None,
                aired: station_contracts::aired::AiredStatus::Unknown,
            },
        },
    ]
}

#[test]
fn every_page_body_renders_at_representative_and_extreme_content() {
    let mut renderer = renderer();
    let mut out = vec![0u8; FRAME_BYTES];
    let mut variants = 0;
    for (text_index, text) in hostile().iter().enumerate() {
        // Empty lists, a normal page, and far more than a template holds.
        for count in [0usize, 4, 40] {
            if text_index > 1 && count == 40 {
                continue;
            }
            for body in every_body(text, count) {
                let is_bulletin = matches!(body, PageBody::Bulletin { .. });
                let credits: Vec<&str> = if count == 0 {
                    vec![]
                } else {
                    vec![text.as_str(), "Example Source"]
                };
                let mut plan = single_page_plan(text, body, &credits, Some(Fallback::Evergreen));
                plan.ticker = vec![text.clone(), "Second entry - Example Source".into()];
                // Narration splits captions to fit the band; draw its first
                // part. A single word wider than the band is never a caption.
                let caption = station_narration::caption::split(text, &mut renderer)
                    .into_iter()
                    .next()
                    .filter(|c| renderer.caption_fits(c));
                renderer.draw(&plan, 150, caption.as_deref(), NOW, &mut out);
                assert_opaque(&out);
                dump(
                    &format!("extreme-t{text_index}-n{count:02}-b{:02}", variants % 15),
                    &out,
                );
                // The station bug is always drawn; a bulletin replaces the
                // whole picture above the lower line with its red field.
                if is_bulletin {
                    assert_eq!(pixel(&out, 4, 4), BULLETIN_HI);
                } else {
                    assert_eq!(
                        pixel(
                            &out,
                            usize::try_from(look::BUG_BOX[0]).unwrap() + 1,
                            usize::try_from(look::BUG_BOX[1]).unwrap() + 1
                        ),
                        look::BUG_EDGE
                    );
                }
                variants += 1;
            }
        }
    }
    assert_eq!(variants, 15 * (3 + 3 + 2 + 2 + 2));
}

#[test]
fn strategic_template_and_time_extremes_do_not_panic() {
    let mut renderer = renderer();
    let mut out = vec![0u8; FRAME_BYTES];
    for body in every_body("Synthetic", 6).into_iter().take(2) {
        let mut plan = single_page_plan("Strategic outlook", body, &["Example Source"], None);
        plan.scenes[0].template = "feature.router".into();
        plan.scenes[0].product_id = "feature".into();
        plan.scenes[0].pages[0].as_of_unix = Some(i64::MIN);
        plan.block_index = u64::MAX;
        plan.block_start_unix = u64::MAX;
        for now in [i64::MIN, -1, 0, i64::MAX] {
            renderer.draw(&plan, u64::MAX, None, now, &mut out);
            assert_opaque(&out);
        }
    }
}

#[test]
fn empty_plans_and_wrong_buffers_are_handled() {
    let mut renderer = renderer();
    let mut plan = single_page_plan(
        "Empty",
        PageBody::Ident {
            tagline: String::new(),
        },
        &[],
        None,
    );
    plan.scenes[0].pages.clear();
    let slate = frame(&mut renderer, &plan, 0, None, NOW);
    assert_opaque(&slate);
    assert!(
        ink(
            &slate,
            SAFE_LEFT,
            CLOCK_LEFT,
            TITLE_TOP + 8,
            TITLE_BOTTOM - 8
        ) > 500,
        "slate names the station"
    );
    plan.scenes.clear();
    plan.ticker.clear();
    assert_opaque(&frame(&mut renderer, &plan, 5, Some("caption"), NOW));

    // A buffer that is not a frame is left opaque, never indexed out of range.
    let mut short = vec![7u8; 1000];
    renderer.draw(&plan, 0, None, NOW, &mut short);
    assert!(short.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    let mut long = vec![0u8; FRAME_BYTES + 64];
    renderer.draw(&plan, 0, None, NOW, &mut long);
    assert_opaque(&long[..FRAME_BYTES]);
}
