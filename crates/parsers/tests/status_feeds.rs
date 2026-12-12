//! Provider status feeds (`status_feed`): Azure, Okta, Fastly and AWS, from
//! their real feeds of 2026-12-10, trimmed.

pub mod common;

use common::{code, fixture, fixture_text, run};
use station_contracts::observation::{IncidentState as State, Observation, Outage, Payload};

fn outage(o: &Observation) -> &Outage {
    match &o.payload {
        Payload::Outage(s) => s,
        _ => panic!("kind"),
    }
}

fn okta(text: &str) -> Vec<Observation> {
    run("status_feed", "service impact", text.as_bytes()).unwrap()
}

#[test]
fn okta_states_its_resolution_in_the_title() {
    // Retrieved 2026-12-09T18:00Z: only the December 7 incident is inside
    // the seven-day window.
    let out = okta(&fixture_text("status_feed_okta.atom.xml"));
    assert_eq!(out.len(), 1);
    let o = &out[0];
    assert_eq!(o.record_id, "a9CWR0000002Tva2AE");
    assert_eq!(o.revision, "2026-12-07T16:31:46Z");
    assert_eq!(o.observed_at.as_deref(), Some("2026-12-07T16:31:46Z"));
    assert_eq!(
        (o.event_at.as_deref(), o.published_at.as_deref()),
        (None, None)
    );
    let s = outage(o);
    assert_eq!(s.state, State::Resolved);
    assert_eq!(s.provider, "Okta Status");
    assert_eq!(s.title, "Resolved Service Disruption");
    assert_eq!(s.update_at, "2026-12-07T16:31:46Z");
    assert_eq!(
        s.url.as_deref(),
        Some("https://status.okta.com/#incident/a9CWR0000002Tva2AE")
    );
    assert!(s.components.is_empty() && s.region_ids.is_empty());
    assert_eq!(
        (s.observed_impact.as_deref(), s.cause.as_deref()),
        (None, None)
    );
}

#[test]
fn a_state_is_read_only_from_the_first_word_of_the_title() {
    let text = fixture_text("status_feed_okta.atom.xml");
    let first = "<title>Resolved Service Disruption</title>";
    let with = |title: &str| {
        let out = okta(&text.replacen(first, &format!("<title>{title}</title>"), 1));
        outage(&out[0]).state
    };
    assert_eq!(
        with("Investigating: Service Disruption"),
        State::Investigating
    );
    assert_eq!(with("Identified - Service Degradation"), State::Identified);
    assert_eq!(with("MONITORING Feature Disruption"), State::Monitoring);
    // The entry's body says "The issue is resolved"; without the title
    // prefix the state stays unknown.
    assert_eq!(with("Service Disruption"), State::Unknown);
    assert_eq!(with("Unresolved Service Disruption"), State::Unknown);
    assert_eq!(with("Service Disruption Resolved"), State::Unknown);
}

#[test]
fn fastly_updates_are_grouped_per_incident_and_left_unknown() {
    let out = run(
        "status_feed",
        "service impact",
        &fixture("status_feed_fastly.rss.xml"),
    )
    .unwrap();
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    // Nine items, five incidents, in the feed's order of first appearance.
    assert_eq!(ids, ["379022", "379027", "379030", "379026", "379025"]);
    // Fastly writes no state; "has been fully restored" in the newest
    // Bogota update is not read as a resolution.
    assert!(out.iter().all(|o| outage(o).state == State::Unknown));

    let bogota = &out[2];
    let s = outage(bogota);
    assert_eq!(s.title, "Elevated Errors & Latency for Bogota (BOG)");
    assert_eq!(s.provider, "fastly rss feed");
    // The newest of its four updates stands for the incident.
    assert_eq!(s.update_at, "2026-12-10T03:03:00Z");
    assert_eq!(bogota.published_at.as_deref(), Some("2026-12-10T03:03:00Z"));
    assert_eq!(
        s.url.as_deref(),
        Some("https://www.fastlystatus.com/incident/379030")
    );
    // A maintenance notice dated ahead is carried with its stated date.
    assert_eq!(outage(&out[0]).update_at, "2026-12-15T09:00:00Z");
}

#[test]
fn a_fastly_retrospective_is_not_read_as_a_state() {
    // Fastly titles nine of its 11 December incidents "Retrospective: ...";
    // it documents no such label, so the word states no phase.
    let text = fixture_text("status_feed_fastly.rss.xml").replace(
        "Elevated Errors &amp; Latency for Bogota (BOG)",
        "Retrospective: Impacted Performance in Bogota (BOG)",
    );
    let out = run("status_feed", "service impact", text.as_bytes()).unwrap();
    let bogota = outage(&out[2]);
    assert_eq!(
        bogota.title,
        "Retrospective: Impacted Performance in Bogota (BOG)"
    );
    assert_eq!(bogota.state, State::Unknown);
}

#[test]
fn an_empty_azure_feed_is_an_accepted_document_with_no_incidents() {
    let out = run(
        "status_feed",
        "service impact",
        &fixture("status_feed_azure.rss.xml"),
    )
    .unwrap();
    assert_eq!(out, []);
}

#[test]
fn undated_untitled_and_hostile_feeds_are_refused_whole() {
    let text = fixture_text("status_feed_okta.atom.xml");
    let undated = text.replacen("<updated>2026-12-07T16:31:46.000Z</updated>", "", 1);
    assert_eq!(
        code(run("status_feed", "service impact", undated.as_bytes())),
        "invalid_field"
    );
    let untitled = text.replacen(
        "<title>Resolved Service Disruption</title>",
        "<title></title>",
        1,
    );
    assert_eq!(
        code(run("status_feed", "service impact", untitled.as_bytes())),
        "invalid_field"
    );
    let nameless = text.replacen("<title>Okta Status</title>", "", 1);
    assert_eq!(
        code(run("status_feed", "service impact", nameless.as_bytes())),
        "invalid_field"
    );
    let dtd = format!("<!DOCTYPE feed [<!ENTITY x \"y\">]>{}", &text[38..]);
    assert_eq!(
        code(run("status_feed", "service impact", dtd.as_bytes())),
        "dtd_refused"
    );
    assert_eq!(
        code(run("status_feed", "service impact", b"{\"incidents\": []}")),
        "malformed"
    );
}

#[test]
fn an_item_without_an_incident_path_keeps_its_own_identifier() {
    let text = fixture_text("status_feed_azure.rss.xml").replacen(
        "</lastBuildDate>",
        "</lastBuildDate><item><title>Mitigated - Storage in West Europe</title>\
         <guid isPermaLink=\"false\">TRK-123 ABC</guid>\
         <pubDate>Wed, 09 Dec 2026 12:00:00 Z</pubDate></item>",
        1,
    );
    let out = run("status_feed", "service impact", text.as_bytes()).unwrap();
    assert_eq!(out.len(), 1);
    // A guid with a space is not a plain identifier: it is hashed.
    assert!(
        out[0].record_id.starts_with("sha256:"),
        "{}",
        out[0].record_id
    );
    // "Mitigated" is not one of the four states.
    assert_eq!(outage(&out[0]).state, State::Unknown);
    assert_eq!(outage(&out[0]).url, None);
}

fn aws(text: &str) -> Vec<Observation> {
    run("status_feed", "service impact", text.as_bytes()).unwrap()
}

#[test]
fn the_live_aws_feed_holds_nothing_recent() {
    // The live feed of 10 December 2026: its newest statements are from
    // September, outside the recent window.
    assert_eq!(aws(&fixture_text("status_feed_aws.rss.xml")), []);
}

#[test]
fn aws_statements_group_by_service_and_region_and_state_their_label() {
    let recent = fixture_text("status_feed_aws.rss.xml")
        .replace(
            "Tue, 15 Sep 2026 03:27:10 PDT",
            "Wed, 09 Dec 2026 03:27:10 PST",
        )
        .replace(
            "Tue, 15 Sep 2026 03:22:28 PDT",
            "Wed, 09 Dec 2026 03:22:28 PST",
        )
        .replace(
            "Thu, 30 Apr 2026 00:25:54 PDT",
            "Tue, 08 Dec 2026 00:25:54 PST",
        )
        .replace(
            "Thu, 30 Apr 2026 00:07:11 PDT",
            "Tue, 08 Dec 2026 00:07:11 PST",
        );
    let out = aws(&recent);
    let ids: Vec<&str> = out.iter().map(|o| o.record_id.as_str()).collect();
    // Four statements, two regions; the guid's time is not part of the id.
    assert_eq!(
        ids,
        [
            "multipleservices-me-central-1",
            "multipleservices-me-south-1"
        ]
    );
    let uae = outage(&out[0]);
    assert_eq!(uae.update_at, "2026-12-09T11:27:10Z");
    assert_eq!(uae.provider, "Amazon Web Services Service Status");
    // "Service disruption:" is AWS's label for an event it holds open.
    assert!(out.iter().all(|o| outage(o).state == State::Identified));

    let closed = recent.replacen(
        "Service disruption: Increased Error Rates",
        "Service is operating normally: [RESOLVED] Increased Error Rates",
        1,
    );
    let out = aws(&closed);
    assert_eq!(outage(&out[0]).state, State::Resolved);
    assert_eq!(outage(&out[1]).state, State::Identified);
}

#[test]
fn every_aws_open_label_states_an_open_event_and_nothing_else_does() {
    let recent = fixture_text("status_feed_aws.rss.xml").replace(
        "Tue, 15 Sep 2026 03:27:10 PDT",
        "Wed, 09 Dec 2026 03:27:10 PST",
    );
    let with = |title: &str| {
        let text = recent.replacen("Service disruption: Increased Error Rates", title, 1);
        outage(&aws(&text)[0]).state
    };
    // The labels on the live feed's 38 statements of 11 December.
    assert_eq!(
        with("Service impact: Increased Error Rates"),
        State::Identified
    );
    assert_eq!(
        with("Service degradation: Increased Error Rates"),
        State::Identified
    );
    assert_eq!(
        with("SERVICE DISRUPTION: Increased Error Rates"),
        State::Identified
    );
    // The label must lead the title and end with its colon.
    assert_eq!(
        with("Increased Error Rates: Service disruption"),
        State::Unknown
    );
    assert_eq!(
        with("Service disruptions Increased Error Rates"),
        State::Unknown
    );
    assert_eq!(
        with("Informational message: Increased Error Rates"),
        State::Unknown
    );
}

#[test]
fn a_guid_that_is_not_aws_shaped_is_not_grouped_as_aws() {
    let recent = fixture_text("status_feed_aws.rss.xml")
        .replace(
            "Tue, 15 Sep 2026 03:27:10 PDT",
            "Wed, 09 Dec 2026 03:27:10 PST",
        )
        .replace(
            "Tue, 15 Sep 2026 03:22:28 PDT",
            "Wed, 09 Dec 2026 03:22:28 PST",
        )
        .replace(
            "#multipleservices-me-central-1_1789468030",
            "#multipleservices-me-central-1_17894x8030",
        );
    let out = aws(&recent);
    assert_eq!(out.len(), 2);
    assert_ne!(out[0].record_id, "multipleservices-me-central-1");
    assert_eq!(out[1].record_id, "multipleservices-me-south-1");
}
