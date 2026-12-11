//! `station-render`: render frames, a review sheet or a timing run from the
//! command line. Reads only local files; never touches the network.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use station_contracts::Design;
use station_contracts::media::FRAME_BYTES;
use station_contracts::publication::Publication;
use station_contracts::scene::BlockPlan;
use station_playout::compile_block;
use station_products::{Station, compile};
use station_renderer::{Layout, encode_png};

const FIXTURE: &str = "crates/renderer/tests/fixtures/publication.json";
const USAGE: &str = "usage:
  station-render [--config <dir>] frame --block <n> --frame <f> --out <png> [--publication <json>] [--caption <text>]
  station-render [--config <dir>] sheet --out <dir> [--publication <json>] [--block <n>]
  station-render [--config <dir>] bench [--publication <json>] [--block <n>] [--frames <n>]";

struct Args {
    config: PathBuf,
    command: String,
    block: Option<u64>,
    frame: u64,
    frames: Option<u64>,
    out: Option<PathBuf>,
    publication: Option<PathBuf>,
    caption: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: PathBuf::from("."),
        command: String::new(),
        block: None,
        frame: 0,
        frames: None,
        out: None,
        publication: None,
        caption: None,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        let mut value = |name: &str| iter.next().ok_or_else(|| format!("{name} needs a value"));
        let number = |text: String| {
            text.parse::<u64>()
                .map_err(|_| format!("`{text}` is not a number"))
        };
        match arg.as_str() {
            "--config" => args.config = PathBuf::from(value("--config")?),
            "--block" => args.block = Some(number(value("--block")?)?),
            "--frame" => args.frame = number(value("--frame")?)?,
            "--frames" => args.frames = Some(number(value("--frames")?)?),
            "--out" => args.out = Some(PathBuf::from(value("--out")?)),
            "--publication" => args.publication = Some(PathBuf::from(value("--publication")?)),
            "--caption" => args.caption = Some(value("--caption")?),
            "frame" | "sheet" | "bench" if args.command.is_empty() => args.command = arg,
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    if args.command.is_empty() {
        return Err("no command given".into());
    }
    Ok(args)
}

fn load_publication(path: &Path) -> Result<Publication, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

struct Studio {
    design: Design,
    station: Station,
    layout: Layout,
    fps: u64,
}

impl Studio {
    fn open(config: &Path) -> Result<Self, String> {
        let design = Design::load(config).map_err(|e| e.to_string())?;
        design.validate().map_err(|problems| problems.join("; "))?;
        let station = Station::load(config).map_err(|e| e.to_string())?;
        let mut layout = Layout::new(config).map_err(|e| e.to_string())?;
        for warning in layout.renderer().warnings() {
            eprintln!("warning: {warning}");
        }
        let fps = u64::from(design.flavor.fps);
        Ok(Self {
            design,
            station,
            layout,
            fps,
        })
    }

    /// Block `block` (a pass of the running order) starting at `start_unix`.
    fn plan(
        &mut self,
        block: u64,
        start_unix: u64,
        publication: Option<&Publication>,
    ) -> BlockPlan {
        let rundown = compile_block(&self.design, block, start_unix);
        let plan = compile(
            &self.design,
            &self.station,
            &rundown,
            publication,
            rundown.block_start_unix.cast_signed(),
            &mut self.layout,
        );
        for page in &plan.rejected {
            eprintln!(
                "warning: `{}` of {} not aired: {}",
                page.title,
                page.product_id,
                page.reasons.join("; ")
            );
        }
        plan
    }

    fn now(&self, plan: &BlockPlan, frame: u64) -> i64 {
        (plan.block_start_unix + frame / self.fps).cast_signed()
    }

    fn save(
        &mut self,
        plan: &BlockPlan,
        frame: u64,
        caption: Option<&str>,
        path: &Path,
    ) -> Result<(), String> {
        let mut buffer = vec![0u8; FRAME_BYTES];
        let now = self.now(plan, frame);
        self.layout
            .renderer()
            .draw(plan, frame, caption, now, &mut buffer);
        let png = encode_png(&buffer).ok_or("could not encode the frame")?;
        std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// A block start the publication is current at: the second after it was
/// created.
fn start_after(publication: &Publication) -> u64 {
    publication.created_unix.max(0).cast_unsigned() + 1
}

fn frame(args: &Args) -> Result<(), String> {
    let out = args.out.as_deref().ok_or("frame needs --out")?;
    let block = args.block.ok_or("frame needs --block")?;
    let mut studio = Studio::open(&args.config)?;
    let publication = args
        .publication
        .as_deref()
        .map(load_publication)
        .transpose()?;
    let start = publication.as_ref().map_or(0, start_after);
    let plan = studio.plan(block, start, publication.as_ref());
    studio.save(&plan, args.frame, args.caption.as_deref(), out)?;
    println!("{}", out.display());
    Ok(())
}

fn sheet(args: &Args) -> Result<(), String> {
    let out = args.out.as_deref().ok_or("sheet needs --out")?;
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut studio = Studio::open(&args.config)?;
    let path = args
        .publication
        .clone()
        .unwrap_or_else(|| args.config.join(FIXTURE));
    let publication = load_publication(&path)?;
    let base = args.block.unwrap_or(0);
    let start = start_after(&publication);
    let modes = studio.design.flavor.feature_rotation.len() as u64;
    let mut written = 0;

    // Every product from one block, the other feature modes from the blocks
    // that follow, then the same block with no publication at all.
    let sets: Vec<(String, u64, bool, bool)> =
        std::iter::once(("live".to_string(), base, true, false))
            .chain((1..modes).map(|n| (format!("feature{n}"), base + n, true, true)))
            .chain(std::iter::once((
                "fallback".to_string(),
                base,
                false,
                false,
            )))
            .collect();
    for (set, block, live, feature_only) in sets {
        let plan = studio.plan(block, start, live.then_some(&publication));
        for scene in &plan.scenes {
            let slot = studio.design.flavor.slots.get(scene.slot_index);
            if feature_only && slot.is_none_or(|slot| slot.product_id != "feature") {
                continue;
            }
            for (index, page) in scene.pages.iter().enumerate() {
                let name = format!(
                    "{set}-{:02}-{}-p{}.png",
                    scene.slot_index,
                    scene.product_id,
                    index + 1
                );
                let at = page.start_frame + (page.end_frame - page.start_frame) / 2;
                studio.save(&plan, at, None, &out.join(&name))?;
                written += 1;
            }
        }
        if set == "live" {
            // The moving layers: a caption, and the first frame of a page
            // (a cut).
            let caption =
                "Synthetic caption: the approved narration text for the page, in the band.";
            let conditions = plan.scenes.get(1).map_or(0, |s| s.start_frame);
            studio.save(
                &plan,
                conditions + 300,
                Some(caption),
                &out.join("live-caption.png"),
            )?;
            studio.save(&plan, conditions, None, &out.join("live-cut.png"))?;
            written += 2;
        }
    }
    println!("{written} pages written to {}", out.display());
    Ok(())
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "a validated block is at most 3600 seconds at a u32 frame rate, and percentile ranks are rounded up within the measured samples"
)]
fn bench(args: &Args) -> Result<(), String> {
    let mut studio = Studio::open(&args.config)?;
    let path = args
        .publication
        .clone()
        .unwrap_or_else(|| args.config.join(FIXTURE));
    let publication = load_publication(&path)?;
    let block = args.block.unwrap_or(0);
    let plan = studio.plan(block, start_after(&publication), Some(&publication));
    let total = plan.scenes.last().map_or(0, |s| s.end_frame);
    let frames = usize::try_from(args.frames.unwrap_or(total).min(total).max(1))
        .map_err(|_| "benchmark frame count exceeds this platform's index range")?;
    let caption =
        "Synthetic caption for timing: the approved narration text, as wide as the band takes.";

    let mut buffer = vec![0u8; FRAME_BYTES];
    let mut times = Vec::with_capacity(frames);
    let mut checksum = 0u64;
    let started = Instant::now();
    for frame in 0..frames {
        // Captions on for alternate five-second spans.
        let playback_frame = frame as u64;
        let captioned = (playback_frame / (5 * studio.fps)).is_multiple_of(2);
        let now = studio.now(&plan, playback_frame);
        let begin = Instant::now();
        studio.layout.renderer().draw(
            &plan,
            playback_frame,
            captioned.then_some(caption),
            now,
            &mut buffer,
        );
        times.push(begin.elapsed().as_secs_f64() * 1000.0);
        checksum = checksum.wrapping_add(u64::from(buffer[(frame * 7919) % FRAME_BYTES]));
    }
    let wall = started.elapsed().as_secs_f64();
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let (worst_frame, worst) = times.iter().copied().enumerate().fold(
        (0, 0.0f64),
        |acc, (i, t)| if t > acc.1 { (i, t) } else { acc },
    );
    let mut sorted = times.clone();
    sorted.sort_by(f64::total_cmp);
    let percentile =
        |p: f64| sorted[((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1];
    let budget = 1000.0 / f64::from(studio.design.flavor.fps);
    let late = times.iter().filter(|t| **t > budget).count();
    println!(
        "profile: {}",
        if cfg!(debug_assertions) {
            "debug (timings not representative)"
        } else {
            "release"
        }
    );
    println!(
        "frames: {frames} of block {block} ({} scenes, {} static pages rendered)",
        plan.scenes.len(),
        studio.layout.renderer().pages_rendered()
    );
    println!(
        "mean {mean:.3} ms  p50 {:.3} ms  p99 {:.3} ms  p99.9 {:.3} ms  max {worst:.3} ms (frame {worst_frame})",
        percentile(0.50),
        percentile(0.99),
        percentile(0.999)
    );
    println!("frames over {budget:.1} ms: {late}");
    println!(
        "wall {wall:.2} s, {:.0} frames/s, checksum {checksum}",
        frames as f64 / wall
    );
    Ok(())
}

fn main() -> ExitCode {
    let result = parse_args().and_then(|args| match args.command.as_str() {
        "frame" => frame(&args),
        "sheet" => sheet(&args),
        _ => bench(&args),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("station-render: {message}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
