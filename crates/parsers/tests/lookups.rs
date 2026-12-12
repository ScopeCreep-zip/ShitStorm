//! Records the broker asks for by id: NIST NVD (`nvd`) and OSV (`osv`),
//! from their live responses of 11 December 2026.

pub mod common;

use common::{code, fixture, fixture_text, run};
use station_contracts::observation::{Observation, Payload, RecordState, Vulnerability};

fn record(o: &Observation) -> &Vulnerability {
    match &o.payload {
        Payload::Vulnerability(v) => v,
        _ => panic!("kind"),
    }
}

#[test]
fn nvd_keeps_only_its_own_scores() {
    let out = run(
        "nvd",
        "severity enrichment",
        &fixture("nvd_CVE-2025-3248.json"),
    )
    .unwrap();
    assert_eq!(out.len(), 1);
    let v = record(&out[0]);
    assert_eq!(v.id, "CVE-2025-3248");
    assert_eq!(v.state, RecordState::Published);
    // VulnCheck's relayed 3.1 score is left out; NVD's own stays.
    assert_eq!(v.severity.len(), 1);
    assert_eq!(v.severity[0].assessor, "NIST NVD");
    assert_eq!(v.severity[0].system, "CVSS 3.1");
    assert!((v.severity[0].score - 9.8).abs() < f64::EPSILON);
    // Relayed text is never carried.
    assert_eq!(v.description, None);
    assert_eq!(v.affected, []);
    assert_eq!(v.references, [] as [String; 0]);
    assert_eq!(out[0].record_id, "CVE-2025-3248");
}

#[test]
fn a_record_nvd_has_not_scored_has_no_severity() {
    // F5's own scores only, relayed by NVD while it analyses the record.
    let out = run(
        "nvd",
        "severity enrichment",
        &fixture("nvd_CVE-2026-144435.json"),
    )
    .unwrap();
    assert_eq!(record(&out[0]).severity, []);
}

#[test]
fn an_id_nvd_does_not_hold_is_an_empty_document() {
    assert_eq!(
        run("nvd", "severity enrichment", &fixture("nvd_empty.json")).unwrap(),
        []
    );
}

#[test]
fn nvd_bodies_out_of_contract_are_refused() {
    let text = fixture_text("nvd_CVE-2025-3248.json");
    for (from, to) in [
        ("\"format\":\"NVD_CVE\"", "\"format\":\"OTHER\""),
        ("\"id\":\"CVE-2025-3248\"", "\"id\":\"../CVE\""),
        ("\"baseScore\":9.8", "\"baseScore\":98"),
    ] {
        let body = text.replace(from, to);
        assert_ne!(body, text, "{from} is in the fixture");
        assert!(
            run("nvd", "severity enrichment", body.as_bytes()).is_err(),
            "{from}"
        );
    }
    assert_eq!(code(run("nvd", "severity enrichment", b"[]")), "malformed");
}

#[test]
fn osv_carries_packages_fixes_and_cve_aliases() {
    let out = run(
        "osv",
        "affected packages",
        &fixture("osv_GHSA-rvqx-wpfh-mfx7.json"),
    )
    .unwrap();
    let v = record(&out[0]);
    assert_eq!(v.id, "GHSA-rvqx-wpfh-mfx7");
    // PYSEC ids are not CVE ids.
    assert_eq!(v.aliases, ["CVE-2025-3248"]);
    let packages: Vec<(Option<&str>, &str, Option<&str>)> = v
        .affected
        .iter()
        .map(|a| {
            (
                a.ecosystem.as_deref(),
                a.product.as_str(),
                a.fixed_version.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        packages,
        [
            (Some("PyPI"), "langflow", Some("1.3.0")),
            (Some("PyPI"), "langflow-base", Some("0.3.0"))
        ]
    );
    // Vectors without scores: no severity.
    assert_eq!(v.severity, []);
    assert_eq!(out[0].observed_at.as_deref(), Some("2026-10-27T17:00:04Z"));
}

#[test]
fn an_osv_cve_record_without_packages_keeps_its_summary_and_no_guessed_package() {
    let out = run(
        "osv",
        "affected packages",
        &fixture("osv_CVE-2025-3248.json"),
    )
    .unwrap();
    let v = record(&out[0]);
    assert_eq!(v.id, "CVE-2025-3248");
    // A git range names a commit, not a package or a version.
    assert_eq!(v.affected, []);
    assert_eq!(
        v.description.as_deref(),
        Some("Langflow < 1.3.0 Unauthenticated RCE via /api/v1/validate/code")
    );
    assert_eq!(
        v.aliases,
        [] as [String; 0],
        "its aliases are GHSA and PYSEC ids"
    );
}

#[test]
fn an_osv_record_names_its_aliases_in_other_databases_beside_it() {
    use station_contracts::extension::Facts;
    use station_parsers::{Limits, Output, parse_outputs};

    let body = fixture("osv_CVE-2025-3248.json");
    let receipt = common::receipt_for("osv", "osv", "affected packages", &body);
    let out = parse_outputs(&body, &receipt, &Limits::default()).unwrap();
    let [Output::Observation(o), Output::Extension(e)] = out.as_slice() else {
        panic!("one record and one sidecar: {out:?}");
    };
    assert_eq!(
        (e.record_id.as_str(), e.digest.as_str()),
        (o.record_id.as_str(), o.digest.as_str())
    );
    // The CVE-keyed record names no package; these records do.
    assert_eq!(
        e.facts,
        Facts::DatabaseAliases {
            ids: vec![
                "GHSA-rvqx-wpfh-mfx7".into(),
                "PYSEC-2025-36".into(),
                "PYSEC-2026-380".into()
            ]
        }
    );

    // The GHSA record lists the CVE among its aliases: the CVE joins, only
    // the PYSEC ids travel as database aliases.
    let body = fixture("osv_GHSA-rvqx-wpfh-mfx7.json");
    let out = parse_outputs(&body, &receipt, &Limits::default()).unwrap();
    let ids: Vec<&Facts> = out
        .iter()
        .filter_map(|x| match x {
            Output::Extension(e) => Some(&e.facts),
            _ => None,
        })
        .collect();
    assert_eq!(
        ids,
        [&Facts::DatabaseAliases {
            ids: vec!["PYSEC-2025-36".into(), "PYSEC-2026-380".into()]
        }]
    );
}

#[test]
fn osv_bodies_out_of_contract_are_refused() {
    let text = fixture_text("osv_GHSA-rvqx-wpfh-mfx7.json");
    let bad_id = text.replacen("\"id\":\"GHSA-rvqx-wpfh-mfx7\"", "\"id\":\"<script>\"", 1);
    assert_ne!(bad_id, text);
    assert!(run("osv", "affected packages", bad_id.as_bytes()).is_err());
    let no_modified = text.replacen("\"modified\":", "\"changed\":", 1);
    assert!(run("osv", "affected packages", no_modified.as_bytes()).is_err());
}
