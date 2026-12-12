//! Network policy tests against a local TLS server. Nothing here reaches the
//! public internet.

pub mod support;

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use station_acquisition::broker::{Broker, Outcome};
use station_acquisition::client::HttpClient;
use station_acquisition::config::Registry;
use station_acquisition::spool::Receipt;
use station_acquisition::timeutil;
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

fn failure_kind(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Failed { kind, .. } => kind,
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn read_receipt(state: &TempDir, source_id: &str) -> (Receipt, Vec<u8>) {
    let files = spooled(state, source_id);
    let receipt_path = files
        .iter()
        .find(|f| f.ends_with(".receipt.json"))
        .expect("a receipt");
    let receipt: Receipt =
        serde_json::from_slice(&std::fs::read(state.0.join(receipt_path)).unwrap()).unwrap();
    let body = std::fs::read(
        state
            .0
            .join(format!("spool/raw/{source_id}/{}.body", receipt.receipt_id)),
    )
    .unwrap();
    (receipt, body)
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    station_contracts::observation::lower_hex(&sha2::Sha256::digest(data))
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(data).unwrap();
    enc.finish().unwrap()
}

#[test]
fn enabled_source_is_fetched_into_the_spool_with_a_receipt() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| {
        Reply::json("{\"incidents\":[]}").header("ETag", "\"v1\"")
    });
    let state = TempDir::new("fetch");
    let broker = broker(
        &pki,
        &state,
        &[source("status", &server, "/api/v2/summary.json?page=1")],
    );

    let outcome = only(broker.run_cycle(t0(), None));
    let Outcome::Fetched { receipt_id, bytes } = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(*bytes, 16);

    let (receipt, body) = read_receipt(&state, "status");
    assert_eq!(body, b"{\"incidents\":[]}");
    assert_eq!(&receipt.receipt_id, receipt_id);
    assert!(
        receipt.receipt_id.starts_with("status-20")
            && receipt.receipt_id.ends_with(&receipt.sha256[..16])
    );
    assert_eq!(receipt.receipt_version, 1);
    assert_eq!(
        (
            receipt.source_id.as_str(),
            receipt.adapter.as_str(),
            receipt.role.as_str()
        ),
        ("status", "statuspage", "service impact")
    );
    assert_eq!(receipt.url, server.url("/api/v2/summary.json?page=1"));
    assert_eq!(receipt.http_status, 200);
    assert_eq!(receipt.content_type.as_deref(), Some("application/json"));
    assert_eq!(receipt.sha256, sha256_hex(&body));
    assert_eq!(receipt.bytes, 16);
    assert!(
        timeutil::parse_rfc3339(&receipt.retrieved_at).is_some()
            && receipt.retrieved_at.ends_with('Z')
    );

    // Exactly the pair and the cursor file; no temp files left behind.
    assert_eq!(
        state_files(&state),
        vec![
            "acquisition/broker.lock".to_string(),
            "acquisition/cursors.json".to_string(),
            format!("spool/raw/status/{receipt_id}.body"),
            format!("spool/raw/status/{receipt_id}.receipt.json"),
        ]
    );

    let request = &server.requests()[0];
    assert_eq!(request.method, "GET");
    assert_eq!(request.header("user-agent"), Some("station-broker/1.0.0"));
    assert_eq!(request.header("accept"), Some("application/json"));
    assert_eq!(request.header("authorization"), None);
    assert_eq!(request.header("if-none-match"), None);
    assert_eq!(request.header("cookie"), None);

    let cursor = broker.cursor("status");
    // The validators wait for the parser to accept the body.
    assert_eq!(cursor.etag, None);
    let held = cursor.pending.as_ref().unwrap();
    assert_eq!(held.etag.as_deref(), Some("\"v1\""));
    assert_eq!(held.receipt_id, *receipt_id);
    assert_eq!(cursor.consecutive_failures, 0);
    assert_eq!(
        cursor.last_attempt_at.as_deref(),
        Some("2026-12-09T12:00:00Z")
    );
    assert_eq!(cursor.next_poll_at.as_deref(), Some("2026-12-09T12:30:00Z")); // jitter is 0 in these budgets
    assert_eq!(cursor.last_receipt_id.as_deref(), Some(receipt_id.as_str()));
    assert!(cursor.last_success_at.is_some());
}

#[test]
fn disabled_and_blocked_sources_are_never_fetched() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let state = TempDir::new("disabled");
    let broker = broker(
        &pki,
        &state,
        &[
            with(
                source("off", &server, "/off"),
                &json!({"live_enabled": false}),
            ),
            with(
                source("noadapter", &server, "/a"),
                &json!({"adapter": "unresolved"}),
            ),
            with(source("post", &server, "/b"), &json!({"method": "POST"})),
            with(
                source("params", &server, "/c"),
                &json!({"endpoint_status": "needs_parameters"}),
            ),
            with(
                source("unconfirmed", &server, "/d"),
                &json!({"endpoint_status": "unconfirmed"}),
            ),
        ],
    );
    // A normal cycle, and each asked for by name.
    let reports = broker.run_cycle(t0(), None);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Blocked(_))),
        "{reports:?}"
    );
    assert_eq!(reports.len(), 4);
    assert_eq!(only(broker.run_cycle(t0(), Some("off"))), Outcome::Disabled);
    assert_eq!(
        only(broker.run_cycle(t0(), Some("noadapter"))),
        Outcome::Blocked("no adapter")
    );
    assert_eq!(
        only(broker.run_cycle(t0(), Some("post"))),
        Outcome::Blocked("method is not GET")
    );
    assert_eq!(
        only(broker.run_cycle(t0(), Some("params"))),
        Outcome::Blocked("endpoint needs parameters")
    );
    assert_eq!(
        only(broker.run_cycle(t0(), Some("unconfirmed"))),
        Outcome::Blocked("endpoint unconfirmed")
    );

    assert_eq!(server.hits(), 0);
    assert!(state_files(&state).iter().all(|f| !f.starts_with("spool/")));
    assert_eq!(broker.next_due(), None);
}

#[test]
fn redirects_are_followed_only_to_approved_origins() {
    let pki = Pki::generate();
    let target = Server::start(&pki, |_| Reply::json("{\"from\":\"target\"}"));
    let target_url = target.url("/final.json?sig=SECRETSIGNATURE");
    let front = {
        let target_url = target_url.clone();
        Server::start(&pki, move |r| match r.path() {
            "/cross" => Reply::redirect(302, &target_url),
            "/same" => Reply::redirect(302, "dated-file.json"),
            "/dated-file.json" => Reply::json("{\"from\":\"front\"}"),
            "/downgrade" => Reply::redirect(301, "http://localhost/plain"),
            "/nowhere" => Reply::status(302),
            "/loop" => Reply::redirect(307, "/loop"),
            "/userinfo" => Reply::redirect(302, "https://user:pw@localhost/x"),
            _ => Reply::status(404),
        })
    };
    let state = TempDir::new("redirect");
    let allow_target = json!({"allowed_redirect_origins": [target.origin]});
    let allow_self = json!({"allowed_redirect_origins": [front.origin]});
    let broker = broker(
        &pki,
        &state,
        &[
            source("denied_cross", &front, "/cross"),
            source("denied_same", &front, "/same"),
            with(source("allowed_cross", &front, "/cross"), &allow_target),
            with(source("allowed_same", &front, "/same"), &allow_self),
            with(source("downgrade", &front, "/downgrade"), &allow_self),
            with(source("nowhere", &front, "/nowhere"), &allow_self),
            with(source("looping", &front, "/loop"), &allow_self),
            with(source("userinfo", &front, "/userinfo"), &allow_self),
        ],
    );

    // Denied: recorded as a failure, target never contacted, nothing spooled.
    let outcome = only(broker.run_cycle(t0(), Some("denied_cross")));
    assert_eq!(failure_kind(&outcome), "redirect_denied");
    let Outcome::Failed {
        detail, attempts, ..
    } = &outcome
    else {
        unreachable!()
    };
    assert_eq!(*attempts, 1); // policy failures are not retried
    assert!(!detail.contains("SECRETSIGNATURE") && !detail.contains("sig="));
    assert_eq!(target.hits(), 0);
    assert_eq!(spooled(&state, "denied_cross"), Vec::<String>::new());
    let cursor = broker.cursor("denied_cross");
    assert_eq!(
        (cursor.consecutive_failures, cursor.last_failure.as_deref()),
        (1, Some("redirect_denied"))
    );
    assert!(cursor.backoff_until.is_some() && cursor.last_success_at.is_none());

    // A same-origin redirect is denied too unless the origin is listed.
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("denied_same")))),
        "redirect_denied"
    );
    assert!(
        front
            .requests()
            .iter()
            .all(|r| r.path() != "/dated-file.json")
    );

    // Approved cross-origin redirect: fetched; the stored URL drops the signed query.
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("allowed_cross"))),
        Outcome::Fetched { .. }
    ));
    let (receipt, body) = read_receipt(&state, "allowed_cross");
    assert_eq!(body, b"{\"from\":\"target\"}");
    assert_eq!(receipt.url, target.url("/final.json"));
    assert_eq!(target.hits(), 1);
    let everything: String = state_files(&state)
        .iter()
        .map(|f| String::from_utf8_lossy(&std::fs::read(state.0.join(f)).unwrap()).into_owned())
        .collect();
    assert!(!everything.contains("SECRETSIGNATURE"));

    // Approved same-origin relative redirect (the EPSS pattern).
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("allowed_same"))),
        Outcome::Fetched { .. }
    ));
    assert_eq!(
        read_receipt(&state, "allowed_same").0.url,
        front.url("/dated-file.json")
    );

    // Downgrade to http, missing Location, user-info, and loops all fail closed.
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("downgrade")))),
        "redirect_invalid"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("nowhere")))),
        "redirect_invalid"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("userinfo")))),
        "redirect_invalid"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("looping")))),
        "too_many_redirects"
    );
    assert_eq!(
        front
            .requests()
            .iter()
            .filter(|r| r.path() == "/loop")
            .count(),
        6
    );
}

#[test]
fn oversized_bodies_are_cut_off_while_streaming() {
    let pki = Pki::generate();
    let big = vec![b'a'; 1024 * 1024 + 4096]; // small wire cap in these budgets is 1 MiB
    let server = {
        let big = big.clone();
        Server::start(&pki, move |r| match r.path() {
            "/declared" | "/bulk" => Reply::new(200, "application/json", big.clone()),
            "/undeclared" => {
                let mut reply = Reply::new(200, "application/json", big.clone());
                reply.close_delimited = true;
                reply
            }
            // 3 MiB of zeros in a few KiB: under the wire cap, over the 2 MiB expanded cap.
            "/bomb" => Reply::new(200, "application/json", gzip(&vec![0u8; 3 * 1024 * 1024]))
                .header("Content-Encoding", "gzip"),
            "/gzip-ok" => Reply::new(200, "application/json", gzip(b"{\"ok\":true}"))
                .header("Content-Encoding", "gzip"),
            "/gzip-bad" => Reply::new(
                200,
                "application/json",
                &b"\x1f\x8b\x08\x00garbage-not-deflate"[..],
            )
            .header("Content-Encoding", "gzip"),
            "/brotli" => {
                Reply::new(200, "application/json", &b"xx"[..]).header("Content-Encoding", "br")
            }
            "/fits" => Reply::new(200, "application/json", vec![b'b'; 1024 * 1024]),
            _ => Reply::status(404),
        })
    };
    let state = TempDir::new("size");
    let ids = [
        "declared",
        "undeclared",
        "bomb",
        "gzip-ok",
        "gzip-bad",
        "brotli",
        "fits",
    ];
    let mut sources: Vec<_> = ids
        .iter()
        .map(|id| source(&id.replace('-', "_"), &server, &format!("/{id}")))
        .collect();
    sources.push(with(
        source("bulk", &server, "/bulk"),
        &json!({"body_class": "bulk"}),
    ));
    let broker = broker(&pki, &state, &sources);

    for id in ["declared", "undeclared", "bomb"] {
        let outcome = only(broker.run_cycle(t0(), Some(id)));
        assert_eq!(failure_kind(&outcome), "body_too_large", "{id}");
        let Outcome::Failed { attempts, .. } = outcome else {
            unreachable!()
        };
        assert_eq!(attempts, 1, "{id}");
        // No body, receipt or temp file survives.
        assert!(
            spooled(&state, id).is_empty(),
            "{id}: {:?}",
            spooled(&state, id)
        );
    }
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("gzip_bad")))),
        "content_encoding"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("brotli")))),
        "content_encoding"
    );

    // Content-Encoding: gzip within budget is stored decoded.
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("gzip_ok"))),
        Outcome::Fetched { bytes: 11, .. }
    ));
    assert_eq!(read_receipt(&state, "gzip_ok").1, b"{\"ok\":true}");
    // Exactly at the cap is fine; the same oversized body fits the bulk class.
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("fits"))),
        Outcome::Fetched {
            bytes: 1_048_576,
            ..
        }
    ));
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("bulk"))),
        Outcome::Fetched { .. }
    ));
    assert_eq!(read_receipt(&state, "bulk").1.len(), big.len());
}

#[test]
fn transient_failures_retry_in_cycle_and_honour_short_retry_after() {
    let pki = Pki::generate();
    let n = Arc::new(AtomicUsize::new(0));
    let server = {
        let n = n.clone();
        Server::start(&pki, move |r| {
            match (r.path(), n.fetch_add(1, Ordering::SeqCst)) {
                ("/flaky", 0) => Reply::status(503).header("Retry-After", "1"),
                ("/flaky", 1) => Reply::status(500),
                ("/flaky", _) => Reply::json("{\"ok\":true}"),
                ("/gone", _) => Reply::status(404),
                _ => Reply::status(500),
            }
        })
    };
    let state = TempDir::new("retry");
    let broker = broker(
        &pki,
        &state,
        &[
            source("flaky", &server, "/flaky"),
            source("gone", &server, "/gone"),
            source("down", &server, "/down"),
        ],
    );

    let started = Instant::now();
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("flaky"))),
        Outcome::Fetched { .. }
    ));
    assert_eq!(server.hits(), 3);
    // The first retry waited for the provider's one second, not the 20 ms base.
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(broker.cursor("flaky").consecutive_failures, 0);

    // A 404 is not retried within the cycle.
    let outcome = only(broker.run_cycle(t0(), Some("gone")));
    assert_eq!(
        outcome,
        Outcome::Failed {
            kind: "http_status",
            status: Some(404),
            detail: "HTTP 404".into(),
            attempts: 1
        }
    );

    // A persistent 500 uses exactly the configured number of attempts.
    let before = server.hits();
    let outcome = only(broker.run_cycle(t0(), Some("down")));
    assert!(matches!(
        outcome,
        Outcome::Failed {
            kind: "http_status",
            status: Some(500),
            attempts: 3,
            ..
        }
    ));
    assert_eq!(server.hits() - before, 3);
}

#[test]
fn backoff_is_exponential_capped_and_respects_long_retry_after() {
    let pki = Pki::generate();
    let mode = Arc::new(AtomicUsize::new(0));
    let server = {
        let mode = mode.clone();
        Server::start(&pki, move |r| {
            match (r.path(), mode.load(Ordering::SeqCst)) {
                ("/limited", 0) => Reply::status(429).header("Retry-After", "3600"),
                ("/greedy", 0) => Reply::status(503).header("Retry-After", "999999999"),
                (_, 0) => Reply::status(404),
                _ => Reply::json("{\"ok\":true}"),
            }
        })
    };
    let state = TempDir::new("backoff");
    let broker = broker(
        &pki,
        &state,
        &[
            source("limited", &server, "/limited"),
            source("greedy", &server, "/greedy"),
            with(
                source("fast", &server, "/fast"),
                &json!({"poll_minutes": 5}),
            ),
            source("slow", &server, "/slow"),
        ],
    );
    let backoff = |id: &str| {
        timeutil::parse_rfc3339(broker.cursor(id).backoff_until.as_deref().unwrap()).unwrap()
    };

    // Retry-After longer than the in-cycle wait: one request, then wait it out.
    let outcome = only(broker.run_cycle(t0(), Some("limited")));
    assert!(matches!(
        outcome,
        Outcome::Failed {
            kind: "http_status",
            status: Some(429),
            attempts: 1,
            ..
        }
    ));
    assert_eq!(backoff("limited"), t0() + minutes(60));
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.path() == "/limited")
            .count(),
        1
    );
    // Neither the loop nor an operator's `once --source` may cut it short.
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(30), Some("limited"))),
        Outcome::NotDue
    );
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|r| r.path() == "/limited")
            .count(),
        1
    );
    {
        // The same holds for the ordinary loop, shown on a broker of its own
        // so the other sources below are not polled early.
        let state = TempDir::new("backoff-loop");
        let looping = support::broker(&pki, &state, &[source("limited", &server, "/limited")]);
        assert!(matches!(
            only(looping.run_cycle(t0(), None)),
            Outcome::Failed {
                status: Some(429),
                ..
            }
        ));
        assert_eq!(
            only(looping.run_cycle(t0() + minutes(59), None)),
            Outcome::NotDue
        );
        assert_eq!(looping.next_due(), Some(t0() + minutes(60)));
        assert_eq!(
            server
                .requests()
                .iter()
                .filter(|r| r.path() == "/limited")
                .count(),
            2
        );
    }

    // An absurd Retry-After is capped at retry_backoff_max_hours.
    only(broker.run_cycle(t0(), Some("greedy")));
    assert_eq!(backoff("greedy"), t0() + minutes(6 * 60));

    // Exponential from min(poll interval, 15 min), capped at 6 h.
    let mut now = t0();
    let mut waits = Vec::new();
    for _ in 0..9 {
        only(broker.run_cycle(now, Some("fast")));
        let until = backoff("fast");
        waits.push((until - now).whole_minutes());
        now = until;
    }
    assert_eq!(waits, vec![5, 10, 20, 40, 80, 160, 320, 360, 360]);
    assert_eq!(broker.cursor("fast").consecutive_failures, 9);
    only(broker.run_cycle(t0(), Some("slow")));
    assert_eq!(backoff("slow"), t0() + minutes(15));

    // Recovery clears the failure state and resumes the normal schedule.
    mode.store(1, Ordering::SeqCst);
    assert!(matches!(
        only(broker.run_cycle(now, Some("fast"))),
        Outcome::Fetched { .. }
    ));
    let cursor = broker.cursor("fast");
    assert_eq!(
        (
            cursor.consecutive_failures,
            cursor.last_failure,
            cursor.backoff_until
        ),
        (0, None, None)
    );
    assert_eq!(
        timeutil::parse_rfc3339(cursor.next_poll_at.as_deref().unwrap()).unwrap(),
        now + minutes(5)
    );
    assert!(matches!(
        only(broker.run_cycle(t0() + minutes(61), Some("limited"))),
        Outcome::Fetched { .. }
    ));
}

#[test]
fn credentials_go_to_the_source_origin_only_and_are_never_written() {
    const TOKEN: &str = "s3cr3t-token-0123456789";
    let pki = Pki::generate();
    let cdn = Server::start(&pki, |_| Reply::json("{\"asset\":true}"));
    let api = {
        let cdn_url = cdn.url("/asset.json");
        Server::start(&pki, move |r| match r.path() {
            "/redirect" => Reply::redirect(302, &cdn_url),
            "/direct" => Reply::json("{\"direct\":true}"),
            _ => Reply::status(404),
        })
    };
    let state = TempDir::new("cred");
    let creds = TempDir::new("cred-dir");
    std::fs::write(creds.0.join("with_token"), format!("{TOKEN}\n")).unwrap();
    std::fs::write(creds.0.join("direct"), format!("{TOKEN}\n")).unwrap();
    std::fs::write(creds.0.join("header_key"), format!("{TOKEN}\n")).unwrap();
    std::fs::write(creds.0.join("no_spec"), format!("{TOKEN}\n")).unwrap();
    std::fs::write(creds.0.join("bad_file"), "two words\nand a second line\n").unwrap();
    let bearer = json!({"required": false, "header": "Authorization", "prefix": "Bearer "});
    let broker = broker_with(
        &pki,
        &state,
        &[
            with(
                source("with_token", &api, "/redirect"),
                &json!({"credential": bearer, "allowed_redirect_origins": [cdn.origin]}),
            ),
            with(
                source("direct", &api, "/direct"),
                &json!({"credential": bearer}),
            ),
            with(
                source("header_key", &api, "/direct?k=1"),
                &json!({"credential": {"required": false, "header": "apiKey"}}),
            ),
            source("no_spec", &api, "/direct?n=1"),
            with(
                source("optional_missing", &api, "/direct?o=1"),
                &json!({"credential": bearer}),
            ),
            with(
                source("required_missing", &api, "/direct?r=1"),
                &json!({"credential": {"required": true, "header": "Authorization", "prefix": "Bearer "}}),
            ),
            with(
                source("bad_file", &api, "/direct?b=1"),
                &json!({"credential": bearer}),
            ),
        ],
        budgets(),
        Some(&creds.0),
    );

    // Own origin gets the token; the redirect target does not.
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("with_token"))),
        Outcome::Fetched { .. }
    ));
    assert_eq!(
        api.requests()[0].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(cdn.hits(), 1);
    let at_cdn = &cdn.requests()[0];
    assert_eq!(at_cdn.header("authorization"), None);
    assert!(
        at_cdn
            .headers
            .iter()
            .all(|(n, v)| !v.contains(TOKEN) && !n.contains("apikey")),
        "{at_cdn:?}"
    );
    assert!(!at_cdn.target.contains(TOKEN));

    assert!(matches!(
        only(broker.run_cycle(t0(), Some("direct"))),
        Outcome::Fetched { .. }
    ));
    // Custom header name with no prefix (the NVD form).
    only(broker.run_cycle(t0(), Some("header_key")));
    let keyed = api
        .requests()
        .into_iter()
        .find(|r| r.target == "/direct?k=1")
        .unwrap();
    assert_eq!(
        (keyed.header("apikey"), keyed.header("authorization")),
        (Some(TOKEN), None)
    );
    // A token file for a source whose registry entry declares no credential is not used.
    only(broker.run_cycle(t0(), Some("no_spec")));
    let plain = api
        .requests()
        .into_iter()
        .find(|r| r.target == "/direct?n=1")
        .unwrap();
    assert!(plain.headers.iter().all(|(_, v)| !v.contains(TOKEN)));
    // Optional and absent: fetched anonymously.
    only(broker.run_cycle(t0(), Some("optional_missing")));
    assert_eq!(
        api.requests()
            .into_iter()
            .find(|r| r.target == "/direct?o=1")
            .unwrap()
            .header("authorization"),
        None
    );
    // Required and absent, or unusable: no request is made.
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("required_missing")))),
        "credential"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("bad_file")))),
        "credential"
    );
    assert!(
        api.requests()
            .iter()
            .all(|r| r.target != "/direct?r=1" && r.target != "/direct?b=1")
    );

    // The token is in no receipt, body, cursor or temp file.
    for file in state_files(&state) {
        let bytes = std::fs::read(state.0.join(&file)).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(TOKEN), "{file}");
    }
    assert!(
        !format!(
            "{:?}",
            station_acquisition::credentials::load(&creds.0, "direct")
                .unwrap()
                .unwrap()
        )
        .contains(TOKEN)
    );
}

#[test]
fn unexpected_content_types_are_recorded_failures() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |r| match r.path() {
        "/html" => Reply::new(
            200,
            "text/html; charset=utf-8",
            "<html>captive portal</html>",
        ),
        "/none" => {
            let mut reply = Reply::json("{}");
            reply.headers.clear();
            reply
        }
        "/odd" => Reply::new(200, "Application/JSON ; charset=\"x\"", "{}"),
        _ => Reply::status(404),
    });
    let state = TempDir::new("ctype");
    let broker = broker(
        &pki,
        &state,
        &[
            source("html", &server, "/html"),
            source("none", &server, "/none"),
            source("odd", &server, "/odd"),
        ],
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("html")))),
        "content_type"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("none")))),
        "content_type"
    );
    assert_eq!(spooled(&state, "html"), Vec::<String>::new());
    // Case and parameters do not matter.
    assert!(matches!(
        only(broker.run_cycle(t0(), Some("odd"))),
        Outcome::Fetched { .. }
    ));
    assert_eq!(
        read_receipt(&state, "odd").0.content_type.as_deref(),
        Some("application/json")
    );
}

#[test]
fn tls_is_validated_and_plain_http_is_impossible() {
    let pki = Pki::generate();
    let other_pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let by_ip = Server::start_on_host(&pki, "127.0.0.1", |_| Reply::json("{}"));

    // A server whose chain does not lead to the trusted root is refused.
    let state = TempDir::new("tls-wrong-root");
    let client = HttpClient::with_test_root(&budgets(), &other_pki.root_der);
    let wrong = Broker::new(
        registry(&[source("s", &server, "/x")]),
        budgets(),
        client,
        &state.0,
        None,
    )
    .unwrap()
    .with_retry_policy(test_retry());
    assert_eq!(failure_kind(&only(wrong.run_cycle(t0(), None))), "tls");
    assert_eq!(spooled(&state, "s"), Vec::<String>::new());

    // The production client (public roots) refuses a loopback address outright.
    let state = TempDir::new("tls-production");
    let production = Broker::new(
        registry(&[source("s", &server, "/x")]),
        budgets(),
        HttpClient::new(&budgets()),
        &state.0,
        None,
    )
    .unwrap()
    .with_retry_policy(test_retry());
    assert_eq!(
        failure_kind(&only(production.run_cycle(t0(), None))),
        "address_denied"
    );
    assert_eq!(server.requests().len(), 0);

    // Sanity: the matching root works, by name and by address.
    let state = TempDir::new("tls-ok");
    let good = broker(
        &pki,
        &state,
        &[source("s", &server, "/x"), source("ip", &by_ip, "/x")],
    );
    assert!(
        good.run_cycle(t0(), None)
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Fetched { .. }))
    );

    // The registry cannot even express a non-HTTPS source, or one off its origin.
    let reg = |v: serde_json::Value| {
        Registry::from_json(&json!({"version": "t", "sources": [v]}).to_string())
    };
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"url": "http://localhost/x", "allowed_origin": "http://localhost"})
        ))
        .is_err()
    );
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"url": "https://elsewhere.example/x"})
        ))
        .is_err()
    );
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"allowed_redirect_origins": ["http://localhost"]})
        ))
        .is_err()
    );
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"allowed_redirect_origins": ["https://localhost/path"]})
        ))
        .is_err()
    );
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"id": "../escape"})
        ))
        .is_err()
    );
    assert!(reg(with(source("s", &server, "/x"), &json!({"accept": []}))).is_err());
    assert!(
        reg(with(
            source("s", &server, "/x"),
            &json!({"credential": {"required": true, "header": "X Bad\r\nInjected: 1"}})
        ))
        .is_err()
    );
    let dup = json!({"version": "t", "sources": [source("s", &server, "/x"), source("s", &server, "/y")]}).to_string();
    assert!(Registry::from_json(&dup).is_err());
}

#[test]
fn the_total_timeout_covers_a_stalled_body() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| {
        let mut reply = Reply::new(200, "application/json", vec![b'x'; 4096]);
        reply.stall_after = Some(100);
        reply
    });
    let state = TempDir::new("timeout");
    let mut b = budgets();
    b.small_total_timeout_seconds = 1;
    b.retry_attempts_per_cycle_max = 1;
    let broker = broker_with(&pki, &state, &[source("stall", &server, "/s")], b, None);
    let started = Instant::now();
    let outcome = only(broker.run_cycle(t0(), None));
    assert_eq!(failure_kind(&outcome), "timeout", "{outcome:?}");
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(spooled(&state, "stall"), Vec::<String>::new());
}

#[test]
fn concurrency_is_bounded_per_origin_and_for_bulk() {
    let pki = Pki::generate();
    // Count requests in flight across both servers to show real parallelism.
    let in_flight = Arc::new(AtomicUsize::new(0));
    let overall_peak = Arc::new(AtomicUsize::new(0));
    let slow = {
        let (in_flight, overall_peak) = (in_flight.clone(), overall_peak.clone());
        move |_: &Recorded| {
            let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            overall_peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(250));
            in_flight.fetch_sub(1, Ordering::SeqCst);
            Reply::json("{}")
        }
    };
    let one = Server::start(&pki, slow.clone());
    let two = Server::start(&pki, slow);
    let state = TempDir::new("concurrency");
    let broker = broker(
        &pki,
        &state,
        &[
            source("a1", &one, "/1"),
            source("a2", &one, "/2"),
            source("a3", &one, "/3"),
            with(
                source("b1", &two, "/1"),
                &json!({"body_class": "bulk", "allowed_origin": two.origin}),
            ),
            // Different registered origin (address form) on the same listener: still one bulk at a time.
            with(
                source("b2", &two, "/2"),
                &json!({"body_class": "bulk", "url": format!("https://127.0.0.1:{}/2", two.port), "allowed_origin": format!("https://127.0.0.1:{}", two.port)}),
            ),
        ],
    );
    let reports = broker.run_cycle(t0(), None);
    assert_eq!(reports.len(), 5);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Fetched { .. })),
        "{reports:?}"
    );
    // Never two requests to one origin, never two bulk transfers at once...
    assert_eq!(one.max_concurrent.load(Ordering::SeqCst), 1);
    assert_eq!(two.max_concurrent.load(Ordering::SeqCst), 1);
    // ...but different origins do run side by side, within the global bound.
    assert_eq!(overall_peak.load(Ordering::SeqCst), 2);
}

fn release_discovery_api(pki: &Pki, download_origin: &str, rogue_origin: &str) -> Server {
    let (dl, rogue_origin) = (download_origin.to_owned(), rogue_origin.to_owned());
    Server::start(pki, move |r| {
        let asset =
            |name: &str, url: String| json!({"name": name, "browser_download_url": url, "size": 1});
        let release = |assets: Vec<serde_json::Value>| {
            Reply::json(&json!({"tag_name": "cve_2026-12-09_1900Z", "assets": assets}).to_string())
                .header("ETag", "\"rel-1\"")
        };
        if r.header("if-none-match") == Some("\"rel-1\"") {
            return Reply::status(304);
        }
        match r.path() {
            "/repos/Org/list/releases/latest" => release(vec![
                asset(
                    "2026-12-09_all_CVEs_at_midnight.zip.zip",
                    format!(
                        "{dl}/Org/list/releases/download/t/2026-12-09_all_CVEs_at_midnight.zip.zip"
                    ),
                ),
                asset(
                    "2026-12-09_delta_CVEs_at_1800Z.zip",
                    format!("{dl}/Org/list/releases/download/t/2026-12-09_delta_CVEs_at_1800Z.zip"),
                ),
                asset(
                    "2026-12-09_delta_CVEs_at_1900Z.zip",
                    format!("{dl}/Org/list/releases/download/t/2026-12-09_delta_CVEs_at_1900Z.zip"),
                ),
                asset(
                    "release_notes.md",
                    format!("{dl}/Org/list/releases/download/t/release_notes.md"),
                ),
            ]),
            "/rogue-origin" => release(vec![asset(
                "2026-12-09_delta_CVEs_at_1900Z.zip",
                format!(
                    "{rogue_origin}/Org/list/releases/download/t/2026-12-09_delta_CVEs_at_1900Z.zip"
                ),
            )]),
            "/other-repo" => release(vec![asset(
                "2026-12-09_delta_CVEs_at_1900Z.zip",
                format!("{dl}/Mallory/list/releases/download/t/2026-12-09_delta_CVEs_at_1900Z.zip"),
            )]),
            "/no-match" => release(vec![asset(
                "release_notes.md",
                format!("{dl}/Org/list/releases/download/t/release_notes.md"),
            )]),
            "/not-json" => Reply::json("<html>"),
            _ => Reply::status(404),
        }
    })
}

#[test]
fn release_discovery_downloads_only_the_expected_asset_from_approved_origins() {
    let pki = Pki::generate();
    let zip_bytes = b"PK\x03\x04 pretend delta archive".to_vec();
    let cdn = {
        let z = zip_bytes.clone();
        Server::start(&pki, move |_| {
            Reply::new(200, "application/octet-stream", z.clone())
        })
    };
    let downloads = {
        let cdn_url = cdn.url("/signed/asset?X-Sig=SIGNEDVALUE");
        Server::start(&pki, move |_| Reply::redirect(302, &cdn_url))
    };
    let rogue = Server::start(&pki, |_| {
        Reply::new(200, "application/octet-stream", "rogue")
    });
    let api = release_discovery_api(&pki, &downloads.origin, &rogue.origin);
    let state = TempDir::new("discovery");
    let creds = TempDir::new("discovery-creds");
    std::fs::write(creds.0.join("cve"), "ghp_exampletoken\n").unwrap();
    let cve = |id: &str, path: &str| {
        with(
            source(id, &api, path),
            &json!({
                "adapter": "cve_release",
                "role": "vulnerability identity",
                "body_class": "bulk",
                "accept": ["application/octet-stream", "application/zip"],
                "allowed_redirect_origins": [downloads.origin, cdn.origin],
                "credential": {"required": false, "header": "Authorization", "prefix": "Bearer "},
                "discovery": {"kind": "github_release_asset", "repository": "Org/list", "asset_contains": "_delta_CVEs_at_", "asset_suffix": ".zip"}
            }),
        )
    };
    let broker = broker_with(
        &pki,
        &state,
        &[
            cve("cve", "/repos/Org/list/releases/latest"),
            cve("rogue", "/rogue-origin"),
            cve("other", "/other-repo"),
            cve("nomatch", "/no-match"),
            cve("notjson", "/not-json"),
        ],
        budgets(),
        Some(&creds.0),
    );

    assert!(matches!(
        only(broker.run_cycle(t0(), Some("cve"))),
        Outcome::Fetched { .. }
    ));
    let (receipt, body) = read_receipt(&state, "cve");
    assert_eq!(body, zip_bytes);
    assert_eq!(
        (receipt.adapter.as_str(), receipt.content_type.as_deref()),
        ("cve_release", Some("application/octet-stream"))
    );
    assert_eq!(receipt.url, cdn.url("/signed/asset")); // signed query dropped
    // The newest delta was chosen; the baseline and notes were not requested.
    assert_eq!(
        downloads
            .requests()
            .iter()
            .map(|r| r.target.clone())
            .collect::<Vec<_>>(),
        vec!["/Org/list/releases/download/t/2026-12-09_delta_CVEs_at_1900Z.zip"]
    );
    // The token went to the API origin only.
    assert_eq!(
        api.requests()[0].header("authorization"),
        Some("Bearer ghp_exampletoken")
    );
    assert_eq!(downloads.requests()[0].header("authorization"), None);
    assert_eq!(cdn.requests()[0].header("authorization"), None);
    // Validators belong to the discovery document; once the parser accepts
    // the asset, the next poll is a cheap 304.
    ack(&state, "cve", &receipt.receipt_id, true);
    assert_eq!(
        only(broker.run_cycle(t0() + minutes(61), Some("cve"))),
        Outcome::NotModified
    );
    assert_eq!(broker.cursor("cve").etag.as_deref(), Some("\"rel-1\""));
    assert_eq!((downloads.hits(), cdn.hits()), (1, 1));

    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("rogue")))),
        "redirect_denied"
    );
    assert_eq!(rogue.hits(), 0);
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("other")))),
        "discovery"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("nomatch")))),
        "discovery"
    );
    assert_eq!(
        failure_kind(&only(broker.run_cycle(t0(), Some("notjson")))),
        "discovery"
    );
    assert_eq!((downloads.hits(), cdn.hits()), (1, 1));
}

#[test]
fn the_shipped_registry_ships_every_source_disabled() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry = Registry::load(&root).unwrap();
    let budgets = station_acquisition::config::Budgets::load(&root).unwrap();
    assert_eq!(budgets.concurrent_global, 4);
    assert!(registry.sources.len() >= 48);
    // docs/02 and verify-design.py: every candidate ships disabled; enabling
    // a source is the per-source activation step.
    assert!(
        registry.sources.iter().all(|s| !s.live_enabled),
        "every source must ship disabled"
    );
    let raw: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("intelligence/source-registry.json")).unwrap(),
    )
    .unwrap();
    for entry in raw["sources"].as_array().unwrap() {
        if entry["live_enabled"] == true {
            assert_ne!(entry["adapter"], "unresolved", "{}", entry["id"]);
            assert!(
                matches!(
                    entry["endpoint_status"].as_str(),
                    Some("verified" | "documented")
                ),
                "{} is enabled with endpoint status {}",
                entry["id"],
                entry["endpoint_status"]
            );
        }
    }
}

#[test]
fn second_broker_on_the_same_state_directory_is_refused() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let state = TempDir::new("lock");
    let first = broker(&pki, &state, &[source("s", &server, "/x")]);
    let client = HttpClient::with_test_root(&budgets(), &pki.root_der);
    let second = Broker::new(
        registry(&[source("s", &server, "/x")]),
        budgets(),
        client,
        &state.0,
        None,
    );
    assert_eq!(
        second.err().map(|e| e.kind()),
        Some(std::io::ErrorKind::WouldBlock)
    );
    drop(first);
    let _third = broker(&pki, &state, &[source("s", &server, "/x")]);
}

#[test]
fn a_damaged_cursor_file_is_set_aside_not_fatal() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let state = TempDir::new("corrupt");
    std::fs::create_dir_all(state.0.join("acquisition")).unwrap();
    std::fs::write(
        state.0.join("acquisition/cursors.json"),
        b"{\"version\": 1, \"sources\": {\"s\": {\"etag\": ",
    )
    .unwrap();
    let broker = broker(&pki, &state, &[source("s", &server, "/x")]);
    assert!(matches!(
        only(broker.run_cycle(t0(), None)),
        Outcome::Fetched { .. }
    ));
    assert!(state_files(&state).contains(&"acquisition/cursors.json.corrupt".to_string()));
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(state.0.join("acquisition/cursors.json")).unwrap())
            .unwrap();
    assert_eq!(saved["version"], 1);
    assert!(saved["sources"]["s"]["last_success_at"].is_string());
}

#[test]
fn what_the_broker_spools_the_parser_accepts() {
    use station_contracts::observation::Observation;
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../parsers/tests/fixtures");
    let kev = std::fs::read(fixtures.join("kev.json")).unwrap();
    let rss = std::fs::read(fixtures.join("advisories.rss.xml")).unwrap();
    let pki = Pki::generate();
    let server = {
        let (kev, rss) = (kev.clone(), rss.clone());
        Server::start(&pki, move |r| match r.path() {
            "/kev.json" => Reply::new(200, "application/json", kev.clone()),
            "/all.xml" => Reply::new(200, "application/rss+xml; charset=utf-8", rss.clone()),
            _ => Reply::new(200, "application/json", "{\"incidents\": \"not a list\"}"),
        })
    };
    let state = TempDir::new("e2e");
    let broker = broker(
        &pki,
        &state,
        &[
            with(
                source("kev", &server, "/kev.json"),
                &json!({"adapter": "kev_json", "role": "exploitation evidence"}),
            ),
            with(
                source("cisa", &server, "/all.xml"),
                &json!({"adapter": "syndication", "role": "advisory discovery", "accept": ["application/rss+xml", "text/xml"]}),
            ),
            source("broken_status", &server, "/summary.json"),
        ],
    );
    let reports = broker.run_cycle(t0(), None);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Fetched { .. })),
        "{reports:?}"
    );
    let kev_id = broker.cursor("kev").last_receipt_id.unwrap();
    let cisa_id = broker.cursor("cisa").last_receipt_id.unwrap();
    let broken_id = broker.cursor("broken_status").last_receipt_id.unwrap();

    let summary = station_parsers::spool::Spool::new(&state.0)
        .process_once(&station_parsers::Limits::default())
        .unwrap();
    assert_eq!(
        (summary.accepted, summary.rejected, summary.observations),
        (2, 1, 6)
    );

    let read = |id: &str| -> Vec<Observation> {
        std::fs::read_to_string(state.0.join(format!("spool/observations/{id}.jsonl")))
            .unwrap()
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok()) // skips KEV sidecars
            .collect()
    };
    let kev_obs = read(&kev_id);
    assert_eq!(kev_obs.len(), 3);
    assert!(
        kev_obs
            .iter()
            .all(|o| o.source_id == "kev" && o.payload.kind() == "kev")
    );
    // received_at is the broker's retrieval time from the receipt.
    assert_eq!(
        Some(kev_obs[0].received_at.clone()),
        broker.cursor("kev").last_success_at
    );
    let cisa_obs = read(&cisa_id);
    assert!(
        cisa_obs
            .iter()
            .all(|o| o.source_id == "cisa" && o.payload.kind() == "advisory")
    );

    // The raw pairs are consumed; the unparseable one sits in rejected/ with a reason.
    assert!(
        state_files(&state)
            .iter()
            .all(|f| !f.starts_with("spool/raw/")),
        "{:?}",
        state_files(&state)
    );
    assert!(
        state
            .0
            .join(format!(
                "spool/rejected/broken_status/{broken_id}.reason.txt"
            ))
            .is_file()
    );
    assert!(
        !state
            .0
            .join(format!("spool/observations/{broken_id}.jsonl"))
            .exists()
    );
}

#[test]
fn a_stalled_parser_stops_further_fetches_and_leftovers_are_cleaned() {
    use station_acquisition::spool::BACKLOG_MAX;
    let pki = Pki::generate();
    let n = Arc::new(AtomicUsize::new(0));
    let server = {
        let n = n.clone();
        Server::start(&pki, move |_| {
            Reply::json(&format!("{{\"n\":{}}}", n.fetch_add(1, Ordering::SeqCst)))
        })
    };
    let state = TempDir::new("backlog");
    let broker = broker(&pki, &state, &[source("feed", &server, "/f")]);

    // Debris from an interrupted run: a temp file and a body with no receipt.
    let dir = state.0.join("spool/raw/feed");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("incoming-1-00.body.tmp"), b"partial").unwrap();
    std::fs::write(
        dir.join("feed-20260101T000000Z-aaaaaaaaaaaaaaaa.body"),
        b"orphan",
    )
    .unwrap();

    let mut now = t0();
    for _ in 0..BACKLOG_MAX {
        assert!(matches!(
            only(broker.run_cycle(now, None)),
            Outcome::Fetched { .. }
        ));
        now += minutes(31);
    }
    let files = spooled(&state, "feed");
    assert_eq!(files.len(), BACKLOG_MAX * 2, "{files:?}");
    assert!(
        files
            .iter()
            .all(|f| !f.as_bytes().ends_with(b".tmp") && !f.contains("aaaaaaaaaaaaaaaa"))
    );

    // Nobody is consuming: the next cycle makes no request.
    let hits = server.hits();
    let outcome = only(broker.run_cycle(now, None));
    assert_eq!(failure_kind(&outcome), "spool_backlog");
    assert_eq!(server.hits(), hits);
    assert_eq!(spooled(&state, "feed").len(), BACKLOG_MAX * 2);

    // Once the parser drains the spool, fetching resumes after the backoff.
    station_parsers::spool::Spool::new(&state.0)
        .process_once(&station_parsers::Limits::default())
        .unwrap();
    assert_eq!(spooled(&state, "feed"), Vec::<String>::new());
    let resume =
        timeutil::parse_rfc3339(broker.cursor("feed").backoff_until.as_deref().unwrap()).unwrap();
    assert!(matches!(
        only(broker.run_cycle(resume, None)),
        Outcome::Fetched { .. }
    ));
}
