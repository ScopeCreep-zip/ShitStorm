//! Network outages placed by country (docs/08): the newsroom asks for the
//! countries IODA relates each network outage on air to, stores IODA's
//! answers, and attaches them to the outage view as answered. A network
//! related to one country can then be placed there; one related to
//! several, or one with no answer, stays without a place.

#[expect(
    dead_code,
    reason = "this binary drives the store; the derivation fixtures serve the others"
)]
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use station_contracts::lookups::{
    NETWORK_COUNTRIES_VERSION, NETWORK_LOOKUPS_PATH, NetworkCountries, NetworkLookups,
};
use station_contracts::observation::*;
use station_contracts::publication::{NetworkCountry, OutageItem, Publication};
use station_newsroom::ingest;
use station_newsroom::publish::{self, NETWORK_COUNTRIES_REFRESH, PublishOutcome};
use station_newsroom::timeutil::{MINUTE, format_rfc3339};
use station_newsroom::{DATABASE_PATH, Store};

fn state_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("network-places-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(ingest::SPOOL_DIR)).unwrap();
    dir
}

/// An IODA network summary as the `ioda` adapter stores it.
fn network(asn: &str, name: &str, received: i64) -> Observation {
    let mut o = obs(
        "ioda",
        &format!("asn:{asn}"),
        received,
        Payload::Outage(Outage {
            incident_id: format!("asn:{asn}"),
            provider: "IODA".into(),
            title: format!("AS{asn} ({name})"),
            state: IncidentState::Unknown,
            components: Vec::new(),
            region_ids: vec![format!("AS{asn}")],
            observed_impact: Some("IODA overall score 16810.1; 2 outage events".into()),
            cause: None,
            url: None,
            update_at: format_rfc3339(received - MINUTE),
        }),
    );
    o.observed_at = Some(format_rfc3339(received - MINUTE));
    seal(o)
}

/// The spool line the `ioda_entities` adapter writes for an answer.
fn answer(asn: &str, countries: &[(&str, &str)], received: i64) -> String {
    serde_json::to_string(&NetworkCountries {
        network_countries_version: NETWORK_COUNTRIES_VERSION,
        source_id: "ioda".into(),
        asn: asn.into(),
        countries: countries
            .iter()
            .map(|(code, name)| NetworkCountry {
                code: (*code).into(),
                name: (*name).into(),
            })
            .collect(),
        received_at: format_rfc3339(received),
    })
    .unwrap()
}

fn spool(state: &Path, name: &str, lines: &[String]) {
    let text: String = lines.iter().flat_map(|l| [l.as_str(), "\n"]).collect();
    fs::write(state.join(ingest::SPOOL_DIR).join(name), text).unwrap();
}

fn publish_at(state: &Path, store: &mut Store, as_of: i64) -> Publication {
    match publish::publish(&config(&["ioda"]), state, store, as_of).unwrap() {
        PublishOutcome::Published(p) => *p,
        other => panic!("unexpectedly {other:?}"),
    }
}

fn wanted(state: &Path) -> Vec<String> {
    let file: NetworkLookups =
        serde_json::from_slice(&fs::read(state.join(NETWORK_LOOKUPS_PATH)).unwrap()).unwrap();
    file.asns
}

fn outage<'p>(p: &'p Publication, code: &str) -> &'p OutageItem {
    p.views
        .outages
        .iter()
        .find(|o| o.entity_code == code)
        .unwrap_or_else(|| panic!("{code}: {:?}", p.views.outages))
}

fn place(item: &OutageItem) -> Option<&str> {
    item.network_country().map(|c| c.code.as_str())
}

#[test]
fn a_network_is_placed_only_in_the_one_country_ioda_relates_it_to() {
    let state = state_dir("placed");
    let mut store = Store::open(&state.join(DATABASE_PATH)).unwrap();
    let t = now();
    let summaries = [
        network("327934", "Tunisie-Telecom", t - 2 * MINUTE),
        network("61317", "ASDETUK", t - 2 * MINUTE),
        network("4773", "MOBILEONELTD-AS-AP", t - 2 * MINUTE),
    ];
    let lines: Vec<String> = summaries
        .iter()
        .map(|o| serde_json::to_string(o).unwrap())
        .collect();
    spool(&state, "a.jsonl", &lines);
    ingest::ingest_spool(&mut store, &state, t).unwrap();

    // Before any answer every network is unknown, and each is asked for.
    let first = publish_at(&state, &mut store, t);
    for code in ["AS327934", "AS61317", "AS4773"] {
        assert!(outage(&first, code).countries.is_empty(), "{code}");
    }
    let mut asked = wanted(&state);
    asked.sort();
    assert_eq!(asked, ["327934", "4773", "61317"]);

    // IODA answers two of them: one country, and several.
    spool(
        &state,
        "b.jsonl",
        &[
            answer("327934", &[("TN", "Tunisia")], t + MINUTE),
            answer(
                "61317",
                &[("BE", "Belgium"), ("GB", "United Kingdom"), ("IT", "Italy")],
                t + MINUTE,
            ),
        ],
    );
    ingest::ingest_spool(&mut store, &state, t + 2 * MINUTE).unwrap();
    let second = publish_at(&state, &mut store, t + 2 * MINUTE);
    let tunisie = outage(&second, "AS327934");
    assert_eq!(place(tunisie), Some("TN"));
    assert_eq!(tunisie.countries[0].name, "Tunisia");
    let asdetuk = outage(&second, "AS61317");
    assert_eq!(asdetuk.countries.len(), 3);
    assert_eq!(place(asdetuk), None, "several countries are no one place");
    let mobileone = outage(&second, "AS4773");
    assert!(mobileone.countries.is_empty(), "no answer stays unknown");
    assert_eq!(place(mobileone), None);
    // Answered networks are not asked again until their answer is old.
    assert_eq!(wanted(&state), ["4773"]);
    let later = t + NETWORK_COUNTRIES_REFRESH;
    let again: Vec<String> = [
        network("327934", "Tunisie-Telecom", later),
        network("61317", "ASDETUK", later),
        network("4773", "MOBILEONELTD-AS-AP", later),
    ]
    .iter()
    .map(|o| serde_json::to_string(o).unwrap())
    .collect();
    spool(&state, "c.jsonl", &again);
    ingest::ingest_spool(&mut store, &state, later + MINUTE).unwrap();
    let third = publish_at(&state, &mut store, later + 2 * MINUTE);
    assert_eq!(
        place(outage(&third, "AS327934")),
        Some("TN"),
        "held while asked again"
    );
    let mut stale = wanted(&state);
    stale.sort();
    assert_eq!(stale, ["327934", "4773", "61317"]);
}

#[test]
fn a_malformed_answer_is_refused_with_its_file() {
    let state = state_dir("refused");
    let mut store = Store::open(&state.join(DATABASE_PATH)).unwrap();
    let t = now();
    let bad = answer("327934", &[("TN", "Tunisia"), ("TN", "Tunisia")], t);
    spool(&state, "a.jsonl", &[bad]);
    let report = ingest::ingest_spool(&mut store, &state, t).unwrap();
    assert_eq!(report.rejected.len(), 1, "{report:?}");
    assert_eq!(report.applied, Vec::<String>::new());
}
