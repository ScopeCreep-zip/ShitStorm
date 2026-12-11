//! Two hours of air from each publication captured on the pod
//! (`crates/products/tests/fixtures/live-rev*.json`), compiled and
//! narrated pass after pass as the station does, each pass starting as the
//! one before ends and fed back as aired (docs/08 "Content sets the
//! pace"): every card airs in full each pass, or in the next when the
//! product's pass cap rotates it there; the Local and the Extended
//! Forecast air with narration every pass; no page is refused for time
//! and no page loses a sentence for time. With `--nocapture` it prints
//! each fixture's pass lengths and cards aired.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use station_contracts::Design;
use station_contracts::publication::Publication;
use station_contracts::scene::{BlockPlan, PageBody, SpeechCue};
use station_products::{AiredHistory, Station, check_plan, compile_with_history};

const FPS: u64 = 30;
const SPF: u64 = 1_600;
const SIMULATED_SECONDS: u64 = 2 * 3600;
const REVISIONS: [u32; 4] = [2034, 2678, 3065, 3870];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn live(revision: u32) -> Publication {
    let path = format!("crates/products/tests/fixtures/live-rev{revision}.json");
    let text = std::fs::read_to_string(root().join(path)).expect("live fixture");
    let mut p: Publication = serde_json::from_str(&text).expect("the publication contract");
    p.valid_until_unix = p.created_unix + 5 * 3600;
    p
}

struct Narrator {
    speaker: station_narration::Station,
    catalog: station_narration::Catalog,
    lexicon: station_narration::Lexicon,
    timebase: station_narration::Timebase,
}

impl Narrator {
    fn load() -> Self {
        let config = root();
        Self {
            speaker: station_narration::Station::load(
                &config.join(station_narration::STATION_PATH),
            )
            .unwrap(),
            catalog: station_narration::Catalog::load(
                &config.join(station_narration::CATALOG_PATH),
            )
            .unwrap(),
            lexicon: station_narration::Lexicon::load(
                &config.join(station_narration::LEXICON_PATH),
            )
            .unwrap(),
            timebase: station_narration::Timebase {
                sample_rate: 48_000,
                fps_num: 30,
                fps_den: 1,
            },
        }
    }
}

/// Passes from a minute after the publication until two hours have aired,
/// each with its speech, checked as the station's plan check does.
fn simulate(p: &Publication) -> Vec<(BlockPlan, Vec<SpeechCue>)> {
    let design = Design::load(&root()).unwrap();
    let station = Station::load(&root()).unwrap();
    let narrator = Narrator::load();
    let mut layout = station_renderer::Layout::new(root()).unwrap();
    let first = u64::try_from(p.created_unix).unwrap() + 60;
    let mut start = first;
    let mut history = AiredHistory::default();
    let mut passes = Vec::new();
    for block in 0.. {
        if start >= first + SIMULATED_SECONDS {
            break;
        }
        let rundown = station_playout::compile_block(&design, block, start);
        let plan = compile_with_history(
            &design,
            &station,
            &rundown,
            Some(p),
            start.cast_signed(),
            &history,
            &mut layout,
        );
        check_plan(&plan, &rundown).unwrap_or_else(|e| panic!("block {block}: {e:?}"));
        let cues = station_narration::compile_speech_with_credits(
            &plan,
            &p.credits,
            &narrator.speaker,
            &narrator.catalog,
            &narrator.lexicon,
            &narrator.timebase,
            &mut layout,
        );
        history.add_plan(&plan, FPS);
        start += plan.frames() / FPS;
        passes.push((plan, cues));
    }
    passes
}

/// Each product's cards, by evidence id.
fn cards(p: &Publication) -> [(&'static str, Vec<String>); 4] {
    let v = &p.views;
    [
        (
            "vulnerabilities",
            v.vulnerabilities
                .iter()
                .map(|c| format!("cve:{}", c.cve_id.to_ascii_uppercase()))
                .collect(),
        ),
        (
            "patches",
            v.patches
                .iter()
                .map(|i| format!("patch:{}", i.advisory_id))
                .collect(),
        ),
        (
            "news",
            v.news
                .iter()
                .map(|n| format!("news:{}", n.story_id))
                .collect(),
        ),
        (
            "consumer",
            v.consumer_advisories
                .iter()
                .map(|c| format!("advisory:{}", c.advisory_id))
                .collect(),
        ),
    ]
}

fn aired(plan: &BlockPlan) -> BTreeSet<&str> {
    plan.scenes
        .iter()
        .flat_map(|s| &s.pages)
        .flat_map(|page| page.evidence_ids.iter().map(String::as_str))
        .collect()
}

/// Evidence of the pages the pass cap rotated into the next pass.
fn rotated(plan: &BlockPlan) -> BTreeSet<&str> {
    plan.rejected
        .iter()
        .filter(|r| {
            r.reasons
                .iter()
                .all(|x| x.starts_with("rotated to the next pass"))
        })
        .flat_map(|r| r.evidence_ids.iter().map(String::as_str))
        .collect()
}

/// Pages whose speech was cut for time: what airs on the page is shorter
/// than what its narration wants with time unlimited.
fn short_pages(plan: &BlockPlan, cues: &[SpeechCue], p: &Publication, n: &Narrator) -> usize {
    let mut layout = station_renderer::Layout::new(root()).unwrap();
    let gap = n.timebase.ms_to_samples(station_narration::compile::GAP_MS);
    let overhead = 2 * n
        .timebase
        .ms_to_samples(station_narration::compile::GUARD_MS)
        + n.timebase
            .frame_to_sample(station_narration::compile::TRANSITION_FRAMES);
    let mut short = 0;
    for (si, scene) in plan.scenes.iter().enumerate() {
        for (i, page) in scene.pages.iter().enumerate() {
            let wanted = station_narration::page_speech_samples(
                plan,
                (si, i),
                Some(&p.credits),
                &n.speaker,
                &n.catalog,
                &n.lexicon,
                &n.timebase,
                &mut layout,
            );
            let on: Vec<&SpeechCue> = cues
                .iter()
                .filter(|c| {
                    page.start_frame * SPF <= c.start_sample
                        && c.start_sample < page.end_frame * SPF
                })
                .collect();
            let said = on
                .iter()
                .map(|c| c.end_sample - c.start_sample)
                .sum::<u64>()
                + gap * (on.len() as u64).saturating_sub(1);
            let said = if on.is_empty() { 0 } else { said + overhead };
            if said < wanted {
                eprintln!(
                    "block {} {} page {i} `{}` ({} frames): says {said} of {wanted} samples",
                    plan.block_index,
                    scene.product_id,
                    page.title,
                    page.end_frame - page.start_frame
                );
                short += 1;
            }
        }
    }
    short
}

fn narrated(plan: &BlockPlan, cues: &[SpeechCue], wanted: fn(&PageBody) -> bool) -> bool {
    plan.scenes
        .iter()
        .flat_map(|s| &s.pages)
        .filter(|page| wanted(&page.body))
        .any(|page| {
            cues.iter().any(|c| {
                page.start_frame * SPF <= c.start_sample && c.start_sample < page.end_frame * SPF
            })
        })
}

#[test]
fn two_hours_air_every_card_and_both_forecasts_with_nothing_cut_for_time() {
    let narrator = Narrator::load();
    for revision in REVISIONS {
        let p = live(revision);
        let passes = simulate(&p);
        let mut seconds: Vec<u64> = passes.iter().map(|(plan, _)| plan.frames() / FPS).collect();
        seconds.sort_unstable();
        println!(
            "== revision {revision}: {} passes, {}-{}-{} s (min-median-max)",
            passes.len(),
            seconds[0],
            seconds[seconds.len() / 2],
            seconds[seconds.len() - 1]
        );
        let mut short = 0;
        for (index, (plan, cues)) in passes.iter().enumerate() {
            let block = plan.block_index;
            let on = aired(plan);
            // Cards the cap rotated out of the pass before without airing
            // there on another page: this pass owes them.
            let before = index.checked_sub(1).map(|i| {
                let (plan, _) = &passes[i];
                let shown = aired(plan);
                rotated(plan)
                    .into_iter()
                    .filter(|id| !shown.contains(id))
                    .collect::<BTreeSet<_>>()
            });
            let mut counts = Vec::new();
            for (product, ids) in cards(&p) {
                // A card is on air, or rotated out by the cap and owed by
                // the next pass.
                let missing: Vec<&String> = ids
                    .iter()
                    .filter(|id| !on.contains(id.as_str()))
                    .filter(|id| !rotated(plan).contains(id.as_str()))
                    .collect();
                assert!(
                    missing.is_empty(),
                    "revision {revision} block {block}: {product} not aired or rotated: {missing:?}"
                );
                if let Some(before) = &before {
                    let owed: Vec<&&str> = before
                        .iter()
                        .filter(|id| ids.iter().any(|x| x == **id) && !on.contains(**id))
                        .collect();
                    assert!(
                        owed.is_empty(),
                        "revision {revision} block {block}: {owed:?}"
                    );
                }
                let n = ids.iter().filter(|id| on.contains(id.as_str())).count();
                counts.push(format!("{product} {n}/{}", ids.len()));
            }
            let refused: Vec<_> = plan
                .rejected
                .iter()
                .filter(|r| {
                    !r.reasons
                        .iter()
                        .all(|x| x.starts_with("rotated to the next pass"))
                })
                .collect();
            assert!(
                refused.is_empty(),
                "revision {revision} block {block}: {refused:?}"
            );
            let local = |b: &PageBody| matches!(b, PageBody::LocalForecast { .. });
            let extended = |b: &PageBody| matches!(b, PageBody::ExtendedForecast { .. });
            assert!(
                narrated(plan, cues, local),
                "revision {revision} block {block}"
            );
            assert!(
                narrated(plan, cues, extended),
                "revision {revision} block {block}"
            );
            short += short_pages(plan, cues, &p, &narrator);
            println!(
                "  block {block}: {} s, {}, {} rotated",
                plan.frames() / FPS,
                counts.join(", "),
                rotated(plan).len()
            );
        }
        assert_eq!(short, 0, "revision {revision}: pages cut for time");
    }
}
