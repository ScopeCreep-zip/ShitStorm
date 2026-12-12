//! Conditional-request validators, check records and the Statuspage
//! incidents endpoint, against a local TLS server.

pub mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use station_acquisition::broker::Outcome;
use station_acquisition::pending::{self, Verdict};
use station_acquisition::timeutil;
use station_contracts::observation::{CheckOutcome, ReceiptRecord};
use support::*;
use time::OffsetDateTime;

fn t0() -> OffsetDateTime {
    timeutil::parse_rfc3339("2026-12-09T12:00:00Z").unwrap()
}

fn minutes(n: i64) -> time::Duration {
    time::Duration::minutes(n)
}

fn only(reports: Vec<station_acquisition::broker::SourceReport>) -> Outcome {
    assert_eq!(reports.len(), 1, "{reports:?}");
    reports.into_iter().next().unwrap().outcome
}

fn checks(state: &TempDir, source_id: &str) -> Vec<ReceiptRecord> {
    spooled(state, source_id)
        .iter()
        .filter(|f| f.ends_with(".check.json"))
        .map(|f| serde_json::from_slice(&std::fs::read(state.0.join(f)).unwrap()).unwrap())
        .collect()
}

fn conditional_server(pki: &Pki) -> Server {
    Server::start(pki, |r| {
        if r.header("if-none-match") == Some("\"abc\"")
            && r.header("if-modified-since") == Some("Wed, 09 Dec 2026 10:00:00 GMT")
        {
            Reply::status(304)
        } else {
            Reply::json("{\"page\":{\"name\":\"Example\"},\"incidents\":[]}")
                .header("ETag", "\"abc\"")
                .header("Last-Modified", "Wed, 09 Dec 2026 10:00:00 GMT")
        }
    })
}

#[test]
fn validators_are_sent_only_after_the_parser_accepts_the_body() {
    let pki = Pki::generate();
    let server = conditional_server(&pki);
    let state = TempDir::new("pending");
    let broker = broker(&pki, &state, &[source("kev", &server, "/kev.json")]);

    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    let first = broker.cursor("kev");
    let receipt_id = first.last_receipt_id.clone().unwrap();
    assert_eq!(
        (first.etag.as_ref(), first.last_sha256.as_ref()),
        (None, None)
    );

    // No verdict yet: the request is unconditional, and the identical body
    // is not spooled again but recorded as a check.
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(31), None)),
        Outcome::Unchanged
    );
    assert_eq!(server.requests()[1].header("if-none-match"), None);
    let recorded = checks(&state, "kev");
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].outcome, CheckOutcome::Unchanged);
    assert_eq!(recorded[0].retrieved_at.len(), 20);
    assert_eq!(recorded[0].parser_version, None);

    // Accepted: the held validators become the cursor's.
    ack(&state, "kev", &receipt_id, true);
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(62), None)),
        Outcome::NotModified
    );
    assert_eq!(
        server.requests()[2].header("if-none-match"),
        Some("\"abc\"")
    );
    let second = broker.cursor("kev");
    assert_eq!(second.pending, None);
    assert_eq!(second.etag.as_deref(), Some("\"abc\""));
    assert_eq!(
        second.last_checked_at.as_deref(),
        Some("2026-12-09T13:02:00Z")
    );
    // Evidence-bearing fields do not move on a 304.
    assert_eq!(second.last_success_at, first.last_success_at);
    assert_eq!(second.last_receipt_id, first.last_receipt_id);
    let recorded = checks(&state, "kev");
    assert_eq!(recorded.len(), 2);
    assert!(
        recorded
            .iter()
            .any(|c| c.outcome == CheckOutcome::NotModified
                && c.http_status == 304
                && c.sha256.is_none())
    );

    // Cursors survive a restart: a new broker still sends the validators.
    drop(broker);
    let reopened = support::broker(&pki, &state, &[source("kev", &server, "/kev.json")]);
    assert_eq!(
        only(reopened.run_cycle(t0() + minutes(93), None)),
        Outcome::NotModified
    );
    assert_eq!(
        server.requests()[3].header("if-none-match"),
        Some("\"abc\"")
    );
}

#[test]
fn a_rejected_body_clears_the_validators_so_it_is_fetched_again() {
    let pki = Pki::generate();
    let server = conditional_server(&pki);
    let state = TempDir::new("rejected");
    let broker = broker(&pki, &state, &[source("feed", &server, "/f")]);
    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    let first = broker.cursor("feed").last_receipt_id.unwrap();
    ack(&state, "feed", &first, true);
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(31), None)),
        Outcome::NotModified
    );
    assert!(broker.cursor("feed").last_sha256.is_some());

    // A later body is rejected by the parser: nothing of it, nor the
    // earlier validators, survives.
    let mut cursor = broker.cursor("feed");
    pending::hold(
        &mut cursor,
        "feed-x",
        &"0".repeat(64),
        Some("\"x\"".into()),
        None,
    );
    ack(&state, "feed", "feed-x", false);
    assert_eq!(
        pending::settle(&state.0, "feed", &mut cursor),
        Verdict::Rejected
    );
    assert_eq!(
        (
            cursor.etag,
            cursor.last_modified,
            cursor.last_sha256,
            cursor.pending
        ),
        (None, None, None, None)
    );

    // Without a verdict the hold stays.
    let mut cursor = broker.cursor("feed");
    pending::hold(&mut cursor, "feed-y", &"1".repeat(64), None, None);
    assert_eq!(
        pending::settle(&state.0, "feed", &mut cursor),
        Verdict::Waiting
    );
    assert!(cursor.pending.is_some());
}

#[test]
fn a_real_parser_rejection_makes_the_next_poll_unconditional() {
    let pki = Pki::generate();
    let n = Arc::new(AtomicUsize::new(0));
    let server = {
        let n = n.clone();
        Server::start(&pki, move |r| {
            n.fetch_add(1, Ordering::SeqCst);
            if r.header("if-none-match").is_some() {
                Reply::status(304)
            } else {
                // Not a Statuspage document: the parser rejects it.
                Reply::json("{\"incidents\":\"no\"}").header("ETag", "\"bad\"")
            }
        })
    };
    let state = TempDir::new("real-reject");
    let broker = broker(&pki, &state, &[source("status", &server, "/s")]);
    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    let summary = station_parsers::spool::Spool::new(&state.0)
        .process_once(&station_parsers::Limits::default())
        .unwrap();
    assert_eq!(summary.rejected, 1);
    // The same bytes are fetched and spooled again, unconditionally.
    assert!(matches!(
        only(broker.run_cycle(t0() + minutes(31), None)),
        Outcome::Fetched { .. }
    ));
    assert_eq!(server.requests()[1].header("if-none-match"), None);
    assert_eq!(broker.cursor("status").etag, None);
}

#[test]
fn checks_reach_the_newsroom_spool_as_receipt_records() {
    let pki = Pki::generate();
    let server = conditional_server(&pki);
    let state = TempDir::new("check-e2e");
    let broker = broker(&pki, &state, &[source("status", &server, "/s")]);
    let parse = || {
        station_parsers::spool::Spool::new(&state.0)
            .process_once(&station_parsers::Limits::default())
            .unwrap()
    };
    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    assert_eq!(parse().accepted, 1);
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(31), None)),
        Outcome::NotModified
    );
    assert_eq!(parse().checks, 1);
    let records: Vec<ReceiptRecord> = state_files(&state)
        .iter()
        .filter(|f| f.starts_with("spool/observations/") && f.ends_with(".receipt.json"))
        .map(|f| serde_json::from_slice(&std::fs::read(state.0.join(f)).unwrap()).unwrap())
        .collect();
    let outcomes: Vec<CheckOutcome> = records.iter().map(|r| r.outcome).collect();
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.contains(&CheckOutcome::Fetched));
    assert!(outcomes.contains(&CheckOutcome::NotModified));
    assert!(records.iter().all(|r| r.parser_version.is_some()));
    assert_eq!(spooled(&state, "status"), Vec::<String>::new());
}

#[test]
fn a_statuspage_incidents_endpoint_is_fetched_with_its_source() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |r| {
        match r.path() {
        "/api/v2/summary.json" => Reply::json("{\"page\":{\"name\":\"Example\"},\"incidents\":[]}").header("ETag", "\"s1\""),
        _ => Reply::json("{\"page\":{\"name\":\"Example\"},\"incidents\":[{\"id\":\"x\",\"name\":\"Errors\",\"status\":\"investigating\",\"impact\":\"minor\",\"updated_at\":\"2026-12-09T11:00:00Z\"}]}")
            .header("ETag", "\"i1\""),
    }
    });
    let state = TempDir::new("incidents");
    let entry = with(
        source("status", &server, "/api/v2/summary.json"),
        &json!({"incidents_url": server.url("/api/v2/incidents.json")}),
    );
    let broker = broker(&pki, &state, &[entry]);
    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    let paths: Vec<String> = server
        .requests()
        .iter()
        .map(|r| r.path().to_string())
        .collect();
    assert_eq!(paths, ["/api/v2/summary.json", "/api/v2/incidents.json"]);
    // Both bodies are spooled under the source; each endpoint has its own cursor.
    let receipts: Vec<String> = spooled(&state, "status")
        .into_iter()
        .filter(|f| f.ends_with(".receipt.json"))
        .collect();
    assert_eq!(receipts.len(), 2);
    let incidents = broker.cursor("status#incidents");
    assert_eq!(
        incidents.pending.as_ref().and_then(|p| p.etag.as_deref()),
        Some("\"i1\"")
    );
    assert_eq!(
        broker.cursor("status").pending.unwrap().etag.as_deref(),
        Some("\"s1\"")
    );
    let summary = station_parsers::spool::Spool::new(&state.0)
        .process_once(&station_parsers::Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.observations), (2, 1));

    // An incidents_url off the source's origin is refused at load time.
    let bad = with(
        source("status", &server, "/api/v2/summary.json"),
        &json!({"incidents_url": "https://elsewhere.example/api/v2/incidents.json"}),
    );
    assert!(
        station_acquisition::config::Registry::from_json(
            &json!({"version": "t", "sources": [bad]}).to_string()
        )
        .is_err()
    );
}

#[test]
fn the_shipped_statuspage_sources_name_their_incidents_endpoint() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry = station_acquisition::config::Registry::load(&root).unwrap();
    let statuspage: Vec<_> = registry
        .sources
        .iter()
        .filter(|s| s.adapter == "statuspage")
        .collect();
    assert!(!statuspage.is_empty());
    for s in statuspage {
        let url = s.incidents_url.as_deref().unwrap_or_default();
        assert_eq!(
            url,
            s.url.replace("/summary.json", "/incidents.json"),
            "{}",
            s.id
        );
    }
}
