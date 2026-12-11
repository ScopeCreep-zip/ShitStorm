//! The history pages are spoken as shown (docs/08 "History pages"): the
//! period introduced once, the displayed names in the displayed order, no
//! figure the page does not show, the station record attributed to the
//! station, and the retrospective label closing the period's last page.

pub mod common;

use common::*;
use station_contracts::publication::*;
use station_contracts::scene::*;

fn page(period: Period, subject: HistorySubject) -> PageBody {
    PageBody::History {
        page: HistoryPage {
            period,
            from: "2026-11-10".into(),
            to: "2026-12-09".into(),
            subject,
        },
    }
}

fn named(name: &str, current: u32, prior: Option<u32>) -> Named {
    Named {
        name: name.into(),
        current,
        prior,
    }
}

fn month_vendors() -> PageBody {
    page(
        Period::Month,
        HistorySubject::Vendors {
            total: 48,
            prior_total: Some(34),
            rows: vec![
                named("Mitel", 5, Some(0)),
                named("Microsoft", 4, Some(1)),
                named("Cisco", 3, Some(2)),
            ],
            ransomware: 2,
        },
    )
}

fn month_records() -> PageBody {
    page(
        Period::Month,
        HistorySubject::Records {
            records: vec![KevRecord {
                unit: RecordUnit::Month,
                records_from: "2021-12-01".into(),
                launch: "2021-11-03".into(),
                start: "2022-03-01".into(),
                count: 226,
            }],
            total: 48,
            leader: Some(named("Mitel", 5, Some(0))),
        },
    )
}

fn spoken(bodies: Vec<(PageBody, &[&str])>) -> Vec<String> {
    let e = env();
    let scenes = vec![multi_page("trends", 30, bodies)];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

#[test]
fn a_period_is_introduced_once_said_in_order_and_closed_as_retrospective() {
    let text = spoken(vec![
        (month_vendors(), &["kev"]),
        (month_records(), &["kev"]),
    ]);
    assert_eq!(
        text,
        // The history feature's own turn opens with its period, not the
        // chart's "weekly cyber trends" (docs/08 "History feature").
        [
            "Now, a look back at the past month.",
            "CISA logged 48 new known exploited listings over the last 30 days.",
            "Mitel led with 5, then Microsoft with 4.",
            "The most listings CISA added in one month remains 226, in March 2022.",
            "This is a record of the past, not a prediction.",
        ]
    );
    // The prior total (34) and the ransomware share are not said: the
    // first is not on the page, the second stays on screen.
    assert!(
        text.iter()
            .all(|t| !t.contains("34") && !t.contains("ransomware"))
    );
}

#[test]
fn the_station_record_is_the_stations_own_and_says_when_it_began() {
    let station = |recorded_days, held| {
        page(
            Period::Week,
            HistorySubject::Station {
                scope: Scope::Consumer,
                recorded_days,
                window_days: 7,
                from: "2026-12-10".into(),
                held,
            },
        )
    };
    let begin = spoken(vec![(station(0, Vec::new()), &[])]);
    assert_eq!(
        &begin[1..],
        [
            "Station records begin on December 10, 2026.",
            "This is a record of the past, not a prediction.",
        ]
    );
    let held = vec![
        ConditionTime {
            condition: Some(CurrentCondition::NoNewReports),
            tenths: 21,
        },
        ConditionTime {
            condition: None,
            tenths: 2,
        },
    ];
    let recorded = spoken(vec![(station(3, held), &[])]);
    assert_eq!(
        recorded[1],
        "PacketWeather's own record: over the last 3 days, consumers spent 2.1 days at no new reports."
    );
}

#[test]
fn deadlines_name_their_leading_vendor_and_the_agencies_they_bind() {
    let text = spoken(vec![(
        page(
            Period::Week,
            HistorySubject::Deadlines {
                total: 6,
                prior_total: Some(18),
                rows: vec![named("Ping Identity", 2, Some(0))],
            },
        ),
        &["kev"],
    )]);
    // The period introduction gives way to the fact in a 30 s page.
    assert!(
        text.iter().any(|t| t
            == "Deadlines for U.S. federal agencies fell due on 6 catalog listings over the last 7 days, Ping Identity the most with 2, according to CISA."),
        "{text:?}"
    );
}
