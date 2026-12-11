//! A delivery that changes nothing on air makes no revision (docs/08
//! "Revision churn"): IODA's next five-minute window over the same drop and
//! a 304 receipt only refresh stamps. A new outage, a resolved one and a
//! new KEV entry still publish, and so does the refresh before
//! `valid_until`.

#[expect(
    dead_code,
    reason = "these tests run the loop; the derivation fixtures serve others"
)]
mod common;
#[expect(
    dead_code,
    reason = "these tests deliver through the runner's own spool pass, not the helper's ingest"
)]
mod pipeline;

use std::fs;

use common::*;
use pipeline::Pipeline;
use station_contracts::observation::*;
use station_newsroom::runner::Runner;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE, format_rfc3339};
use station_newsroom::{Config, ingest, publish, rules};

/// IODA's summary of a drop in `code` as the poll at `poll` states it:
/// the window is the hour before the poll (docs/08 "IODA").
fn measured(code: &str, poll: i64) -> Observation {
    let mut o = obs(
        "ioda",
        &format!("country:{code}"),
        poll,
        Payload::Outage(Outage {
            incident_id: format!("country:{code}"),
            provider: "IODA".into(),
            title: code.into(),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec![code.into()],
            observed_impact: Some(format!(
                "IODA overall score 1.5; 1 outage event; window {} to {}",
                format_rfc3339(poll - HOUR),
                format_rfc3339(poll)
            )),
            cause: None,
            url: None,
            update_at: format_rfc3339(poll),
        }),
    );
    o.observed_at = Some(format_rfc3339(poll));
    seal(o)
}

/// A reported outage in `code`, as Cloudflare Radar states it at `at`.
fn reported(code: &str, state: IncidentState, at: i64) -> Observation {
    let mut o = obs(
        "radar",
        &format!("radar:{code}"),
        at,
        Payload::Outage(Outage {
            incident_id: format!("radar:{code}"),
            provider: "Cloudflare Radar".into(),
            title: code.into(),
            state,
            components: Vec::new(),
            region_ids: vec![code.into()],
            observed_impact: None,
            cause: None,
            url: None,
            update_at: format_rfc3339(at),
        }),
    );
    o.event_at = Some(format_rfc3339(at - HOUR));
    o.observed_at = Some(format_rfc3339(at));
    seal(o)
}

/// The newsroom loop over a state directory, delivering through the spool.
struct Loop {
    cfg: Config,
    p: Pipeline,
    runner: Runner,
    files: usize,
}

impl Loop {
    fn new(name: &str) -> Self {
        Loop {
            cfg: config(&["ioda", "radar", "kev"]),
            p: Pipeline::new(name),
            runner: Runner::default(),
            files: 0,
        }
    }

    fn spool(&mut self, observations: &[Observation]) {
        self.files += 1;
        let text: String = observations
            .iter()
            .map(|o| serde_json::to_string(o).unwrap() + "\n")
            .collect();
        let name = format!("{:04}.jsonl", self.files);
        fs::write(self.p.state.join(ingest::SPOOL_DIR).join(name), text).unwrap();
    }

    fn not_modified(&mut self, source: &str, at: i64) {
        self.files += 1;
        let id = format!("{source}-{:04}-notmodified", self.files);
        let record = ReceiptRecord {
            locator: None,
            record_version: RECEIPT_RECORD_VERSION,
            source_id: source.into(),
            receipt_id: id.clone(),
            retrieved_at: format_rfc3339(at),
            outcome: CheckOutcome::NotModified,
            http_status: 304,
            sha256: None,
            observations: Some(0),
            parser_version: Some("station-parsers/test".into()),
        };
        let name = format!("{id}{}", ingest::RECEIPT_SUFFIX);
        fs::write(
            self.p.state.join(ingest::SPOOL_DIR).join(name),
            serde_json::to_vec(&record).unwrap(),
        )
        .unwrap();
    }

    /// One pass at `at`; the revision on air afterwards.
    fn step(&mut self, at: i64) -> u64 {
        self.runner
            .step(&self.cfg, &self.p.state, &mut self.p.store, at)
            .unwrap();
        let on_air = publish::read_current(&self.p.state).unwrap().unwrap();
        assert_eq!(
            self.p.store.latest_revision().unwrap(),
            on_air.revision,
            "the files follow the record"
        );
        on_air.revision
    }
}

#[test]
fn a_moving_window_and_a_304_make_no_revision() {
    let t = now();
    let mut l = Loop::new("churn-quiet");
    l.spool(&[
        measured("TN", t - MINUTE),
        kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
    ]);
    let first = l.step(t);

    // IODA's next polls: the same drop, a later window; KEV answers 304.
    for poll in [t + 4 * MINUTE, t + 9 * MINUTE] {
        l.spool(&[measured("TN", poll)]);
        l.not_modified("kev", poll);
        assert_eq!(l.step(poll + MINUTE), first, "poll at {poll}");
    }
}

#[test]
fn a_new_outage_a_resolved_one_and_a_new_kev_entry_publish() {
    let t = now();
    let mut l = Loop::new("churn-changes");
    l.spool(&[
        measured("TN", t - MINUTE),
        reported("DE", IncidentState::Investigating, t - MINUTE),
        kev("CVE-2026-0001", t - DAY, t - MINUTE, None),
    ]);
    let mut on_air = l.step(t);

    l.spool(&[
        measured("TN", t + 4 * MINUTE),
        measured("BW", t + 4 * MINUTE),
    ]);
    let next = l.step(t + 5 * MINUTE);
    assert_eq!(next, on_air + 1, "a new measured drop");
    on_air = next;

    l.spool(&[reported("DE", IncidentState::Resolved, t + 6 * MINUTE)]);
    let next = l.step(t + 7 * MINUTE);
    assert_eq!(next, on_air + 1, "a resolved outage");
    let ended = publish::read_current(&l.p.state).unwrap().unwrap();
    assert!(
        ended
            .views
            .outages
            .iter()
            .any(|o| o.entity_code == "DE" && !o.ongoing)
    );
    on_air = next;

    l.spool(&[kev("CVE-2026-0002", t, t + 8 * MINUTE, None)]);
    assert_eq!(l.step(t + 9 * MINUTE), on_air + 1, "a new KEV entry");
}

#[test]
fn the_publication_on_air_is_refreshed_before_it_lapses() {
    let t = now();
    let mut l = Loop::new("churn-refresh");
    l.spool(&[measured("TN", t - MINUTE)]);
    let first = l.step(t);
    let due = t + rules::PUBLICATION_VALIDITY - rules::REFRESH_MARGIN;

    l.spool(&[measured("TN", due - 2 * MINUTE)]);
    assert_eq!(l.step(due - MINUTE), first);
    assert_eq!(l.step(due), first + 1);
    let refreshed = publish::read_current(&l.p.state).unwrap().unwrap();
    assert_eq!(
        refreshed.valid_until_unix,
        due + rules::PUBLICATION_VALIDITY
    );
    // The refresh carries the newest window.
    assert_eq!(
        refreshed.views.outages[0].window_end_unix,
        Some(due - 2 * MINUTE)
    );
}
