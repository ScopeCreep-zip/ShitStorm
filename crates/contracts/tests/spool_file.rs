use std::fs;
use std::io::Read as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;
use std::process::Command;

use station_contracts::spool_file::{self, SpoolFileError};

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("station-spool-file-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn refusal(result: Result<fs::File, SpoolFileError>) -> String {
    match result {
        Err(SpoolFileError::Refused { cause, .. }) => cause,
        Err(other) => panic!("expected a refusal, got {other}"),
        Ok(_) => panic!("expected a refusal, the file opened"),
    }
}

#[test]
fn regular_file_owned_by_the_directory_owner_opens() {
    let dir = scratch("regular");
    let path = dir.join("a.jsonl");
    fs::write(&path, "line\n").unwrap();
    let mut text = String::new();
    spool_file::open(&path)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "line\n");
}

#[test]
fn symbolic_link_is_refused_even_to_a_good_file() {
    let dir = scratch("symlink");
    let target = dir.join("target.jsonl");
    fs::write(&target, "line\n").unwrap();
    let link = dir.join("link.jsonl");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(refusal(spool_file::open(&link)), "is a symbolic link");
}

#[test]
fn fifo_is_refused_without_blocking() {
    let dir = scratch("fifo");
    let fifo = dir.join("pipe.jsonl");
    let status = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(status.success());
    let cause = refusal(spool_file::open(&fifo));
    assert!(cause.starts_with("is not a regular file"), "{cause}");
}

#[test]
fn directory_is_refused() {
    let dir = scratch("dir");
    let sub = dir.join("sub.jsonl");
    fs::create_dir(&sub).unwrap();
    assert_eq!(refusal(spool_file::open(&sub)), "is a directory");
}

#[test]
fn missing_file_is_not_found_not_refused() {
    let dir = scratch("missing");
    let err = spool_file::open(&dir.join("absent.jsonl")).unwrap_err();
    assert!(err.is_not_found(), "{err}");
}

#[test]
fn owner_rule_compares_file_and_directory_uids() {
    assert!(spool_file::check_owner(990, 990).is_ok());
    let cause = spool_file::check_owner(1000, 990).unwrap_err();
    assert_eq!(cause, "owned by uid 1000, the spool directory by uid 990");
}

/// A file this test creates in `/tmp` is the test user's while `/tmp` is
/// root's, which is the foreign-owner case without needing chown.
#[test]
fn file_owned_by_someone_other_than_the_directory_owner_is_refused() {
    // macOS links /tmp to /private/tmp; the helper does not follow a
    // linked parent, so name the real directory.
    let tmp = fs::canonicalize("/tmp").unwrap();
    let dir_uid = fs::metadata(&tmp).unwrap().uid();
    let path = tmp.join(format!("station-spool-file-owner-{}", std::process::id()));
    fs::write(&path, "x").unwrap();
    let file_uid = fs::metadata(&path).unwrap().uid();
    let result = spool_file::open(&path);
    fs::remove_file(&path).unwrap();
    if file_uid == dir_uid {
        // Running as root: the case cannot be built here; the rule itself is
        // covered by `owner_rule_compares_file_and_directory_uids`.
        assert!(result.is_ok());
    } else {
        assert_eq!(
            refusal(result),
            format!("owned by uid {file_uid}, the spool directory by uid {dir_uid}")
        );
    }
}
