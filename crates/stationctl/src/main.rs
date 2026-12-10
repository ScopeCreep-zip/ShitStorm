//! Local operator tool: validates the design contracts, shows the rundown and
//! station health, and sets the operator control flags. No network access.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use station_contracts::Design;
use station_playout::{block_index_at, compile_block, locate};

mod bench;
mod sources;
mod status;

const USAGE: &str = "\
usage: stationctl <command> [--root <dir>] [--state <dir>] [--at <unix-seconds>]
                            [--render <path>] [--frames <n>]

commands:
  check     validate the design contracts against each other
  rundown   print the compiled rundown for the block containing --at (default: now)
  now       print the block, slot and frame the station should be on at --at (default: now)
  status    summarise publication, sources, queues, playout, disk, transmitter and
            control flags from --state (render budget from --root)
  bench     run `station-render bench` (--render, default next to stationctl) on
            --root and fail when its p99 exceeds the runtime profile's target
  stop | resume            stop the broadcast (playout and transmitter exit) / clear the flag
  mute | unmute            replace programme audio with silence / restore it
  fallback | live          air local fallback pages only / return to published data
  pause | publish          hold the newsroom's current publication / resume publishing
";

struct Args {
    command: String,
    root: PathBuf,
    state: PathBuf,
    at: Option<u64>,
    render: Option<PathBuf>,
    frames: Option<u64>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or("missing command")?;
    let mut root = PathBuf::from(".");
    let mut state = PathBuf::from("./state");
    let mut at = None;
    let mut render = None;
    let mut frames = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--root" => root = PathBuf::from(value),
            "--state" => state = PathBuf::from(value),
            "--at" => {
                at = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--at: `{value}` is not unix seconds"))?,
                );
            }
            "--render" => render = Some(PathBuf::from(value)),
            "--frames" => {
                frames = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--frames: `{value}` is not a frame count"))?,
                );
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(Args {
        command,
        root,
        state,
        at,
        render,
        frames,
    })
}

fn load(root: &std::path::Path) -> Result<Design, String> {
    let design = Design::load(root).map_err(|e| e.to_string())?;
    design.validate().map_err(|problems| {
        let mut message = format!("{} contract problem(s):", problems.len());
        for problem in problems {
            message.push_str("\n  - ");
            message.push_str(&problem);
        }
        message
    })?;
    Ok(design)
}

/// Create or remove one operator flag under `<state>/control/`.
fn set_flag(state: &std::path::Path, flag: &str, on: bool) -> Result<(), String> {
    let dir = state.join("control");
    let path = dir.join(flag);
    if on {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        std::fs::write(&path, b"").map_err(|e| format!("{}: {e}", path.display()))?;
    } else if let Err(e) = std::fs::remove_file(&path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(format!("{}: {e}", path.display()));
    }
    println!("{flag}: {}", if on { "set" } else { "cleared" });
    Ok(())
}

fn run() -> Result<(), String> {
    let args = parse_args().map_err(|e| format!("{e}\n\n{USAGE}"))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let (seconds, nanos) = match args.at {
        Some(at) => (at, 0),
        None => (now.as_secs(), now.subsec_nanos()),
    };
    match args.command.as_str() {
        "status" => status::print(&args.state, &args.root, now.as_secs()),
        "bench" => bench::run(&args.root, args.render.as_deref(), args.frames)?,
        "stop" => set_flag(&args.state, "stop", true)?,
        "resume" => set_flag(&args.state, "stop", false)?,
        "mute" => set_flag(&args.state, "mute", true)?,
        "unmute" => set_flag(&args.state, "mute", false)?,
        "fallback" => set_flag(&args.state, "force-fallback", true)?,
        "live" => set_flag(&args.state, "force-fallback", false)?,
        "pause" => set_flag(&args.state, "pause-publication", true)?,
        "publish" => set_flag(&args.state, "pause-publication", false)?,
        "check" => {
            let design = load(&args.root)?;
            let rundown = compile_block(&design, 0);
            println!(
                "ok: {} products, {} slots, {} frames and {} samples per block",
                design.catalog.products.len(),
                rundown.cues.len(),
                rundown.frames,
                rundown.samples
            );
        }
        "rundown" => {
            let design = load(&args.root)?;
            let rundown = compile_block(&design, block_index_at(&design, seconds));
            println!(
                "{}",
                serde_json::to_string_pretty(&rundown).map_err(|e| e.to_string())?
            );
        }
        "now" => {
            let design = load(&args.root)?;
            let position = locate(&design, seconds, nanos);
            let slot = &design.flavor.slots[position.slot_index];
            println!(
                "block {} slot {} ({}) frame {}",
                position.block_index, position.slot_index, slot.product_id, position.frame_in_block
            );
        }
        other => return Err(format!("unknown command `{other}`\n\n{USAGE}")),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("stationctl: {message}");
            ExitCode::FAILURE
        }
    }
}
