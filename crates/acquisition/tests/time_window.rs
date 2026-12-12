//! Registry `time_window`: the query window a source's URL carries on each
//! poll (IODA's `from` and `until`).

pub mod support;

use serde_json::json;
use station_acquisition::broker::Outcome;
use station_acquisition::config::Registry;
use station_acquisition::timeutil;
use support::*;

fn window(seconds: u64) -> serde_json::Value {
    json!({"seconds": seconds, "start_param": "from", "end_param": "until"})
}

#[test]
fn each_poll_asks_for_the_window_ending_at_the_poll() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{\"data\":[]}"));
    let state = TempDir::new("window");
    let src = with(
        source("ioda", &server, "/v2/outages/summary?entityType=country"),
        &json!({"adapter": "ioda", "time_window": window(3600)}),
    );
    let broker = broker(&pki, &state, &[src]);

    let now = timeutil::parse_rfc3339("2026-12-10T10:00:00Z").unwrap();
    let reports = broker.run_cycle(now, None);
    assert!(
        matches!(reports[0].outcome, Outcome::Fetched { .. }),
        "{reports:?}"
    );
    let later = now + time::Duration::minutes(31);
    broker.run_cycle(later, None);

    let targets: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    let end = now.unix_timestamp();
    assert_eq!(
        targets,
        [
            format!(
                "/v2/outages/summary?entityType=country&from={}&until={end}",
                end - 3600
            ),
            format!(
                "/v2/outages/summary?entityType=country&from={}&until={}",
                end - 3600 + 31 * 60,
                end + 31 * 60
            ),
        ]
    );
}

#[test]
fn a_window_must_be_bounded_named_and_on_a_plain_get_source() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("{}"));
    let parse = |overrides: serde_json::Value| {
        let src = with(source("ioda", &server, "/v2/outages/summary"), &overrides);
        Registry::from_json(&json!({"version": "t", "sources": [src]}).to_string())
    };
    assert!(parse(json!({"time_window": window(3600)})).is_ok());
    assert!(parse(json!({"time_window": window(59)})).is_err());
    assert!(parse(json!({"time_window": window(8 * 24 * 3600)})).is_err());
    assert!(
        parse(json!({"time_window":
            {"seconds": 3600, "start_param": "from&x=1", "end_param": "until"}}))
        .is_err()
    );
    assert!(
        parse(json!({"time_window":
            {"seconds": 3600, "start_param": "from", "end_param": "until", "step": 5}}))
        .is_err()
    );
    assert!(parse(json!({"time_window": window(3600), "method": "POST"})).is_err());
}

#[test]
fn a_range_window_is_one_parameter_in_utc() {
    // GitHub's date-range filter: `modified=<start>..<end>`.
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("[]"));
    let state = TempDir::new("window-range");
    let src = with(
        source("github_advisories", &server, "/advisories?type=reviewed"),
        &json!({"adapter": "github_advisory",
                "time_window": {"seconds": 21600, "range_param": "modified"}}),
    );
    let broker = broker(&pki, &state, &[src]);
    broker.run_cycle(
        timeutil::parse_rfc3339("2026-12-10T10:00:00Z").unwrap(),
        None,
    );
    assert_eq!(
        server.requests()[0].target,
        "/advisories?type=reviewed&modified=2026-12-10T04:00:00Z..2026-12-10T10:00:00Z"
    );

    let parse = |window: serde_json::Value| {
        let src = with(
            source("github_advisories", &server, "/advisories"),
            &json!({"time_window": window}),
        );
        Registry::from_json(&json!({"version": "t", "sources": [src]}).to_string())
    };
    assert!(parse(json!({"seconds": 3600, "range_param": "modified"})).is_ok());
    assert!(parse(json!({"seconds": 3600, "range_param": "modified&x=1"})).is_err());
    // One form or the other, never both.
    assert!(
        parse(json!({"seconds": 3600, "range_param": "modified",
                     "start_param": "from", "end_param": "until"}))
        .is_err()
    );
    assert!(parse(json!({"seconds": 3600, "start_param": "from"})).is_err());
}
