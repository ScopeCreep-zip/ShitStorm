use station_contracts::media::FRAME_BYTES;
use station_contracts::publication::Publication;
use station_contracts::scene::{BlockPlan, Page, PageBody, RejectedPage, Scene};
use station_contracts::{Design, Fallback};
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::{Layout, Renderer, WIDTH, encode_png};
use std::fs;
use std::path::{Path, PathBuf};

/// 2099-01-02 12:00:00 UTC.
pub(super) const NOW: i64 = 4_070_908_800 + 86_400 + 12 * 3600;

pub(super) fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(super) fn renderer() -> Renderer {
    let renderer = Renderer::new(root()).expect("renderer loads");
    assert!(renderer.warnings().is_empty(), "{:?}", renderer.warnings());
    assert!(renderer.has_font());
    assert!(renderer.has_map());
    // The 20 Mosaic sprites; 40 sky icons (8 classes at 48 px, and at
    // 96 px a four-frame loop each); 280 blends (the same for each of 7
    // subjects under each sky) and 18 plain subjects (9 at 48 and 96 px).
    assert_eq!(renderer.icon_count(), 358);
    renderer
}

pub(super) fn fixture() -> Publication {
    let text =
        fs::read_to_string(root().join("crates/renderer/tests/fixtures/publication.json")).unwrap();
    serde_json::from_str(&text).expect("fixture matches the publication contract")
}

pub(super) fn fixture_plan(block_offset: u64, live: bool) -> BlockPlan {
    let design = Design::load(&root()).unwrap();
    design.validate().unwrap();
    let station = Station::load(&root()).unwrap();
    let publication = fixture();
    let block = u64::try_from(publication.created_unix).unwrap() / 600 + 1 + block_offset;
    let rundown = compile_block(&design, block);
    let mut layout = Layout::new(root()).expect("layout loads");
    let plan = compile(
        &design,
        &station,
        &rundown,
        live.then_some(&publication),
        rundown.block_start_unix.cast_signed(),
        &mut layout,
    );
    assert_only_forecast_waits_and_rotations(&plan);
    plan
}

/// Nothing is refused but forecast lines the slot has no time for beside
/// the product's own pages (docs/08 "Local Forecast by axis"): the
/// fixture's forecast says more than a 52 s conditions slot holds; and
/// vulnerability cards logged as rotated to a later block (docs/08 "The
/// vulnerability board rotates every card").
pub(super) fn assert_only_forecast_waits_and_rotations(plan: &BlockPlan) {
    let forecast_wait = |r: &RejectedPage| {
        r.title.starts_with("Local Forecast: ")
            && r.reasons == ["no time in the slot before the product's own pages"]
    };
    let rotated = |r: &RejectedPage| {
        r.product_id == "vulnerabilities"
            && !r.reasons.is_empty()
            && r.reasons.iter().all(|x| x.starts_with("rotated:"))
    };
    assert!(
        plan.rejected.iter().all(|r| forecast_wait(r) || rotated(r)),
        "{:?}",
        plan.rejected
    );
}

/// A renderer with `reduced_motion` set: still lines, no icon loops.
pub(super) fn reduced_motion_renderer() -> Renderer {
    let dir = scratch("reduced-motion");
    std::fs::write(
        dir.join("config/station.json"),
        r#"{"name":"Test Station","tagline":"Synthetic.","timezone":"UTC","reduced_motion":true}"#,
    )
    .unwrap();
    let renderer = Renderer::new(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    renderer
}

/// Start frame of the first page change inside a scene: the second page of
/// the first multi-page scene.
pub(super) fn later_page_start(plan: &BlockPlan) -> u64 {
    plan.scenes
        .iter()
        .find(|s| s.pages.len() > 1)
        .expect("a multi-page scene")
        .pages[1]
        .start_frame
}

pub(super) fn frame(
    renderer: &mut Renderer,
    plan: &BlockPlan,
    at: u64,
    caption: Option<&str>,
    now: i64,
) -> Vec<u8> {
    let mut out = vec![0u8; FRAME_BYTES];
    renderer.draw(plan, at, caption, now, &mut out);
    out
}

pub(super) fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * WIDTH + x) * 4;
    [frame[at], frame[at + 1], frame[at + 2]]
}

/// With `STATION_RENDER_DUMP=<dir>` set, tests also write the frames they
/// draw as PNG files for visual review.
pub(super) fn dump(name: &str, frame: &[u8]) {
    if let Ok(dir) = std::env::var("STATION_RENDER_DUMP") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            Path::new(&dir).join(format!("{name}.png")),
            encode_png(frame).unwrap(),
        )
        .unwrap();
    }
}

pub(super) fn assert_opaque(frame: &[u8]) {
    assert_eq!(frame.len(), FRAME_BYTES);
    assert!(
        frame.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
        "frame has transparent pixels"
    );
}

/// Number of pixels in a region whose colour differs from the region's most
/// common colour, i.e. ink on a flat ground.
pub(super) fn ink(frame: &[u8], x0: i32, x1: i32, y0: i32, y1: i32) -> usize {
    let mut counts = std::collections::HashMap::new();
    for y in usize::try_from(y0).unwrap()..usize::try_from(y1).unwrap() {
        for x in usize::try_from(x0).unwrap()..usize::try_from(x1).unwrap() {
            *counts.entry(pixel(frame, x, y)).or_insert(0usize) += 1;
        }
    }
    let total: usize = counts.values().sum();
    total - counts.values().max().copied().unwrap_or(0)
}

pub(super) fn count_color(
    frame: &[u8],
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    color: [u8; 3],
) -> usize {
    region(frame, x0, x1, y0, y1)
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[..3] == color)
        .count()
}

pub(super) fn region(frame: &[u8], x0: i32, x1: i32, y0: i32, y1: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let x0 = usize::try_from(x0).unwrap();
    let x1 = usize::try_from(x1).unwrap();
    for y in usize::try_from(y0).unwrap()..usize::try_from(y1).unwrap() {
        out.extend_from_slice(&frame[(y * WIDTH + x0) * 4..(y * WIDTH + x1) * 4]);
    }
    out
}

pub(super) fn single_page_plan(
    title: &str,
    body: PageBody,
    credits: &[&str],
    fallback: Option<Fallback>,
) -> BlockPlan {
    BlockPlan {
        block_index: NOW as u64 / 600,
        block_start_unix: NOW as u64,
        station_name: "Test".into(),
        publication_id: Some("synthetic".into()),
        publication_revision: Some(1),
        scenes: vec![Scene {
            slot_index: 0,
            product_id: "vulnerabilities".into(),
            template: "vulnerability.table".into(),
            start_frame: 0,
            end_frame: 300,
            fallback,
            pages: vec![Page {
                start_frame: 0,
                end_frame: 300,
                title: title.into(),
                body,
                credits: credits.iter().map(ToString::to_string).collect(),
                spoken_credits: credits.iter().map(ToString::to_string).collect(),
                as_of_unix: Some(NOW - 600),
                credit_ids: vec![],
                evidence_ids: vec![],
                expires_unix: None,
                claims: Vec::new(),
            }],
        }],
        ticker: vec!["Synthetic ticker entry - Example Source".into()],
        alert: None,
        rejected: vec![],
    }
}

pub(super) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "station-renderer-test-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    // The required inputs: the station identity and the layout contract.
    for file in ["config/station.json", "production/layouts.json"] {
        let target = dir.join(file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(root().join(file), target).unwrap();
    }
    dir
}

pub(super) fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
