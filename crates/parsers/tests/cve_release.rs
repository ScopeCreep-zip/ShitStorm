//! CVE List delta archives: record mapping and archive hygiene.

pub mod common;

use std::io::{Cursor, Write};

use common::{code, fixture, run, run_with};
use station_contracts::observation::{
    Affected, AffectedStatus, Observation, Payload, RecordState, Severity, Vulnerability,
};
use station_parsers::Limits;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        if name.ends_with('/') {
            w.add_directory(name.trim_end_matches('/'), options)
                .unwrap();
        } else {
            w.start_file(*name, options).unwrap();
            w.write_all(data).unwrap();
        }
    }
    w.finish().unwrap().into_inner()
}

/// An archive whose single entry carries exactly `name`, bypassing the
/// writer's own name normalisation: write a same-length stand-in name, then patch both the
/// local header and the central directory.
fn zip_raw_name(name: &str, data: &[u8]) -> Vec<u8> {
    let placeholder = "q".repeat(name.len());
    let mut out = zip_of(&[(&placeholder, data)]);
    let mut patched = 0;
    for i in 0..=out.len() - name.len() {
        if out[i..i + name.len()] == *placeholder.as_bytes() {
            out[i..i + name.len()].copy_from_slice(name.as_bytes());
            patched += 1;
        }
    }
    assert_eq!(patched, 2, "{name}");
    out
}

fn delta() -> Vec<u8> {
    zip_of(&[
        ("deltaCves/", b""),
        (
            "deltaCves/CVE-2024-4947.json",
            &fixture("CVE-2024-4947.json"),
        ),
        (
            "deltaCves/CVE-2026-20001.json",
            &fixture("CVE-2026-20001.json"),
        ),
        (
            "deltaCves/CVE-2026-20002.json",
            &fixture("CVE-2026-20002.json"),
        ),
    ])
}

fn vuln(o: &Observation) -> &Vulnerability {
    match &o.payload {
        Payload::Vulnerability(v) => v,
        _ => panic!("kind"),
    }
}

fn parse(body: &[u8]) -> Result<Vec<Observation>, station_parsers::ParseError> {
    run("cve_release", "vulnerability identity", body)
}

#[test]
fn happy_path_maps_the_cve_record() {
    let out = parse(&delta()).unwrap();
    // The REJECTED record is a revision with no facts, so a withdrawal can
    // reach anything published about it.
    assert_eq!(
        out.iter().map(|o| o.record_id.as_str()).collect::<Vec<_>>(),
        vec!["CVE-2024-4947", "CVE-2026-20001", "CVE-2026-20002"]
    );
    let rejected = vuln(&out[2]);
    assert_eq!(rejected.state, RecordState::Rejected);
    assert!(
        rejected.severity.is_empty()
            && rejected.affected.is_empty()
            && rejected.description.is_none()
    );
    assert_eq!(vuln(&out[0]).state, RecordState::Published);

    let a = vuln(&out[0]);
    assert_eq!(a.id, "CVE-2024-4947");
    assert_eq!(a.description.as_deref(), Some("Fixture description."));
    // One entry per stated version, with the CNA's own range text.
    assert_eq!(
        a.affected,
        vec![Affected {
            ecosystem: None,
            vendor: Some("Google".into()),
            product: "Chrome".into(),
            version_text: Some("125.0.6422.60 <125.0.6422.60".into()),
            status: AffectedStatus::Affected,
            fixed_version: None,
        }]
    );
    // The CNA gave no score, so the ADP's is used and attributed to it.
    assert_eq!(
        a.severity,
        vec![Severity {
            system: "CVSS 3.1".into(),
            score: 9.6,
            vector: Some("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:H/I:H/A:H".into()),
            assessor: "CISA-ADP".into(),
        }]
    );
    assert_eq!(out[0].published_at.as_deref(), Some("2024-05-15T20:42:19Z"));
    assert_eq!(out[0].revision, "2025-10-21T23:05:23.471Z");

    let b = vuln(&out[1]);
    assert_eq!(b.description, None);
    // The library twice (a version range, then no versions) and the CLI.
    assert_eq!(
        b.affected
            .iter()
            .map(|x| (x.product.as_str(), x.version_text.as_deref(), x.status))
            .collect::<Vec<_>>(),
        vec![
            (
                "Example Library",
                Some("0 <3.2.1"),
                AffectedStatus::Affected
            ),
            ("Example Library", None, AffectedStatus::Unknown),
            ("Example CLI", None, AffectedStatus::Unknown),
        ]
    );
    assert_eq!(
        (
            b.severity[0].system.as_str(),
            b.severity[0].score,
            b.severity[0].assessor.as_str()
        ),
        ("CVSS 4.0", 8.7, "example")
    );
    // SSVC has no field in the v2 contract and is not carried.
    assert!(!serde_json::to_string(&out).unwrap().contains("ssvc"));
}

fn record_with(edit: impl Fn(&mut serde_json::Value)) -> Vec<u8> {
    let mut v: serde_json::Value = serde_json::from_slice(&fixture("CVE-2024-4947.json")).unwrap();
    edit(&mut v);
    zip_of(&[(
        "deltaCves/CVE-2024-4947.json",
        &serde_json::to_vec(&v).unwrap(),
    )])
}

#[test]
fn cna_cwe_ids_travel_as_a_weaknesses_sidecar_in_record_order() {
    use station_contracts::extension::Facts;
    use station_parsers::{Output, parse_outputs};
    let weaknesses = |body: &[u8]| -> Vec<Vec<String>> {
        let receipt = common::receipt_for("cve", "cve_release", "vulnerability identity", body);
        parse_outputs(body, &receipt, &Limits::default())
            .unwrap()
            .into_iter()
            .filter_map(|o| match o {
                Output::Extension(e) => match e.facts {
                    Facts::Weaknesses { cwes } => Some(cwes),
                    _ => None,
                },
                Output::Observation(_) | Output::NetworkCountries(_) => None,
            })
            .collect()
    };
    let body = record_with(|v| {
        v["containers"]["cna"]["problemTypes"] = serde_json::json!([
            {"descriptions": [
                {"lang": "en", "type": "CWE", "cweId": "CWE-843", "description": "Type Confusion"},
                {"lang": "en", "description": "free text, no id"}
            ]},
            {"descriptions": [
                {"lang": "en", "type": "CWE", "cweId": "NVD-CWE-Other", "description": "Other"},
                {"lang": "en", "type": "CWE", "cweId": "CWE-787", "description": "OOB write"},
                {"lang": "en", "type": "CWE", "cweId": "CWE-843", "description": "again"}
            ]}
        ]);
    });
    assert_eq!(
        weaknesses(&body),
        [vec!["CWE-843".to_string(), "CWE-787".into()]]
    );
    // The fixture's problem type names no CWE id: no sidecar at all.
    assert_eq!(weaknesses(&record_with(|_| {})), Vec::<Vec<String>>::new());
}

#[test]
fn scores_outside_the_record_rules_are_absent_not_guessed() {
    // A score from a container that is not CISA's is ignored.
    let out = parse(&record_with(|v| {
        v["containers"]["adp"][0]["providerMetadata"]["shortName"] = "SOMEONE".into();
    }))
    .unwrap();
    assert_eq!(vuln(&out[0]).severity, []);
    // Out-of-range or malformed scores are dropped.
    let out = parse(&record_with(|v| {
        v["containers"]["adp"][0]["metrics"][0]["cvssV3_1"]["baseScore"] = 11.0.into();
    }))
    .unwrap();
    assert_eq!(vuln(&out[0]).severity, []);
    let out = parse(&record_with(|v| {
        v["containers"]["adp"][0]["metrics"][0]["cvssV3_1"]["vectorString"] = "<script>".into();
    }))
    .unwrap();
    assert_eq!(vuln(&out[0]).severity, []);
}

#[test]
fn malformed_archives_and_records_are_rejected_whole() {
    assert_eq!(code(parse(b"this is not a zip")), "archive");
    assert_eq!(code(parse(b"")), "archive");
    assert_eq!(code(parse(&[0u8; 4096])), "archive");
    let good = delta();
    assert_eq!(code(parse(&good[..good.len() / 2])), "archive"); // truncated

    // One bad record poisons the whole archive: nothing is emitted.
    let bad_json = zip_of(&[
        (
            "deltaCves/CVE-2024-4947.json",
            &fixture("CVE-2024-4947.json"),
        ),
        ("deltaCves/CVE-2026-20001.json", b"{\"dataType\":"),
    ]);
    assert_eq!(code(parse(&bad_json)), "malformed");
    let wrong_id = zip_of(&[(
        "deltaCves/CVE-2026-99999.json",
        &fixture("CVE-2024-4947.json"),
    )]);
    assert_eq!(code(parse(&wrong_id)), "malformed");
    let not_record = zip_of(&[(
        "deltaCves/CVE-2026-99999.json",
        b"{\"dataType\":\"SOMETHING\"}",
    )]);
    assert_eq!(code(parse(&not_record)), "malformed");
    assert_eq!(
        code(parse(&record_with(|v| v["containers"]["cna"]["affected"]
            [0]["vendor"] =
            "a\u{0}b".into()))),
        "nul_byte"
    );
}

#[test]
fn traversal_links_duplicates_and_foreign_files_are_rejected() {
    let rec = fixture("CVE-2024-4947.json");
    for name in [
        "../CVE-2024-4947.json",
        "deltaCves/../../CVE-2024-4947.json",
        "/abs/CVE-2024-4947.json",
        "deltaCves\\CVE-2024-4947.json",
        "C:/x/CVE-2024-4947.json",
        "deltaCves//CVE-2024-4947.json",
        "./CVE-2024-4947.json",
    ] {
        let result = parse(&zip_raw_name(name, &rec));
        assert_eq!(
            result.as_ref().map(std::vec::Vec::len).map_err(|e| e.code),
            Err("archive"),
            "{name}"
        );
    }
    // A nested zip needs the scratch file only `parse_file` provides (see
    // tests/cve_baseline.rs); anything that is not a CVE record is refused.
    for name in [
        "cves.zip",
        "deltaCves/readme.txt",
        "deltaCves/CVE-2024-4947.json.exe",
        "deltaCves/cve-2024-4947.json",
    ] {
        assert_eq!(code(parse(&zip_of(&[(name, &rec)]))), "archive", "{name}");
    }
    // Same CVE under two directories.
    let twice = zip_of(&[
        ("a/CVE-2024-4947.json", &rec),
        ("b/CVE-2024-4947.json", &rec),
    ]);
    assert_eq!(code(parse(&twice)), "duplicate_id");

    // A symbolic link entry.
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    w.add_symlink(
        "deltaCves/CVE-2024-4947.json",
        "/etc/passwd",
        SimpleFileOptions::default(),
    )
    .unwrap();
    assert_eq!(code(parse(&w.finish().unwrap().into_inner())), "archive");

    // The same path twice: patch the second name in a two-entry archive.
    let mut dup = zip_of(&[
        ("deltaCves/CVE-2024-4947.json", &rec),
        ("deltaCves/CVE-2024-4948.json", &rec),
    ]);
    let needle = b"deltaCves/CVE-2024-4948.json";
    let mut patched = 0;
    for i in 0..dup.len() - needle.len() {
        if &dup[i..i + needle.len()] == needle {
            dup[i + needle.len() - 6] = b'7';
            patched += 1;
        }
    }
    assert_eq!(patched, 2); // local header and central directory
    assert_eq!(code(parse(&dup)), "archive");
}

#[test]
fn extraction_and_entry_count_are_bounded() {
    let limits = Limits {
        archive_max_entries: 3,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("cve_release", "", &delta(), &limits)),
        "too_many_records"
    );

    // A highly compressible record far larger than the per-entry cap.
    let big = format!(
        "{{\"dataType\":\"CVE_RECORD\",\"pad\":\"{}\"}}",
        "A".repeat(4 * 1024 * 1024)
    );
    let bomb = zip_of(&[("deltaCves/CVE-2026-20001.json", big.as_bytes())]);
    assert!(bomb.len() < 64 * 1024);
    let limits = Limits {
        archive_entry_max_bytes: 1024 * 1024,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("cve_release", "", &bomb, &limits)),
        "too_large"
    );

    // Total extraction across entries is capped too.
    let limits = Limits {
        bulk_expanded_max_bytes: 3000,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("cve_release", "", &delta(), &limits)),
        "too_large"
    );

    // A declared size that lies is caught while streaming.
    let mut liar = zip_of(&[("deltaCves/CVE-2026-20001.json", big.as_bytes())]);
    let declared = (u32::try_from(big.len()).unwrap()).to_le_bytes();
    let mut patched = 0;
    for i in 0..liar.len() - 4 {
        if liar[i..i + 4] == declared {
            liar[i..i + 4].copy_from_slice(&100u32.to_le_bytes());
            patched += 1;
        }
    }
    assert!(patched >= 1);
    let limits = Limits {
        archive_entry_max_bytes: 1024 * 1024,
        ..Limits::default()
    };
    let err = run_with("cve_release", "", &liar, &limits).unwrap_err();
    assert!(
        matches!(err.code, "too_large" | "archive" | "malformed"),
        "{err}"
    );
}
