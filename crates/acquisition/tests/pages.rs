//! Registry `next_pages`: the `Link` `rel="next"` chain a poll follows
//! after its first page (GitHub's global advisories API).

pub mod support;

use std::sync::{Arc, Mutex};

use serde_json::json;
use station_acquisition::config::Registry;
use station_acquisition::timeutil;
use support::*;

/// A server whose page `n` (`?after=n`, the first without) links to page
/// `n + 1` up to `last`, each body naming its page.
fn paged(pki: &Pki, last: u32) -> Server {
    let origin = Arc::new(Mutex::new(String::new()));
    let seen = origin.clone();
    let server = Server::start(pki, move |r| {
        let page: u32 = r
            .target
            .split_once("after=")
            .map_or(1, |(_, n)| n.parse().unwrap());
        let reply = Reply::json(&format!("[{{\"page\": {page}}}]"));
        if page < last {
            let next = format!("{}/advisories?after={}", seen.lock().unwrap(), page + 1);
            reply.header(
                "Link",
                &format!("<{next}>; rel=\"next\", <{next}0>; rel=\"prev\""),
            )
        } else {
            reply
        }
    });
    origin.lock().unwrap().clone_from(&server.origin);
    server
}

fn bodies(state: &TempDir) -> usize {
    spooled(state, "github_advisories")
        .iter()
        .filter(|f| {
            std::path::Path::new(f)
                .extension()
                .is_some_and(|e| e == "body")
        })
        .count()
}

#[test]
fn a_poll_follows_next_pages_up_to_its_bound_and_spools_each() {
    let pki = Pki::generate();
    let server = paged(&pki, 9);
    let state = TempDir::new("pages");
    let src = with(
        source("github_advisories", &server, "/advisories"),
        &json!({"adapter": "github_advisory", "next_pages": 2}),
    );
    let broker = broker(&pki, &state, &[src]);
    broker.run_cycle(timeutil::now(), None);

    let targets: Vec<String> = server.requests().iter().map(|r| r.target.clone()).collect();
    // The first page and two more; page 4 is listed but past the bound.
    assert_eq!(
        targets,
        ["/advisories", "/advisories?after=2", "/advisories?after=3"]
    );
    assert_eq!(bodies(&state), 3);
}

#[test]
fn the_chain_ends_where_the_provider_lists_no_next_page() {
    let pki = Pki::generate();
    let server = paged(&pki, 2);
    let state = TempDir::new("pages-end");
    let src = with(
        source("github_advisories", &server, "/advisories"),
        &json!({"adapter": "github_advisory", "next_pages": 4}),
    );
    broker(&pki, &state, &[src]).run_cycle(timeutil::now(), None);
    assert_eq!(server.hits(), 2);
    assert_eq!(bodies(&state), 2);
}

#[test]
fn a_source_without_next_pages_reads_its_first_page_only() {
    let pki = Pki::generate();
    let server = paged(&pki, 9);
    let state = TempDir::new("pages-none");
    let src = with(
        source("github_advisories", &server, "/advisories"),
        &json!({"adapter": "github_advisory"}),
    );
    broker(&pki, &state, &[src]).run_cycle(timeutil::now(), None);
    assert_eq!(server.hits(), 1);
}

#[test]
fn a_next_page_on_another_origin_is_not_requested() {
    let pki = Pki::generate();
    let elsewhere = Server::start(&pki, |_| Reply::json("[]"));
    let foreign = elsewhere.url("/advisories?after=2");
    let server = Server::start(&pki, move |_| {
        Reply::json("[]").header("Link", &format!("<{foreign}>; rel=\"next\""))
    });
    let state = TempDir::new("pages-foreign");
    let src = with(
        source("github_advisories", &server, "/advisories"),
        &json!({"adapter": "github_advisory", "next_pages": 4}),
    );
    broker(&pki, &state, &[src]).run_cycle(timeutil::now(), None);
    assert_eq!(server.hits(), 1);
    assert_eq!(elsewhere.hits(), 0);
    assert_eq!(bodies(&state), 1);
}

#[test]
fn next_pages_is_bounded_and_only_for_a_plain_get_source() {
    let pki = Pki::generate();
    let server = Server::start(&pki, |_| Reply::json("[]"));
    let parse = |overrides: serde_json::Value| {
        let src = with(
            source("github_advisories", &server, "/advisories"),
            &overrides,
        );
        Registry::from_json(&json!({"version": "t", "sources": [src]}).to_string())
    };
    assert!(parse(json!({"next_pages": 4})).is_ok());
    assert!(parse(json!({"next_pages": 5})).is_err());
    assert!(
        parse(json!({"next_pages": 1, "incidents_url": server.url("/api/v2/incidents.json")}))
            .is_err()
    );
}
