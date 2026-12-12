//! FIRST publishes one EPSS file a day, at about 12:00 UTC, behind a
//! redirect to the dated file. The shipped poll interval must bring that
//! file into the spool soon after it appears, whenever the broker started.

pub mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;
use station_acquisition::broker::Outcome;
use station_acquisition::config::Registry;
use station_acquisition::timeutil;
use support::*;

/// The longest a new daily file may wait before the broker spools it.
const MAX_LAG: time::Duration = time::Duration::hours(2);

fn shipped_epss() -> serde_json::Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let raw: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("intelligence/source-registry.json")).unwrap(),
    )
    .unwrap();
    // The registry must still load as a whole with this entry.
    Registry::load(&root).unwrap();
    raw["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "epss")
        .unwrap()
        .clone()
}

#[test]
fn todays_epss_file_is_spooled_within_two_hours_of_publication() {
    let shipped = shipped_epss();
    let pki = Pki::generate();
    let published = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&published);
    let server = Server::start(&pki, move |r| {
        let day = if flag.load(Ordering::SeqCst) {
            "2026-12-10"
        } else {
            "2026-12-09"
        };
        let etag = format!("\"{day}\"");
        match r.path() {
            "/epss_scores-current.csv.gz" => {
                Reply::redirect(302, &format!("epss_scores-{day}.csv.gz"))
            }
            p if p.ends_with(&format!("{day}.csv.gz")) => {
                if r.header("if-none-match") == Some(etag.as_str()) {
                    Reply::status(304)
                } else {
                    Reply::new(200, "application/gzip", day.as_bytes()).header("ETag", &etag)
                }
            }
            _ => Reply::status(404),
        }
    });
    let src = with(
        source("epss", &server, "/epss_scores-current.csv.gz"),
        &json!({
            "adapter": shipped["adapter"],
            "poll_minutes": shipped["poll_minutes"],
            "accept": shipped["accept"],
            "allowed_redirect_origins": [server.origin],
        }),
    );
    let state = TempDir::new("epss-cadence");
    let broker = broker(&pki, &state, &[src]);

    // The pod booted at 04:42 UTC, as on 2026-12-10.
    let boot = timeutil::parse_rfc3339("2026-12-10T04:42:00Z").unwrap();
    let publication = timeutil::parse_rfc3339("2026-12-10T12:00:21Z").unwrap();
    let mut now = boot;
    let mut todays = None;
    while now <= publication + MAX_LAG && todays.is_none() {
        published.store(now >= publication, Ordering::SeqCst);
        for report in broker.run_cycle(now, None) {
            if let Outcome::Fetched { receipt_id, .. } = report.outcome {
                ack(&state, "epss", &receipt_id, true);
                if now >= publication {
                    todays = Some(now);
                }
            }
        }
        now += time::Duration::minutes(5);
    }
    let spooled_at = todays.unwrap_or_else(|| {
        panic!(
            "the 2026-12-10 file was not fetched by {}: poll_minutes {} leaves the aired score a day old",
            publication + MAX_LAG,
            shipped["poll_minutes"]
        )
    });
    assert!(spooled_at - publication <= MAX_LAG);
    // Between publications the polls cost a conditional request, not a
    // download: after the first body, every request for the same file
    // carries its validator.
    let unchanged: Vec<_> = server
        .requests()
        .into_iter()
        .filter(|r| r.path().ends_with("2026-12-09.csv.gz"))
        .skip(1)
        .collect();
    assert!(!unchanged.is_empty());
    assert!(
        unchanged
            .iter()
            .all(|r| r.header("if-none-match") == Some("\"2026-12-09\"")),
        "polls between publications must be conditional"
    );
}
