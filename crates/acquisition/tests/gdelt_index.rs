//! Discovery kind `gdelt_lastupdate`: GDELT's `lastupdate.txt` names the
//! newest GKG batch with its size and MD5 (docs/08 "GDELT bulk files").

pub mod support;

use std::sync::{Arc, OnceLock};

use md5::{Digest, Md5};
use serde_json::{Value, json};
use station_acquisition::broker::Outcome;
use station_acquisition::config::Registry;
use station_acquisition::spool::Receipt;
use station_acquisition::timeutil;
use station_contracts::observation::Payload;
use station_parsers::{Limits, parse_bytes};
use support::*;

const BATCH: &str = "20261211060000.gkg.csv.zip";

fn gkg_zip() -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parsers/tests/fixtures/gdelt_gkg_20261211060000.gkg.csv.zip");
    std::fs::read(path).unwrap()
}

fn md5_hex(data: &[u8]) -> String {
    station_contracts::observation::lower_hex(&Md5::digest(data))
}

/// An index for each directory: `/ok/` lists the batch truthfully, the
/// others misstate it or list it somewhere else.
fn gdelt(pki: &Pki, zip: Vec<u8>) -> Server {
    let host: Arc<OnceLock<String>> = Arc::new(OnceLock::new());
    let named = host.clone();
    let server = Server::start(pki, move |r| {
        let host = named.get().unwrap();
        let (size, md5) = (zip.len(), md5_hex(&zip));
        let line = |size: usize, md5: &str, at: &str, file: &str| {
            format!("{size} {md5} http://{at}/{file}\n")
        };
        let other = "0123456789abcdef0123456789abcdef";
        let index = |dir: &str| match dir {
            "ok" => format!(
                "{}{}{}",
                line(
                    61_573,
                    other,
                    &format!("{host}/ok"),
                    "20261211060000.export.CSV.zip"
                ),
                line(
                    73_363,
                    other,
                    &format!("{host}/ok"),
                    "20261211060000.mentions.CSV.zip"
                ),
                line(size, &md5, &format!("{host}/ok"), BATCH),
            ),
            "bad-md5" => line(size, other, &format!("{host}/bad-md5"), BATCH),
            "bad-size" => line(size + 1, &md5, &format!("{host}/bad-size"), BATCH),
            "elsewhere" => line(size, &md5, "data.example.org/bad-md5", BATCH),
            "bucket/gdelt" => line(size, &md5, "data.example.org/gdelt", BATCH),
            "pending" => line(size, &md5, &format!("{host}/pending"), BATCH),
            "no-gkg" => line(
                size,
                &md5,
                &format!("{host}/no-gkg"),
                "20261211060000.export.CSV.zip",
            ),
            _ => "not an index\n".to_string(),
        };
        if r.header("if-none-match") == Some("\"idx-1\"") {
            return Reply::status(304);
        }
        match r.path().rsplit_once('/') {
            Some((dir, "lastupdate.txt")) => {
                Reply::new(200, "text/plain", index(dir.trim_start_matches('/')))
                    .header("ETag", "\"idx-1\"")
            }
            Some((dir, BATCH)) if dir != "/pending" => {
                Reply::new(200, "application/zip", zip.clone())
            }
            _ => Reply::status(404),
        }
    });
    host.set(server.origin.trim_start_matches("https://").to_string())
        .unwrap();
    server
}

fn gkg_source(id: &str, server: &Server, dir: &str) -> Value {
    with(
        source(id, server, &format!("/{dir}/lastupdate.txt")),
        &json!({
            "adapter": "gdelt_gkg",
            "role": "media attention",
            "body_class": "bulk",
            "accept": ["application/zip"],
            "discovery": {"kind": "gdelt_lastupdate", "asset_suffix": ".gkg.csv.zip"}
        }),
    )
}

fn failure(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Failed { kind, .. } => kind,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn the_listed_batch_is_fetched_beside_the_index_and_parses() {
    let pki = Pki::generate();
    let zip = gkg_zip();
    let server = gdelt(&pki, zip.clone());
    let state = TempDir::new("gdelt-ok");
    let broker = broker(&pki, &state, &[gkg_source("gdelt_gkg", &server, "ok")]);
    let now = timeutil::now();

    let reports = broker.run_cycle(now, Some("gdelt_gkg"));
    assert!(
        matches!(reports[0].outcome, Outcome::Fetched { .. }),
        "{reports:?}"
    );
    let targets: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    assert_eq!(
        targets,
        ["/ok/lastupdate.txt".to_string(), format!("/ok/{BATCH}")]
    );

    let files = spooled(&state, "gdelt_gkg");
    let receipt_file = files.iter().find(|f| f.ends_with(".receipt.json")).unwrap();
    let receipt: Receipt =
        serde_json::from_slice(&std::fs::read(state.0.join(receipt_file)).unwrap()).unwrap();
    assert_eq!(receipt.url, server.url(&format!("/ok/{BATCH}")));
    let body = std::fs::read(
        state
            .0
            .join(format!("spool/raw/gdelt_gkg/{}.body", receipt.receipt_id)),
    )
    .unwrap();
    assert_eq!(body, zip);

    // What the broker spools, the parser turns into one media interval.
    let parsed: station_parsers::Receipt =
        serde_json::from_slice(&std::fs::read(state.0.join(receipt_file)).unwrap()).unwrap();
    let out = parse_bytes(&body, &parsed, &Limits::default()).unwrap();
    let Payload::Media(m) = &out[0].payload else {
        panic!("{:?}", out[0].payload)
    };
    assert_eq!(
        (m.matched, m.total, m.end.as_str()),
        (3, 8, "2026-12-11T06:00:00Z")
    );

    // The index's validators hold: an unchanged index is a 304, no batch.
    ack(&state, "gdelt_gkg", &receipt.receipt_id, true);
    let later = now + time::Duration::minutes(6);
    assert_eq!(
        broker.run_cycle(later, Some("gdelt_gkg"))[0].outcome,
        Outcome::NotModified
    );
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn a_batch_unlike_its_index_line_is_refused_and_not_spooled() {
    let pki = Pki::generate();
    let server = gdelt(&pki, gkg_zip());
    let state = TempDir::new("gdelt-bad");
    let sources: Vec<Value> = ["bad-md5", "bad-size", "elsewhere", "no-gkg", "garbage"]
        .iter()
        .map(|dir| gkg_source(&dir.replace('-', "_"), &server, dir))
        .collect();
    let broker = broker(&pki, &state, &sources);
    for id in ["bad_md5", "bad_size", "elsewhere", "no_gkg", "garbage"] {
        let reports = broker.run_cycle(timeutil::now(), Some(id));
        assert_eq!(failure(&reports[0].outcome), "discovery", "{id}");
        // Nothing is spooled, not even a temp body.
        assert_eq!(spooled(&state, id), Vec::<String>::new(), "{id}");
    }
    // Only the two misstated batches were requested; a file listed on
    // another host or not listed at all is never asked for.
    let batches: Vec<String> = server
        .requests()
        .iter()
        .filter(|r| r.path().ends_with(BATCH))
        .map(|r| r.target.clone())
        .collect();
    assert_eq!(
        batches,
        [format!("/bad-md5/{BATCH}"), format!("/bad-size/{BATCH}")]
    );
}

#[test]
fn a_bucket_index_listing_its_public_host_is_fetched_from_the_bucket() {
    let pki = Pki::generate();
    let server = gdelt(&pki, gkg_zip());
    let state = TempDir::new("gdelt-bucket");
    let mut entry = gkg_source("gdelt_gkg", &server, "bucket/gdelt");
    entry["discovery"]["listed_under"] = json!("data.example.org/gdelt/");
    let broker = broker(&pki, &state, &[entry]);
    let reports = broker.run_cycle(timeutil::now(), Some("gdelt_gkg"));
    assert!(
        matches!(reports[0].outcome, Outcome::Fetched { .. }),
        "{:?}",
        reports[0].outcome
    );
    // The file comes from beside the index, never from the listed host.
    assert!(
        server
            .requests()
            .iter()
            .any(|r| r.path() == format!("/bucket/gdelt/{BATCH}"))
    );
}

#[test]
fn a_listed_batch_not_served_yet_is_pending_not_a_failure() {
    let pki = Pki::generate();
    let server = gdelt(&pki, gkg_zip());
    let state = TempDir::new("gdelt-pending");
    let broker = broker(&pki, &state, &[gkg_source("gdelt_gkg", &server, "pending")]);
    let now = timeutil::now();
    assert_eq!(
        broker.run_cycle(now, Some("gdelt_gkg"))[0].outcome,
        Outcome::AssetPending
    );
    let cursor = broker.cursor("gdelt_gkg");
    assert_eq!(cursor.consecutive_failures, 0);
    assert_eq!(cursor.backoff_until, None);
    assert_eq!(cursor.last_checked_at, None);
    assert!(
        !state.0.join("spool/raw/gdelt_gkg").exists()
            || std::fs::read_dir(state.0.join("spool/raw/gdelt_gkg"))
                .unwrap()
                .next()
                .is_none()
    );
}

#[test]
fn a_gdelt_discovery_names_only_its_suffix() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::status(404));
    let parse = |discovery: Value| {
        let src = with(
            source("g", &server, "/gdeltv2/lastupdate.txt"),
            &json!({"discovery": discovery}),
        );
        Registry::from_json(&json!({"version": "t", "sources": [src]}).to_string())
    };
    assert!(parse(json!({"kind": "gdelt_lastupdate", "asset_suffix": ".gkg.csv.zip"})).is_ok());
    assert!(
        parse(
            json!({"kind": "gdelt_lastupdate", "asset_suffix": ".gkg.csv.zip", "repository": "a/b"})
        )
        .is_err()
    );
    assert!(parse(json!({"kind": "gdelt_lastupdate", "asset_suffix": "../x.zip"})).is_err());
    assert!(parse(json!({"kind": "gdelt_lastupdate"})).is_err());
    assert!(
        parse(json!({"kind": "github_release_asset", "repository": "a/b", "asset_suffix": ".zip"}))
            .is_err()
    );
}
