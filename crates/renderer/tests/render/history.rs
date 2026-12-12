//! History pages (docs/08 "History pages"), on the history feature's own
//! turn ("History feature"), on the captured publication of
//! 10 Dec 2026 (`fixtures/live-briefing.json`, its CISA catalog credit and
//! 14-day trend), with the history view of `fixtures/history.json`. Its
//! month table, week deadlines, records and year totals are the report's
//! figures from that day's catalog; the quarter's figures and the weekly
//! bars are illustrative. Every page passes admission (the presenter
//! refuses a cut, hidden or colliding line), with and without the
//! correction strip's six lines.

use super::common::{dump, frame, renderer, root};
use station_contracts::Design;
use station_contracts::publication::{
    AudienceRecord, ConditionTime, CurrentCondition, HistoryView, Period, Publication, Scope,
};
use station_contracts::scene::{BlockPlan, HistorySubject, PageBody};
use station_playout::{FeatureMode, compile_block};
use station_products::{Station, compile};
use station_renderer::Layout;
use std::fs;

fn view() -> HistoryView {
    let text = fs::read_to_string(root().join("crates/renderer/tests/fixtures/history.json"))
        .expect("history fixture");
    serde_json::from_str(&text).expect("the fixture matches the history contract")
}

/// The captured publication, valid for six hours so a block airing the
/// trends feature falls inside it, carrying `periods` of the view.
fn publication(periods: &[Period], edit: impl Fn(&mut HistoryView)) -> Publication {
    let text = fs::read_to_string(root().join("crates/renderer/tests/fixtures/live-briefing.json"))
        .unwrap();
    let mut p: Publication = serde_json::from_str(&text).unwrap();
    p.valid_until_unix = p.created_unix + 6 * 3600;
    let mut view = view();
    view.periods.retain(|h| periods.contains(&h.period));
    edit(&mut view);
    p.views.history = Some(view);
    p
}

/// The first block after the publication whose feature slot airs history.
fn history_plan(p: &Publication) -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let first = u64::try_from(p.created_unix).unwrap() / 600 + 1;
    let block = (first..first + 12)
        .find(|b| station_playout::feature_mode(&design, *b) == FeatureMode::History)
        .expect("the clock reaches the history mode");
    let rundown = compile_block(&design, block, block * 600);
    let mut layout = Layout::new(root()).unwrap();
    let plan = compile(
        &design,
        &station,
        &rundown,
        Some(p),
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    );
    assert!(plan.scenes.iter().any(|s| s.product_id == "trends"));
    plan
}

fn trends_pages(plan: &BlockPlan) -> Vec<&station_contracts::scene::Page> {
    plan.scenes
        .iter()
        .find(|s| s.product_id == "trends")
        .unwrap()
        .pages
        .iter()
        .collect()
}

/// Draw every history page of the plan, dumping each as `<prefix>-<n>`.
fn draw_history(plan: &BlockPlan, prefix: &str) -> usize {
    let mut renderer = renderer();
    let mut drawn = 0;
    for page in trends_pages(plan) {
        if let PageBody::History { page: h } = &page.body {
            let at = page.start_frame + 18;
            let now = plan.block_start_unix.cast_signed() + (at / 30).cast_signed();
            let name = h.subject_key().replace([':', ' '], "-");
            dump(
                &format!("{prefix}-{name}"),
                &frame(&mut renderer, plan, at, None, now),
            );
            drawn += 1;
        }
    }
    drawn
}

fn assert_admitted(plan: &BlockPlan) {
    let refused: Vec<_> = plan
        .rejected
        .iter()
        .filter(|r| r.title == "Historical Trends")
        .collect();
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn each_period_airs_alone_on_its_turn_with_the_vendor_table_first() {
    for period in Period::ALL {
        let plan = history_plan(&publication(&[period], |_| {}));
        assert_admitted(&plan);
        let pages = trends_pages(&plan);
        let history: Vec<_> = pages
            .iter()
            .filter_map(|p| match &p.body {
                PageBody::History { page } => Some(page),
                _ => None,
            })
            .collect();
        // The slot is the history pages' alone, not shared with the chart.
        assert_eq!(history.len(), pages.len(), "{period:?}");
        assert!(history.len() >= 2, "{period:?}: {}", history.len());
        assert!(history.iter().all(|h| h.period == period));
        assert!(matches!(history[0].subject, HistorySubject::Vendors { .. }));
        // The catalog pages credit the catalog; the station page the
        // station alone.
        for page in &pages {
            let station = matches!(&page.body, PageBody::History { page }
                if matches!(page.subject, HistorySubject::Station { .. }));
            if station {
                assert_eq!(page.credit_ids, Vec::<String>::new());
                assert_eq!(page.credits, ["PacketWeather"]);
            } else {
                assert_eq!(page.credits, ["CISA"]);
            }
        }
        assert_eq!(
            draw_history(&plan, &format!("history-{}", period.noun())),
            history.len()
        );
    }
}

#[test]
fn every_history_subject_passes_admission_with_the_longest_names_and_under_the_strip() {
    // One subject a block airs beside the vendor table: give each subject
    // its turn by leaving the others out of the view.
    let only = |keep: &'static str| {
        move |view: &mut HistoryView| {
            for h in &mut view.periods {
                if keep != "deadlines" {
                    h.due.total = 0;
                }
                if keep != "chart" {
                    h.weekly.clear();
                }
            }
            if keep != "records" {
                view.records.clear();
            }
        }
    };
    for keep in ["deadlines", "records", "chart"] {
        for period in Period::ALL {
            let mut p = publication(&[period], only(keep));
            let plan = history_plan(&p);
            assert_admitted(&plan);
            draw_history(&plan, &format!("{}-{keep}", period.noun()));
            // The correction strip leaves six lines.
            p.views.corrections = fixture_correction();
            let plan = history_plan(&p);
            assert_admitted(&plan);
            draw_history(&plan, &format!("strip-{}-{keep}", period.noun()));
        }
    }
}

/// The renderer fixture's correction, to raise the strip.
fn fixture_correction() -> Vec<station_contracts::publication::CorrectionItem> {
    let mut corrections = super::common::fixture().views.corrections;
    for c in &mut corrections {
        c.credit_ids = vec!["kev@1796877743".into()];
        c.issued_unix = 1_796_890_000;
    }
    corrections
}

#[test]
fn the_station_record_says_when_it_begins_and_how_much_is_recorded() {
    let plan = history_plan(&publication(&[Period::Week], |v| {
        for h in &mut v.periods {
            h.due.total = 0;
        }
        v.records.clear();
    }));
    assert_admitted(&plan);
    let begin = trends_pages(&plan)
        .into_iter()
        .find_map(|p| match &p.body {
            PageBody::History { page } => match &page.subject {
                HistorySubject::Station {
                    recorded_days,
                    from,
                    ..
                } => Some((*recorded_days, from.clone())),
                _ => None,
            },
            _ => None,
        })
        .expect("the records-begin page airs");
    assert_eq!(begin, (0, "2026-12-10".to_string()));
    draw_history(&plan, "station-begin");

    // Three days recorded of seven: the time held, the gap apart, no prior.
    let recorded = history_plan(&publication(&[Period::Week], |v| {
        for h in &mut v.periods {
            h.due.total = 0;
            h.conditions.recorded_days = 3;
            h.conditions.audiences = vec![AudienceRecord {
                scope: Scope::Consumer,
                held: vec![
                    held(Some(CurrentCondition::NoNewReports), 21),
                    held(Some(CurrentCondition::NoWidespreadHarmEstablished), 4),
                    held(Some(CurrentCondition::Unknown), 3),
                    held(None, 2),
                ],
            }];
        }
        v.records.clear();
    }));
    assert_admitted(&recorded);
    let station = trends_pages(&recorded)
        .into_iter()
        .find_map(|p| match &p.body {
            PageBody::History { page } => match &page.subject {
                HistorySubject::Station { scope, held, .. } => Some((*scope, held.len())),
                _ => None,
            },
            _ => None,
        })
        .expect("the recorded audience airs");
    assert_eq!(station, (Scope::Consumer, 4));
    draw_history(&recorded, "station-recorded");
}

fn held(condition: Option<CurrentCondition>, tenths: u32) -> ConditionTime {
    ConditionTime { condition, tenths }
}
