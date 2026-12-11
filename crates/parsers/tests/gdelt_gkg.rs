//! GDELT GKG 2.1 batches (`gdelt_gkg`). The fixture is eight rows cut from
//! the live batch 20261211060000, retrieved 2026-12-11T05:53:35Z: three
//! carry theme CYBER_ATTACK, one only WB_670_ICT_SECURITY.

pub mod common;

use std::io::{Cursor, Read, Write};

use common::receipt_for;
use station_contracts::observation::{Observation, Payload};
use station_parsers::{Limits, ParseError, parse_bytes};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const FIXTURE: &str = "gdelt_gkg_20261211060000.gkg.csv.zip";
const NAME: &str = "20261211060000.gkg.csv";
const RETRIEVED: &str = "2026-12-11T05:53:35Z";

fn parse_at(
    body: &[u8],
    retrieved_at: &str,
    limits: &Limits,
) -> Result<Vec<Observation>, ParseError> {
    let mut receipt = receipt_for("src", "gdelt_gkg", "media attention", body);
    receipt.retrieved_at = retrieved_at.into();
    parse_bytes(body, &receipt, limits)
}

fn parse(body: &[u8]) -> Result<Vec<Observation>, ParseError> {
    parse_at(body, RETRIEVED, &Limits::default())
}

fn err(body: &[u8]) -> &'static str {
    parse(body).unwrap_err().code
}

/// (interval, matched, total) of each observation.
fn counts(out: &[Observation]) -> Vec<(String, u64, u64)> {
    out.iter()
        .map(|o| match &o.payload {
            Payload::Media(m) => (format!("{}..{}", m.start, m.end), m.matched, m.total),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn fixture_rows() -> Vec<String> {
    let mut zip = ZipArchive::new(Cursor::new(common::fixture(FIXTURE))).unwrap();
    let mut text = String::new();
    zip.by_name(NAME)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text.lines().map(str::to_string).collect()
}

fn archive(entries: &[(&str, String)]) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in entries {
        w.start_file(*name, options).unwrap();
        w.write_all(text.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// The fixture's rows, each passed through `edit`, as one batch.
fn batch(edit: impl Fn(usize, &mut Vec<String>)) -> Vec<u8> {
    let rows: Vec<String> = fixture_rows()
        .into_iter()
        .enumerate()
        .map(|(i, row)| {
            let mut fields: Vec<String> = row.split('\t').map(str::to_string).collect();
            edit(i, &mut fields);
            fields.join("\t")
        })
        .collect();
    archive(&[(NAME, rows.join("\n") + "\n")])
}

#[test]
fn a_live_batch_is_one_interval_ending_at_its_stamp() {
    let out = parse(&common::fixture(FIXTURE)).unwrap();
    assert_eq!(
        counts(&out),
        [(
            "2026-12-11T05:45:00Z..2026-12-11T06:00:00Z".to_string(),
            3,
            8
        )]
    );
    let Payload::Media(m) = &out[0].payload else {
        unreachable!()
    };
    assert_eq!(
        (m.query_id.as_str(), m.index.as_str()),
        ("src", "gdelt-gkg-2.1")
    );
    assert_eq!(out[0].record_id, "src:2026-12-11T05:45:00Z");
    assert_eq!(out[0].observed_at.as_deref(), Some("2026-12-11T05:45:00Z"));
}

#[test]
fn only_distinct_web_documents_are_counted() {
    // Row 1 is a CYBER_ATTACK article; as a citation-only document it is
    // neither matched nor in the denominator.
    let citation = batch(|i, f| {
        if i == 1 {
            f[2] = "2".into();
        }
    });
    let c = &counts(&parse(&citation).unwrap())[0];
    assert_eq!((c.1, c.2), (2, 7));
    // Row 0 repeats row 1's document: one document, matched once.
    let rows = fixture_rows();
    let url = rows[1].split('\t').nth(4).unwrap().to_string();
    let repeated = batch(|i, f| {
        if i == 0 {
            f[4].clone_from(&url);
        }
    });
    let c = &counts(&parse(&repeated).unwrap())[0];
    assert_eq!((c.1, c.2), (3, 7));
    // The theme must be listed whole, not as part of another name.
    let near = batch(|_, f| f[7] = f[7].replace("CYBER_ATTACK", "CYBER_ATTACKS"));
    assert_eq!(counts(&parse(&near).unwrap())[0].1, 0);
}

#[test]
fn an_empty_batch_reports_nothing() {
    assert_eq!(parse(&archive(&[(NAME, String::new())])).unwrap(), []);
    let citations_only = batch(|_, f| f[2] = "2".into());
    assert_eq!(parse(&citations_only).unwrap(), []);
}

#[test]
fn rows_must_belong_to_the_batch_the_file_names() {
    assert_eq!(
        err(&batch(|i, f| if i == 3 {
            f[1] = "20261211054500".into();
        })),
        "invalid_field"
    );
    assert_eq!(
        err(&batch(|i, f| if i == 3 {
            f[0] = "20261211054500-9".into();
        })),
        "invalid_field"
    );
    assert_eq!(
        err(&batch(|i, f| if i == 3 {
            f.pop();
        })),
        "malformed"
    );
    assert_eq!(
        err(&batch(|i, f| if i == 3 {
            f[4].clear();
        })),
        "malformed"
    );
    // A stamp off the quarter hour, or more than one interval after
    // retrieval, is not a GDELT batch.
    let rows = fixture_rows()
        .join("\n")
        .replace("20261211060000", "20261211060500");
    assert_eq!(
        err(&archive(&[("20261211060500.gkg.csv", rows)])),
        "invalid_field"
    );
    let early = parse_at(
        &common::fixture(FIXTURE),
        "2026-12-11T05:44:59Z",
        &Limits::default(),
    );
    assert_eq!(early.unwrap_err().code, "invalid_field");
}

#[test]
fn the_archive_must_be_one_named_entry() {
    let text = fixture_rows().join("\n");
    assert_eq!(err(&archive(&[("export.csv", text.clone())])), "archive");
    assert_eq!(
        err(&archive(&[("gkg/20261211060000.gkg.csv", text.clone())])),
        "archive"
    );
    assert_eq!(
        err(&archive(&[
            (NAME, text.clone()),
            ("20261211061500.gkg.csv", text)
        ])),
        "too_many_records"
    );
    assert_eq!(
        err(b"Please limit requests to one every 5 seconds"),
        "archive"
    );
}

#[test]
fn a_corrupt_archive_is_refused() {
    let body = common::fixture(FIXTURE);
    assert_eq!(err(&body[..body.len() / 2]), "archive");
    // Damage the compressed data itself: the deflate stream or its CRC fails.
    let mut flipped = body.clone();
    let middle = 30 + NAME.len() + 2000;
    flipped[middle] ^= 0xff;
    assert_eq!(err(&flipped), "archive");
}

#[test]
fn the_limits_bound_the_batch() {
    let body = common::fixture(FIXTURE);
    let with = |limits: Limits| parse_at(&body, RETRIEVED, &limits).unwrap_err().code;
    assert_eq!(
        with(Limits {
            gkg_entry_max_bytes: 1024,
            ..Limits::default()
        }),
        "too_large"
    );
    assert_eq!(
        with(Limits {
            gkg_max_records: 7,
            ..Limits::default()
        }),
        "too_many_records"
    );
    assert_eq!(
        with(Limits {
            archive_max_ratio: 2,
            ..Limits::default()
        }),
        "too_large"
    );
    assert_eq!(
        with(Limits {
            small_body_max_bytes: 1024,
            ..Limits::default()
        }),
        "too_large"
    );
    // A highly compressible entry (a bomb's shape) is refused on its ratio
    // before it is expanded.
    let bomb = archive(&[(NAME, "\t".repeat(26).repeat(400_000))]);
    assert_eq!(err(&bomb), "too_large");
}
