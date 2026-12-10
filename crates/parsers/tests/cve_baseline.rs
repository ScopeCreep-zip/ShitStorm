//! CVE List midnight baseline: a zip whose single entry is a zip of records.

pub mod common;

use std::io::{Cursor, Write};
use std::path::PathBuf;

use common::{fixture, receipt_for};
use station_contracts::observation::Observation;
use station_parsers::{Limits, ParseError, parse_file};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn zip_of(entries: &[(&str, &[u8])], method: CompressionMethod) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(method);
    for (name, data) in entries {
        w.start_file(*name, options).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn inner() -> Vec<u8> {
    zip_of(
        &[
            (
                "cves/2024/4xxx/CVE-2024-4947.json",
                &fixture("CVE-2024-4947.json"),
            ),
            (
                "cves/2026/20xxx/CVE-2026-20001.json",
                &fixture("CVE-2026-20001.json"),
            ),
        ],
        CompressionMethod::Deflated,
    )
}

fn baseline(inner: &[u8]) -> Vec<u8> {
    zip_of(&[("cves.zip", inner)], CompressionMethod::Stored)
}

/// Spool the body under a fresh directory and parse it as `parse_file` does
/// in production. Returns the result and the directory's leftover names.
fn parse_spooled(
    name: &str,
    body: &[u8],
    limits: &Limits,
) -> (Result<Vec<Observation>, ParseError>, Vec<String>) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("baseline-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cve-20261209T000000Z-0123456789abcdef.body");
    std::fs::write(&path, body).unwrap();
    let receipt = receipt_for("src", "cve_release", "vulnerability identity", body);
    let mut out = Vec::new();
    let result = parse_file(&path, &receipt, limits, &mut |line| {
        if let station_parsers::Output::Observation(o) = line {
            out.push(o);
        }
        Ok(())
    })
    .map(|()| out);
    let mut left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    (result, left)
}

#[test]
fn nested_baseline_is_read_and_its_scratch_file_removed() {
    let (result, left) = parse_spooled("ok", &baseline(&inner()), &Limits::default());
    let ids: Vec<String> = result.unwrap().into_iter().map(|o| o.record_id).collect();
    assert_eq!(ids, vec!["CVE-2024-4947", "CVE-2026-20001"]);
    assert_eq!(left, vec!["cve-20261209T000000Z-0123456789abcdef.body"]);
}

#[test]
fn nested_baseline_gets_the_archive_safety_limits() {
    let rec = fixture("CVE-2024-4947.json");
    // Traversal inside the inner archive.
    let traversal = zip_of(
        &[("cves/../CVE-2024-4947.json", &rec)],
        CompressionMethod::Deflated,
    );
    // An archive nested in the inner archive.
    let double = baseline(&baseline(&inner()));
    // The same path twice (two ids under different directories is a duplicate id).
    let twice = zip_of(
        &[
            ("a/CVE-2024-4947.json", &rec),
            ("b/CVE-2024-4947.json", &rec),
        ],
        CompressionMethod::Deflated,
    );
    for (name, body, code) in [
        ("traversal", baseline(&traversal), "archive"),
        ("double", double, "archive"),
        ("twice", baseline(&twice), "duplicate_id"),
    ] {
        let (result, left) = parse_spooled(name, &body, &Limits::default());
        assert_eq!(result.unwrap_err().code, code, "{name}");
        assert_eq!(left.len(), 1, "{name}: scratch file left behind: {left:?}");
    }

    // The inner archive is bounded by the bulk budget while it is copied.
    let small = Limits {
        bulk_body_max_bytes: 512,
        ..Limits::default()
    };
    let (result, left) = parse_spooled("size", &baseline(&inner()), &small);
    assert_eq!(result.unwrap_err().code, "too_large");
    assert_eq!(left.len(), 1);

    // A deflated outer entry that expands far beyond its compressed size.
    let mut padded = inner();
    padded.extend(std::iter::repeat_n(0u8, 4 * 1024 * 1024));
    let bomb = zip_of(&[("cves.zip", &padded)], CompressionMethod::Deflated);
    let (result, _) = parse_spooled("ratio", &bomb, &Limits::default());
    assert_eq!(result.unwrap_err().code, "too_large");

    // The baseline's own entry ceiling applies to the inner archive.
    let few = Limits {
        baseline_max_entries: 1,
        ..Limits::default()
    };
    let (result, _) = parse_spooled("count", &baseline(&inner()), &few);
    assert_eq!(result.unwrap_err().code, "too_many_records");
}
