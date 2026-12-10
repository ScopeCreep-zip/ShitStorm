//! Spool entries that are not files the parser left (a symbolic link, a
//! FIFO) are refused with their cause and moved aside, never read.

use std::fs;
use std::path::Path;
use std::process::Command;

use station_newsroom::{DATABASE_PATH, Store, ingest};

fn state(name: &str) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("spool-safety-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(ingest::SPOOL_DIR)).unwrap();
    dir
}

#[test]
fn symlinked_and_fifo_spool_files_are_rejected_with_the_cause() {
    let state = state("links");
    let spool = state.join(ingest::SPOOL_DIR);
    let outside = state.join("outside.jsonl");
    fs::write(&outside, "").unwrap();
    std::os::unix::fs::symlink(&outside, spool.join("0001.jsonl")).unwrap();
    std::os::unix::fs::symlink(&outside, spool.join("0002.receipt.json")).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(spool.join("0003.jsonl"))
            .status()
            .unwrap()
            .success()
    );
    let mut store = Store::open(&state.join(DATABASE_PATH)).unwrap();
    let report = ingest::ingest_spool(&mut store, &state, 0).unwrap();
    assert_eq!(report.applied, Vec::<String>::new());
    let reasons: Vec<(&str, &str)> = report
        .rejected
        .iter()
        .map(|(n, r)| (n.as_str(), r.as_str()))
        .collect();
    assert_eq!(
        reasons,
        [
            ("0001.jsonl", "spool file refused: is a symbolic link"),
            (
                "0002.receipt.json",
                "spool file refused: is a symbolic link"
            ),
            (
                "0003.jsonl",
                "spool file refused: is not a regular file (FIFO, socket or device)"
            ),
        ]
    );
    let rejected = state.join(ingest::REJECTED_DIR);
    assert!(
        fs::symlink_metadata(rejected.join("0001.jsonl"))
            .unwrap()
            .is_symlink()
    );
    assert!(fs::read_dir(&spool).unwrap().next().is_none());
}
