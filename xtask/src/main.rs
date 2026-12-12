//! `cargo xtask <command>`: repository guardrails, adapted from the
//! ScopeCreep-zip/Rekindle xtask. Every check prints its findings as
//! `path:line: message` and the process exits non-zero if any check fails.

mod boundaries;
mod design;
mod duplication;
mod lints;
mod sizes;
mod source;
mod tells;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: cargo xtask <command>

  check [--fast]          run every guardrail (--fast skips the slow external ones)
  ci                      fmt --check, clippy -D warnings, tests, then `check`
  baseline                rewrite xtask/known-oversize.txt and xtask/known-duplication.txt
                          (only to accept a deliberate change; both should shrink over time)

  check-workspace-lints   every workspace member inherits [workspace.lints]
  check-file-sizes        600-line ceiling per Rust file (baseline may only shrink)
  check-duplication       no type name or function body repeated across crates
  check-network-boundary  only the broker and transmitter link network crates
  check-panic-lints       untrusted-input crates deny unwrap/expect/panic
  check-ai-tells          no placeholder comments, stubs or tautological asserts
  check-secret-debug      secret-holding types never derive Debug
  check-spec-untouched    design/ matches the design zip byte for byte
  check-design            the design package's checks (tools/verify-design.sh) and `stationctl check`
  check-supply-chain      cargo deny check advisories bans sources
";

/// The outcome of one check: findings, or nothing when it passes.
pub type Findings = Vec<String>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn run(name: &str, check: impl FnOnce(&Path) -> Result<Findings, String>) -> bool {
    match check(&root()) {
        Ok(findings) if findings.is_empty() => {
            println!("ok    {name}");
            true
        }
        Ok(findings) => {
            println!("FAIL  {name} ({} finding(s))", findings.len());
            for finding in findings {
                println!("      {finding}");
            }
            false
        }
        Err(error) => {
            println!("FAIL  {name}: {error}");
            false
        }
    }
}

fn check_all(fast: bool) -> bool {
    let mut ok = true;
    ok &= run("check-workspace-lints", lints::workspace_lints);
    ok &= run("check-file-sizes", |root| Ok(sizes::check(root)));
    ok &= run("check-duplication", duplication::check);
    ok &= run("check-network-boundary", boundaries::network);
    ok &= run("check-panic-lints", lints::panic_lints);
    ok &= run("check-ai-tells", |root| Ok(tells::check(root)));
    ok &= run("check-secret-debug", boundaries::secret_debug);
    ok &= run("check-spec-untouched", design::spec_untouched);
    if !fast {
        ok &= run("check-design", design::verify);
        ok &= run("check-supply-chain", design::supply_chain);
    }
    ok
}

fn cargo(args: &[&str]) -> bool {
    println!("$ cargo {}", args.join(" "));
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(args)
        .current_dir(root())
        .status()
        .is_ok_and(|s| s.success())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fast = args.iter().any(|a| a == "--fast");
    let ok = match args.first().map(String::as_str) {
        Some("check") => check_all(fast),
        Some("ci") => {
            cargo(&["fmt", "--all", "--", "--check"])
                && cargo(&[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ])
                && cargo(&["test", "--workspace", "--locked", "--no-fail-fast"])
                && check_all(false)
        }
        Some("baseline") => {
            let a = sizes::write_baseline(&root());
            let b = duplication::write_baseline(&root());
            a.and(b).map_err(|e| eprintln!("{e}")).is_ok()
        }
        Some("check-workspace-lints") => run("check-workspace-lints", lints::workspace_lints),
        Some("check-file-sizes") => run("check-file-sizes", |root| Ok(sizes::check(root))),
        Some("check-duplication") => run("check-duplication", duplication::check),
        Some("check-network-boundary") => run("check-network-boundary", boundaries::network),
        Some("check-panic-lints") => run("check-panic-lints", lints::panic_lints),
        Some("check-ai-tells") => run("check-ai-tells", |root| Ok(tells::check(root))),
        Some("check-secret-debug") => run("check-secret-debug", boundaries::secret_debug),
        Some("check-spec-untouched") => run("check-spec-untouched", design::spec_untouched),
        Some("check-design") => run("check-design", design::verify),
        Some("check-supply-chain") => run("check-supply-chain", design::supply_chain),
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
