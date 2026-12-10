//! Emitted observations against the design package: every record validates
//! with the v0.21 observation JSON Schema, and the acquisition fixtures
//! reproduce the expected observations of `fixtures/expected/offline-rundown.json`.

pub mod common;

use std::path::PathBuf;

use common::{fixture, receipt_for};
use serde_json::Value;
use station_contracts::observation::Observation;
use station_parsers::adapters::cve_release;
use station_parsers::{Limits, Receipt};

const RECEIVED_AT: &str = "2026-12-09T03:00:00Z";

fn design(path: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../design/PacketWeather-v0.21")
        .join(path);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

struct Schema {
    schemas: boon::Schemas,
    index: boon::SchemaIndex,
}

impl Schema {
    fn load() -> Self {
        let doc: Value =
            serde_json::from_slice(&design("intelligence/observation.schema.json")).unwrap();
        let mut compiler = boon::Compiler::new();
        compiler.enable_format_assertions();
        compiler
            .add_resource("observation.schema.json", doc)
            .unwrap();
        let mut schemas = boon::Schemas::new();
        let index = compiler
            .compile("observation.schema.json", &mut schemas)
            .unwrap();
        Self { schemas, index }
    }

    fn check(&self, o: &Observation) {
        let v = serde_json::to_value(o).unwrap();
        if let Err(e) = self.schemas.validate(&v, self.index) {
            panic!("{} {} fails the schema: {e:#}", o.source_id, o.record_id);
        }
    }
}

fn receipt(source: &str, adapter: &str, role: &str, body: &[u8]) -> Receipt {
    let mut r = receipt_for(source, adapter, role, body);
    r.retrieved_at = RECEIVED_AT.into();
    r
}

fn parse(source: &str, adapter: &str, role: &str, body: &[u8]) -> Vec<Observation> {
    station_parsers::parse_bytes(
        body,
        &receipt(source, adapter, role, body),
        &Limits::default(),
    )
    .unwrap()
}

/// The reference sets `revision` to the digest; the station keeps the
/// provider's revision marker (docs/08), so it is compared separately.
fn without_revision(o: &Observation) -> Value {
    let mut v = serde_json::to_value(o).unwrap();
    v.as_object_mut().unwrap().remove("revision");
    v
}

#[test]
fn acquisition_fixtures_reproduce_the_expected_observations() {
    let schema = Schema::load();
    let cve_body = design("fixtures/acquisition/cve-record.json");
    let cve = cve_release::record(
        &cve_body,
        "CVE-2099-9001",
        &receipt("cve", "cve_release", "vulnerability identity", &cve_body),
    )
    .unwrap()
    .unwrap()
    .0;
    let mut ours: Vec<Observation> = vec![cve];
    for (source, adapter, role, file) in [
        ("kev", "kev_json", "", "kev.json"),
        ("epss", "epss_csv", "probability", "epss.csv"),
        ("bleeping", "syndication", "media discovery", "rss.xml"),
        ("npm", "statuspage", "service impact", "statuspage.json"),
    ] {
        let body = design(&format!("fixtures/acquisition/{file}"));
        ours.extend(parse(source, adapter, role, &body));
    }
    assert_eq!(ours.len(), 5);

    let expected: Value =
        serde_json::from_slice(&design("fixtures/expected/offline-rundown.json")).unwrap();
    let expected = expected["observations"].as_array().unwrap();
    for o in &ours {
        schema.check(o);
        let want = expected
            .iter()
            .find(|e| {
                e["source_id"] == o.source_id.as_str() && e["record_id"] == o.record_id.as_str()
            })
            .unwrap_or_else(|| panic!("no expected observation for {}", o.source_id));
        let mut want = want.clone();
        want.as_object_mut().unwrap().remove("revision");
        assert_eq!(without_revision(o), want, "{}", o.source_id);
        assert_eq!(o.digest, want["digest"], "content id of {}", o.source_id);
    }
}

#[test]
fn every_parser_fixture_validates_against_the_schema() {
    let schema = Schema::load();
    let mut seen = 0;
    for (adapter, role, file) in [
        ("kev_json", "", "kev.json"),
        ("syndication", "advisory discovery", "advisories.rss.xml"),
        ("syndication", "media discovery", "advisories.rss.xml"),
        ("syndication", "advisory discovery", "vulnotes.atom.xml"),
        ("syndication", "advisory discovery", "alerts.rdf.xml"),
        ("statuspage", "service impact", "statuspage_summary.json"),
        ("statuspage", "service impact", "statuspage_incidents.json"),
        ("gcp_incidents", "service impact", "gcp_incidents.json"),
        ("status_feed", "service impact", "status_feed_okta.atom.xml"),
        (
            "status_feed",
            "service impact",
            "status_feed_fastly.rss.xml",
        ),
        (
            "github_advisory",
            "affected packages",
            "github_advisories.json",
        ),
        ("radar_outages", "aggregate telemetry", "radar_outages.json"),
        ("ioda", "connectivity impact", "ioda_summary.json"),
        ("gdelt", "media attention", "gdelt_timelinevolraw.json"),
        ("epss_csv", "probability", "epss.csv"),
    ] {
        let out = common::run(adapter, role, &fixture(file)).unwrap();
        assert!(!out.is_empty(), "{file}");
        for o in &out {
            schema.check(o);
        }
        seen += out.len();
    }
    for id in ["CVE-2024-4947", "CVE-2026-20001", "CVE-2026-20002"] {
        let body = fixture(&format!("{id}.json"));
        let o = cve_release::record(
            &body,
            id,
            &receipt("cve", "cve_release", "vulnerability identity", &body),
        )
        .unwrap()
        .unwrap()
        .0;
        schema.check(&o);
        seen += 1;
    }
    assert!(seen > 30, "{seen}");
}
