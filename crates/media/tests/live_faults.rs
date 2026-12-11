//! What airs from the publication on the pod at revision 2678 of 10
//! December 2026 (`crates/products/tests/fixtures/live-rev2678.json`),
//! compiled and narrated as the station does, over a whole rotation of
//! blocks: every sentence airs whole (docs/08 "Whole sentences") and names
//! its sources instead of counting them ("Names, not counts").

use std::path::{Path, PathBuf};

use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::{BlockPlan, PageBody, SpeechCue};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn live() -> Publication {
    let text =
        std::fs::read_to_string(root().join("crates/products/tests/fixtures/live-rev2678.json"))
            .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The plan and speech of `block` from `publication`, as the planner makes
/// them (`station::schedule` `variant`), with no aired history.
fn programme(publication: &Publication, block: u64) -> (BlockPlan, Vec<SpeechCue>) {
    let config = root();
    let design = Design::load(&config).unwrap();
    let station = station_products::Station::load(&config).unwrap();
    let rundown = station_playout::compile_block(&design, block);
    let mut layout = station_renderer::Layout::new(&config).unwrap();
    let plan = station_products::compile(
        &design,
        &station,
        &rundown,
        Some(publication),
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    );
    let speaker =
        station_narration::Station::load(&config.join(station_narration::STATION_PATH)).unwrap();
    let catalog =
        station_narration::Catalog::load(&config.join(station_narration::CATALOG_PATH)).unwrap();
    let lexicon =
        station_narration::Lexicon::load(&config.join(station_narration::LEXICON_PATH)).unwrap();
    let timebase = station_narration::Timebase {
        sample_rate: 48_000,
        fps_num: 30,
        fps_den: 1,
    };
    let cues = station_narration::compile_speech_with_credits(
        &plan,
        &publication.credits,
        &speaker,
        &catalog,
        &lexicon,
        &timebase,
        &mut layout,
    );
    (plan, cues)
}

/// An ISO date ("2026-12-10") anywhere in `text`.
fn has_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(10).any(|w| {
        w.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        })
    })
}

/// Whether the on-air guard finds a list in `text` that counts its names
/// or waves at the rest ("+3", "and more", "and 1 other product").
fn leaves_names_out(text: &str) -> bool {
    station_contracts::on_air::refusal(text).is_some_and(|why| !why.contains("CVSS"))
}

/// Every string on `page`, as it is laid out.
fn page_strings(page: &station_contracts::scene::Page) -> Vec<String> {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            serde_json::Value::Object(o) => o.values().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&serde_json::to_value(&page.body).unwrap(), &mut out);
    out
}

/// Why `text` is not a whole, named, one-date-form sentence, if it is not.
fn fault(text: &str) -> Option<&'static str> {
    let text = text.trim();
    if text.ends_with(':') || text.contains(": - ") {
        Some("ends on a colon")
    } else if leaves_names_out(text) {
        Some("counts or leaves out names")
    } else if has_iso_date(text) {
        Some("carries an ISO date")
    } else {
        None
    }
}

/// The first block after the publication, and a whole rotation of the
/// rundown's feature and briefing modes after it.
fn blocks(publication: &Publication) -> std::ops::Range<u64> {
    let first = publication.created_unix.cast_unsigned() / 600 + 1;
    first..first + 6
}

#[test]
fn every_aired_line_is_whole_and_names_its_sources() {
    let publication = live();
    let mut lines = 0;
    for block in blocks(&publication) {
        let (plan, cues) = programme(&publication, block);
        for entry in &plan.ticker {
            lines += 1;
            assert_eq!(fault(entry), None, "block {block} ticker: {entry}");
        }
        for page in plan.scenes.iter().flat_map(|s| &s.pages) {
            for text in page_strings(page) {
                assert!(
                    !leaves_names_out(&text),
                    "block {block} page {:?}: {text}",
                    page.title
                );
            }
        }
        for cue in &cues {
            let parts =
                std::iter::once(&cue.caption).chain(cue.caption_parts.iter().map(|p| &p.text));
            for text in parts.chain(std::iter::once(&cue.spoken)) {
                lines += 1;
                assert_eq!(
                    fault(text),
                    None,
                    "block {block} {:?}: {text}",
                    cue.template_ids
                );
            }
        }
    }
    assert!(lines > 100, "{lines} lines");
}

#[test]
fn the_extended_forecast_marks_deadline_days_and_the_patch_outlook_names_every_product() {
    let publication = live();
    let mut panels = 0;
    for block in blocks(&publication) {
        let (plan, _) = programme(&publication, block);
        assert!(
            !plan.rejected.iter().any(|r| r.title == "Extended Forecast"),
            "block {block}: {:?}",
            plan.rejected
        );
        let patch_products: Vec<String> = plan
            .scenes
            .iter()
            .filter(|s| s.product_id == "patch")
            .flat_map(|s| &s.pages)
            .filter_map(|p| match &p.body {
                PageBody::Patches { items } => Some(items.iter().map(|i| i.product.clone())),
                _ => None,
            })
            .flatten()
            .collect();
        for page in plan.scenes.iter().flat_map(|s| &s.pages) {
            let PageBody::ExtendedForecast { forecast } = &page.body else {
                continue;
            };
            for panel in &forecast.panels {
                panels += 1;
                for figure in &panel.figures {
                    assert_eq!(
                        station_contracts::on_air::refusal(figure),
                        None,
                        "block {block}"
                    );
                }
                // A day marked with US deadlines leaves every product to
                // the patch outlook of the same block, which names them all.
                if !panel.figures.iter().any(|f| f == "US deadlines") {
                    continue;
                }
                for item in publication
                    .views
                    .patches
                    .iter()
                    .filter(|i| i.deadline.as_deref() == Some(panel.date.as_str()))
                {
                    assert!(
                        patch_products.contains(&item.product),
                        "block {block}: {} due {} is not on the patch outlook",
                        item.product,
                        panel.date
                    );
                }
            }
        }
    }
    assert!(panels > 0, "the Extended Forecast airs");
}
