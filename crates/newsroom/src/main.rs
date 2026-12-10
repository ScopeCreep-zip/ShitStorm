//! `station-newsroom run|once|show [--config <dir>] [--state <dir>] [--as-of <unix>]`

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use station_newsroom::publish;
use station_newsroom::runner::{self, Runner};
use station_newsroom::timeutil::format_rfc3339;
use station_newsroom::{Config, DATABASE_PATH, Result, Store, ingest};

const USAGE: &str =
    "usage: station-newsroom <run|once|show> [--config <dir>] [--state <dir>] [--as-of <unix>]";
const POLL_INTERVAL: Duration = Duration::from_secs(5);

struct Args {
    command: String,
    config: PathBuf,
    state: PathBuf,
    as_of: Option<i64>,
}

fn parse_args() -> std::result::Result<Args, String> {
    let mut args = Args {
        command: String::new(),
        config: PathBuf::from("."),
        state: PathBuf::from("./state"),
        as_of: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--config" => args.config = PathBuf::from(value("--config")?),
            "--state" => args.state = PathBuf::from(value("--state")?),
            "--as-of" => {
                args.as_of = Some(
                    value("--as-of")?
                        .parse()
                        .map_err(|_| "--as-of takes Unix seconds")?,
                );
            }
            "run" | "once" | "show" if args.command.is_empty() => args.command = a,
            other => return Err(format!("unexpected argument: {other}")),
        }
    }
    if args.command.is_empty() {
        return Err("missing command".into());
    }
    Ok(args)
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().cast_signed())
        .unwrap_or(0)
}

fn publish_and_log(cfg: &Config, state: &Path, store: &mut Store, as_of: i64) -> Result<()> {
    runner::log_publish(&publish::publish(cfg, state, store, as_of)?);
    Ok(())
}

fn once(cfg: &Config, state: &Path, as_of: Option<i64>) -> Result<()> {
    let mut store = Store::open(&state.join(DATABASE_PATH))?;
    let now = as_of.unwrap_or_else(now_unix);
    runner::log_ingest(&ingest::ingest_spool(&mut store, state, now)?);
    publish::prune(cfg, state, &mut store, now)?;
    publish_and_log(cfg, state, &mut store, now)
}

fn run(cfg: &Config, state: &Path, as_of: Option<i64>) -> Result<()> {
    let mut store = Store::open(&state.join(DATABASE_PATH))?;
    let mut runner = Runner::default();
    if let Err(e) = publish::reconcile(cfg, state, &store) {
        runner.storage.absorb(e, as_of.unwrap_or_else(now_unix))?;
    }
    loop {
        runner.step(cfg, state, &mut store, as_of.unwrap_or_else(now_unix))?;
        sleep(POLL_INTERVAL);
    }
}

fn show(state: &Path) -> Result<()> {
    let Some(p) = publish::read_current(state)? else {
        println!("no current publication");
        return Ok(());
    };
    let v = &p.views;
    println!("publication {} revision {}", p.publication_id, p.revision);
    println!("created     {}", format_rfc3339(p.created_unix));
    println!(
        "valid until {} ({})",
        format_rfc3339(p.valid_until_unix),
        if p.is_current(now_unix()) {
            "current"
        } else {
            "expired"
        }
    );
    println!("policy      {}", p.policy_version);
    for a in &v.conditions {
        println!(
            "  {:<24} current={:?} ({}) outlook={:?} ({})",
            a.scope.label(),
            a.current,
            a.current_event_count,
            a.outlook,
            a.outlook_event_count
        );
    }
    println!(
        "vulnerabilities {} | patches {} | advisories {} | news {} | incidents {} | outages {} | media {} | bulletins {} | corrections {} | credits {}",
        v.vulnerabilities.len(),
        v.patches.len(),
        v.advisories.len(),
        v.news.len(),
        v.incidents.len(),
        v.outages.len(),
        v.media.len(),
        v.bulletins.len(),
        v.corrections.len(),
        p.credits.len()
    );
    match &v.kev_trend {
        Some(t) => println!(
            "kev trend: last 7 days {} | previous 7 days {} | catalog {}",
            t.last_7_days, t.previous_7_days, t.catalog_total
        ),
        None => println!("kev trend: unknown"),
    }
    for h in &v.source_health {
        println!("  source {:<20} {:?}", h.source_id, h.freshness);
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match args.command.as_str() {
        "show" => show(&args.state),
        command => Config::load(&args.config).and_then(|cfg| match command {
            "once" => once(&cfg, &args.state, args.as_of),
            _ => run(&cfg, &args.state, args.as_of),
        }),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("station-newsroom: {e}");
            ExitCode::FAILURE
        }
    }
}
