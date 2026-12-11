//! Every history table row keeps its figures on the text row of its label
//! (docs/08 "History pages"): drawn from every period of the renderer's
//! history fixture, with and without the correction strip, and for every
//! condition a station page can hold.

use super::*;
use crate::{HEIGHT, Renderer, WIDTH};
use station_contracts::publication::{HistoryView, Scope};
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn view() -> HistoryView {
    let path = root().join("crates/renderer/tests/fixtures/history.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Every page subject the fixture's periods give, and a station page per
/// audience holding every condition and unpublished time.
fn pages() -> Vec<HistoryPage> {
    let view = view();
    let mut held: Vec<ConditionTime> = [
        CurrentCondition::Unknown,
        CurrentCondition::NoNewReports,
        CurrentCondition::NoWidespreadHarmEstablished,
        CurrentCondition::LocalizedIncident,
        CurrentCondition::SevereObserved,
        CurrentCondition::Recovering,
    ]
    .into_iter()
    .map(|c| ConditionTime {
        condition: Some(c),
        tenths: 4,
    })
    .collect();
    held.push(ConditionTime {
        condition: None,
        tenths: 2,
    });
    let mut out = Vec::new();
    for h in &view.periods {
        let page = |subject| HistoryPage {
            period: h.period,
            from: h.from.clone(),
            to: h.to.clone(),
            subject,
        };
        out.push(page(HistorySubject::Vendors {
            total: h.kev.total,
            prior_total: h.kev.prior_total,
            rows: h.kev.vendors.clone(),
            ransomware: h.kev.ransomware,
        }));
        out.push(page(HistorySubject::Deadlines {
            total: h.due.total,
            prior_total: h.due.prior_total,
            rows: h.due.vendors.clone(),
        }));
        out.push(page(HistorySubject::Records {
            records: view
                .records
                .iter()
                .filter(|r| h.period.records().contains(&r.unit))
                .cloned()
                .collect(),
            total: h.kev.total,
            leader: h.kev.vendors.first().cloned(),
        }));
        // The station pages hold six of the seven rows a time, so they
        // come in two halves.
        for scope in Scope::ALL {
            for part in held.chunks(4) {
                out.push(page(HistorySubject::Station {
                    scope,
                    recorded_days: 3,
                    window_days: u32::try_from(h.period.days()).unwrap(),
                    from: view.station_from.clone(),
                    held: part.to_vec(),
                }));
            }
        }
    }
    out
}

/// The text runs one page draws.
fn runs(renderer: &mut Renderer, page: &HistoryPage, raise: f32) -> Vec<(String, [f32; 4])> {
    let mut data = vec![0u8; WIDTH * HEIGHT * 4];
    let mut p = Painter::new(&mut data, WIDTH, HEIGHT, &mut renderer.fonts);
    p.today_unix = 1_796_931_600;
    p.raise = raise;
    p.fonts.record.start();
    history(&mut p, page, None);
    let runs = p.fonts.record.runs();
    let issues = p.fonts.record.finish();
    assert!(
        !issues
            .iter()
            .any(|i| matches!(i, crate::validate::Issue::Cut { .. })),
        "{issues:?}"
    );
    runs
}

#[test]
fn every_table_row_keeps_its_figures_on_its_label_row() {
    let mut renderer = Renderer::new(root()).unwrap();
    let pages = pages();
    let mut checked = 0;
    for raise in [0.0, super::super::chrome::STRIP_RAISE] {
        for page in &pages {
            let drawn = runs(&mut renderer, page, raise);
            let right_aligned = |rect: &[f32; 4]| {
                [CURRENT_RIGHT, PRIOR_RIGHT]
                    .iter()
                    .any(|r| (rect[2] - r).abs() < 3.0)
            };
            let labels: Vec<&(String, [f32; 4])> = drawn
                .iter()
                .filter(|(_, r)| r[0] < LEFT + 3.0 * PITCH)
                .collect();
            for (figure, rect) in drawn.iter().filter(|(_, r)| right_aligned(r)) {
                let label = labels.iter().find(|(_, l)| (l[1] - rect[1]).abs() < 1.0);
                assert!(
                    label.is_some(),
                    "{:?} {}: `{figure}` has no label on its row; drawn {drawn:?}",
                    page.period,
                    page.subject_key()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 200, "{checked} figures checked");
}

#[test]
fn a_long_label_takes_its_short_form_then_its_words() {
    let mut renderer = Renderer::new(root()).unwrap();
    let mut data = vec![0u8; WIDTH * HEIGHT * 4];
    let mut p = Painter::new(&mut data, WIDTH, HEIGHT, &mut renderer.fonts);
    let named = |name: &str| Named {
        name: name.into(),
        current: 3,
        prior: Some(0),
    };
    let rows = named_rows(&[
        named("Hewlett Packard Enterprise (HPE)"),
        named("Progress Software Corporation Telerik"),
        named("Microsoft"),
    ]);
    let labels: Vec<Vec<String>> = rows.iter().map(|r| lines_of(&mut p, r)).collect();
    assert_eq!(
        labels,
        [
            vec!["HPE".to_string()],
            vec!["PROGRESS SOFTWARE".to_string()],
            vec!["MICROSOFT".to_string()],
        ]
    );
    let wide = ConditionTime {
        condition: Some(CurrentCondition::NoWidespreadHarmEstablished),
        tenths: 4,
    };
    assert_eq!(short_form("Cisco (Talos) Labs"), None);
    assert_eq!(held_short(&wide), Some("No wide harm"));
}
