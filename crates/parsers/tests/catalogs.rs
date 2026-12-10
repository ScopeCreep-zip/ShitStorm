//! KEV catalog and EPSS scores: whole file or nothing.

pub mod common;

use std::fmt::Write as _;
use std::io::Write;

use common::{code, fixture, fixture_text, run, run_with};
use serde_json::{Value, json};
use station_contracts::observation::{Payload, RansomwareUse};
use station_parsers::Limits;

fn kev_value() -> Value {
    serde_json::from_slice(&fixture("kev.json")).unwrap()
}

fn kev_bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

#[test]
fn kev_happy_path() {
    let out = run("kev_json", "exploitation evidence", &fixture("kev.json")).unwrap();
    assert_eq!(out.len(), 3);
    let first = &out[0];
    assert_eq!(first.record_id, "CVE-2026-142748");
    assert_eq!(first.revision, "2026.12.09");
    assert_eq!(first.published_at.as_deref(), Some("2026-12-09T17:20:06Z"));
    assert_eq!(first.effective_date.as_deref(), Some("2026-12-09"));
    // The catalog date is not an event time.
    assert_eq!(first.event_at, None);
    assert_eq!(first.observed_at, None);
    let Payload::Kev(k) = &first.payload else {
        panic!("kind")
    };
    assert_eq!(k.vendor, "Example Vendor");
    assert_eq!(k.catalog_version, "2026.12.09");
    assert_eq!(k.due_date.as_deref(), Some("2026-12-12"));
    assert!(k.required_action.contains("BOD 26-04"));

    let ransomware: Vec<RansomwareUse> = out
        .iter()
        .map(|o| match &o.payload {
            Payload::Kev(k) => k.ransomware_use,
            _ => panic!("kind"),
        })
        .collect();
    assert_eq!(
        ransomware,
        vec![
            RansomwareUse::Unknown,
            RansomwareUse::Known,
            RansomwareUse::Known
        ]
    );
}

#[test]
fn kev_ransomware_flag_is_known_only_for_known() {
    for (value, expected) in [
        ("Known", RansomwareUse::Known),
        ("Unknown", RansomwareUse::Unknown),
        ("known", RansomwareUse::Unknown),
        ("Yes", RansomwareUse::Unknown),
        ("", RansomwareUse::Unknown),
    ] {
        let mut v = kev_value();
        v["vulnerabilities"][0]["knownRansomwareCampaignUse"] = json!(value);
        let out = run("kev_json", "", &kev_bytes(&v)).unwrap();
        let Payload::Kev(k) = &out[0].payload else {
            panic!("kind")
        };
        assert_eq!(k.ransomware_use, expected, "{value:?}");
    }
    let mut v = kev_value();
    v["vulnerabilities"][0]
        .as_object_mut()
        .unwrap()
        .remove("knownRansomwareCampaignUse");
    let out = run("kev_json", "", &kev_bytes(&v)).unwrap();
    let Payload::Kev(k) = &out[0].payload else {
        panic!("kind")
    };
    assert_eq!(k.ransomware_use, RansomwareUse::Unknown);
}

#[test]
fn kev_malformed_input_is_rejected() {
    assert_eq!(
        code(run("kev_json", "", b"{\"catalogVersion\": ")),
        "malformed"
    );
    assert_eq!(
        code(run("kev_json", "", b"<html>blocked</html>")),
        "malformed"
    );
    assert_eq!(code(run("kev_json", "", &[0xff, 0xfe, 0x00])), "malformed");
    let mut v = kev_value();
    v.as_object_mut().unwrap().remove("count");
    assert_eq!(code(run("kev_json", "", &kev_bytes(&v))), "malformed");
}

#[test]
fn kev_count_mismatch_rejects_the_whole_catalog() {
    let mut v = kev_value();
    v["count"] = json!(4);
    assert_eq!(code(run("kev_json", "", &kev_bytes(&v))), "malformed");
    // A truncated catalog (entries missing, count unchanged) is not accepted.
    let mut v = kev_value();
    v["vulnerabilities"].as_array_mut().unwrap().pop();
    assert_eq!(code(run("kev_json", "", &kev_bytes(&v))), "malformed");
}

#[test]
fn kev_duplicate_and_invalid_ids_reject_the_whole_catalog() {
    let mut v = kev_value();
    v["vulnerabilities"][2]["cveID"] = json!("CVE-2024-4947");
    assert_eq!(code(run("kev_json", "", &kev_bytes(&v))), "duplicate_id");
    for bad in [
        "CVE-2026-123",
        "cve-2026-1234",
        "CVE-2026-1234; DROP",
        "CVE-20261-1234",
        "",
    ] {
        let mut v = kev_value();
        v["vulnerabilities"][1]["cveID"] = json!(bad);
        assert_eq!(
            code(run("kev_json", "", &kev_bytes(&v))),
            "invalid_field",
            "{bad:?}"
        );
    }
    for (field, bad) in [
        ("dateAdded", "2026-02-30"),
        ("dateAdded", "09/12/2026"),
        ("dueDate", "soon"),
    ] {
        let mut v = kev_value();
        v["vulnerabilities"][1][field] = json!(bad);
        assert_eq!(
            code(run("kev_json", "", &kev_bytes(&v))),
            "invalid_field",
            "{field}"
        );
    }
}

#[test]
fn kev_too_many_records() {
    let limits = Limits {
        kev_max_records: 2,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("kev_json", "", &fixture("kev.json"), &limits)),
        "too_many_records"
    );
}

#[test]
fn kev_hostile_strings_are_neutralised() {
    let mut v = kev_value();
    v["vulnerabilities"][0]["vendorProject"] = json!("Evil\u{202e}dne\u{2066}V\u{1b}[2J\r\nCorp");
    v["vulnerabilities"][0]["product"] = json!("<script>alert(1)</script>");
    v["vulnerabilities"][0]["vulnerabilityName"] = json!("N".repeat(5000));
    v["vulnerabilities"][0]["requiredAction"] = json!("é".repeat(5000));
    let out = run("kev_json", "", &kev_bytes(&v)).unwrap();
    let Payload::Kev(k) = &out[0].payload else {
        panic!("kind")
    };
    assert_eq!(k.vendor, "EvildneV[2J Corp");
    // JSON sources carry text, not markup: kept verbatim as inert data.
    assert_eq!(k.product, "<script>alert(1)</script>");
    assert_eq!(k.name.len(), 300);
    assert!(k.required_action.len() <= 1000 && k.required_action.chars().all(|c| c == 'é'));

    let mut v = kev_value();
    v["vulnerabilities"][0]["product"] = json!("nul\u{0}byte");
    assert_eq!(code(run("kev_json", "", &kev_bytes(&v))), "nul_byte");
}

#[test]
fn kev_digest_tracks_catalog_version_and_content() {
    let a = run("kev_json", "", &fixture("kev.json")).unwrap();
    let mut v = kev_value();
    v["catalogVersion"] = json!("2026.12.10");
    v["vulnerabilities"][1]["dueDate"] = json!("2024-06-11");
    let b = run("kev_json", "", &kev_bytes(&v)).unwrap();
    // The catalog version is part of the v2 record, so a new catalog is new
    // content even for an unchanged entry.
    assert_ne!(a[0].digest, b[0].digest);
    assert_ne!(a[0].revision, b[0].revision);
    let mut same = kev_value();
    same["vulnerabilities"][1]["dueDate"] = json!("2024-06-11");
    let c = run("kev_json", "", &kev_bytes(&same)).unwrap();
    assert_eq!(a[0].digest, c[0].digest);
    assert_ne!(a[1].digest, c[1].digest);
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}

fn epss(
    text: &str,
) -> Result<Vec<station_contracts::observation::Observation>, station_parsers::ParseError> {
    run("epss_csv", "probability", &gzip(text.as_bytes()))
}

#[test]
fn epss_happy_path() {
    let out = epss(&fixture_text("epss.csv")).unwrap();
    assert_eq!(out.len(), 5);
    let o = &out[1];
    assert_eq!(o.record_id, "CVE-2021-44228:2026-12-09");
    assert_eq!(o.revision, "2026-12-09/v2026.06.15");
    assert_eq!(o.effective_date.as_deref(), Some("2026-12-09"));
    assert_eq!(o.published_at.as_deref(), Some("2026-12-09T12:00:20Z"));
    let Payload::Epss(e) = &o.payload else {
        panic!("kind")
    };
    assert_eq!(e.probability.to_bits(), 0.94358f64.to_bits());
    assert_eq!(e.percentile.to_bits(), 0.99957f64.to_bits());
    assert_eq!(e.score_date, "2026-12-09");
    assert_eq!(e.model_version, "v2026.06.15");
    let Payload::Epss(edge) = &out[3].payload else {
        panic!("kind")
    };
    assert_eq!((edge.probability, edge.percentile), (1.0, 1.0));
}

#[test]
fn epss_malformed_input_is_rejected() {
    assert_eq!(
        code(run(
            "epss_csv",
            "",
            b"cve,epss,percentile\nCVE-2021-44228,0.5,0.5\n"
        )),
        "malformed"
    ); // neither gzip nor headed CSV
    assert_eq!(
        code(run("epss_csv", "", b"PK\x03\x04 a zip, not gzip")),
        "malformed"
    );
    // Already-decoded CSV (server used Content-Encoding) parses identically.
    let plain = run("epss_csv", "", fixture_text("epss.csv").as_bytes()).unwrap();
    assert_eq!(plain, epss(&fixture_text("epss.csv")).unwrap());
    assert_eq!(code(run("epss_csv", "", &gzip(b"")[..8])), "malformed"); // truncated gzip
    assert_eq!(code(epss("")), "malformed");
    assert_eq!(
        code(epss("cve,epss,percentile\nCVE-2021-44228,0.5,0.5\n")),
        "malformed"
    ); // no header line
    assert_eq!(
        code(epss(
            "#model_version:v1,score_date:2026-12-09T12:00:20Z\ncve,score\nCVE-2021-44228,0.5\n"
        )),
        "malformed"
    );
    assert_eq!(
        code(epss(
            "#model_version:v1,score_date:2026-12-09T12:00:20Z\ncve,epss,percentile\n"
        )),
        "malformed"
    ); // no rows
    assert_eq!(
        code(epss(
            "#model_version:v1,score_date:tomorrow\ncve,epss,percentile\nCVE-2021-44228,0.5,0.5\n"
        )),
        "invalid_field"
    );
    assert_eq!(
        code(epss(
            "#model_version:v1 <b>,score_date:2026-12-09T12:00:20Z\ncve,epss,percentile\nCVE-2021-44228,0.5,0.5\n"
        )),
        "invalid_field"
    );
    let head = "#model_version:v1,score_date:2026-12-09T12:00:20Z\ncve,epss,percentile\n";
    assert_eq!(
        code(epss(&format!("{head}CVE-2021-44228,0.5\n"))),
        "malformed"
    );
    assert_eq!(
        code(epss(&format!("{head}CVE-2021-44228,0.5,0.5,0.5\n"))),
        "malformed"
    );
    assert_eq!(
        code(epss(&format!(
            "{head}CVE-2021-44228,0.5,0.5\n{}\n",
            "x".repeat(400)
        ))),
        "malformed"
    );
    assert_eq!(
        code(epss(&format!(
            "{head}CVE-2021-44228,0.5,0.5\nCVE-2021-0001,0.1\u{0},0.2\n"
        ))),
        "nul_byte"
    );
}

#[test]
fn epss_out_of_range_or_bad_rows_reject_the_whole_file() {
    let head = "#model_version:v1,score_date:2026-12-09T12:00:20Z\ncve,epss,percentile\nCVE-2021-44228,0.5,0.5\n";
    for row in [
        "CVE-2022-0001,1.01,0.5",
        "CVE-2022-0001,0.5,-0.1",
        "CVE-2022-0001,NaN,0.5",
        "CVE-2022-0001,inf,0.5",
        "CVE-2022-0001,,0.5",
        "CVE-2022-0001,0x1p-2,0.5",
        "not-a-cve,0.5,0.5",
        "=cmd|' /C calc'!A0,0.5,0.5",
    ] {
        assert_eq!(
            code(epss(&format!("{head}{row}\n"))),
            "invalid_field",
            "{row}"
        );
    }
    assert_eq!(
        code(epss(&format!("{head}CVE-2021-44228,0.6,0.6\n"))),
        "duplicate_id"
    );
}

#[test]
fn epss_record_and_expansion_caps() {
    let text = fixture_text("epss.csv");
    let limits = Limits {
        epss_max_records: 4,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("epss_csv", "", &gzip(text.as_bytes()), &limits)),
        "too_many_records"
    );

    // A small gzip that expands far beyond the cap is stopped while streaming.
    let mut bomb =
        String::from("#model_version:v1,score_date:2026-12-09T12:00:20Z\ncve,epss,percentile\n");
    for i in 0..200_000 {
        writeln!(bomb, "CVE-2026-{i:07},0.00001,0.00001").unwrap();
    }
    let compressed = gzip(bomb.as_bytes());
    assert!(compressed.len() < bomb.len() / 5);
    let limits = Limits {
        small_expanded_max_bytes: 64 * 1024,
        ..Limits::default()
    };
    assert_eq!(
        code(run_with("epss_csv", "", &compressed, &limits)),
        "too_large"
    );
}
