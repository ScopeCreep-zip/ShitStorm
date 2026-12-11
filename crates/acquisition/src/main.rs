//! `station-broker`: fetch enabled registry sources into the raw spool.

use std::path::PathBuf;
use std::process::ExitCode;

use station_acquisition::broker::{Broker, Outcome};
use station_acquisition::client::HttpClient;
use station_acquisition::config::{Budgets, Registry};
use station_acquisition::timeutil;

const USAGE: &str =
    "usage: station-broker [--config <dir>] [--state <dir>] [--credentials <dir>] <command>

commands:
  run                   poll enabled sources until <state>/control/stop exists
  once [--source <id>]  run one cycle and the wanted record lookups (or one
                        named source), then exit
  list                  show every registry source and whether it would be fetched

options:
  --config <dir>        directory holding config/ and intelligence/ (default .)
  --state <dir>         state directory (default ./state)
  --credentials <dir>   directory of token files named after the source id
                        (default $CREDENTIALS_DIRECTORY, if set)";

fn main() -> ExitCode {
    let mut config = PathBuf::from(".");
    let mut state = PathBuf::from("./state");
    let mut credentials: Option<PathBuf> = std::env::var_os("CREDENTIALS_DIRECTORY")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let mut command: Option<String> = None;
    let mut only: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" | "--state" | "--credentials" | "--source" => {
                let Some(value) = args.next() else {
                    eprintln!("{arg} needs a value\n{USAGE}");
                    return ExitCode::from(2);
                };
                match arg.as_str() {
                    "--config" => config = value.into(),
                    "--state" => state = value.into(),
                    "--credentials" => credentials = Some(value.into()),
                    _ => only = Some(value),
                }
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "run" | "once" | "list" if command.is_none() => command = Some(arg),
            _ => {
                eprintln!("unexpected argument\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let Some(command) = command else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if only.is_some() && command != "once" {
        eprintln!("--source is only valid with 'once'\n{USAGE}");
        return ExitCode::from(2);
    }

    let registry = match Registry::load(&config) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("station-broker: {e}");
            return ExitCode::from(2);
        }
    };
    if command == "list" {
        println!(
            "{:<20} {:<8} {:<26} {:<16} {:>5} {:<6} ORIGIN",
            "ID", "ENABLED", "FETCHABLE", "ADAPTER", "POLL", "CLASS"
        );
        for s in &registry.sources {
            println!(
                "{:<20} {:<8} {:<26} {:<16} {:>4}m {:<6} {}",
                s.id,
                if s.live_enabled { "yes" } else { "no" },
                s.blocked_reason().unwrap_or("yes"),
                s.adapter,
                s.poll_minutes,
                format!("{:?}", s.body_class).to_lowercase(),
                s.allowed_origin
            );
        }
        let enabled = registry.sources.iter().filter(|s| s.live_enabled).count();
        println!("{} sources, {} enabled", registry.sources.len(), enabled);
        return ExitCode::SUCCESS;
    }

    let budgets = match Budgets::load(&config) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("station-broker: {e}");
            return ExitCode::from(2);
        }
    };
    if let Some(id) = &only
        && registry.get(id).is_none()
    {
        eprintln!("station-broker: no such source in the registry");
        return ExitCode::from(2);
    }
    let client = HttpClient::new(&budgets);
    let broker = match Broker::new(registry, budgets, client, &state, credentials.as_deref()) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("station-broker: state directory: {e}");
            return ExitCode::FAILURE;
        }
    };

    if command == "run" {
        let stop = state.join("control/stop");
        broker.run_loop(|| stop.exists());
        return ExitCode::SUCCESS;
    }

    let now = timeutil::now();
    let mut reports = broker.run_cycle(now, only.as_deref());
    if only.is_none() {
        reports.extend(broker.run_lookups(now));
    }
    let mut failed = false;
    for r in &reports {
        let text = match &r.outcome {
            Outcome::Fetched { receipt_id, bytes } => {
                format!("fetched {bytes} bytes as {receipt_id}")
            }
            Outcome::NotModified => "not modified".to_string(),
            Outcome::Unchanged => "unchanged".to_string(),
            Outcome::NotHeld => "no record held".to_string(),
            Outcome::AssetPending => "the listed file is not served yet".to_string(),
            Outcome::Failed { kind, detail, .. } => {
                failed = true;
                format!("failed ({kind}): {detail}")
            }
            Outcome::Disabled => "disabled (live_enabled is false); not fetched".to_string(),
            Outcome::Blocked(reason) => format!("not fetchable: {reason}"),
            Outcome::NotDue => "not due".to_string(),
        };
        println!("{}: {text}", r.source_id);
    }
    if reports.is_empty() {
        println!("no enabled sources");
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
