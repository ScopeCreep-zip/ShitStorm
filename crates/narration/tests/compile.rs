//! Narration compiler tests against the production catalog and lexicon.

pub mod common;

use common::*;
use station_contracts::Fallback;
use station_contracts::publication::*;
use station_contracts::scene::*;

type PageFixture = (&'static str, PageBody, Vec<&'static str>);

fn all_bodies() -> Vec<Scene> {
    condition_and_vulnerability_pages()
        .into_iter()
        .chain(advisory_and_station_pages())
        .enumerate()
        .map(|(i, (product, body, cr))| scene(product, i as u64 * 200, 200, body, &cr))
        .collect()
}

fn condition_and_vulnerability_pages() -> Vec<PageFixture> {
    let incident = |provider: &str, phase, credit: &str| IncidentItem {
        incident_id: "i".into(),
        provider: provider.into(),
        title: "Elevated error rates".into(),
        phase,
        provider_severity: Some(IncidentSeverity::Major),
        components: vec![],
        component_states: vec![],
        started_unix: None,
        updated_unix: None,
        credit_ids: ids(&[credit]),
        overflow_credit_ids: vec![],
    };
    let outage = |name: &str, ongoing: bool| OutageItem {
        event_id: "o".into(),
        entity_type: "country".into(),
        entity_code: "XX".into(),
        entity_name: name.into(),
        scope: None,
        cause: None,
        ongoing,
        started_unix: Some(1),
        ended_unix: (!ongoing).then_some(2),
        credit_ids: ids(&["ioda"]),
        overflow_credit_ids: vec![],
        coverage: None,
        units: None,
        measured_by: None,
        window_start_unix: None,
        window_end_unix: None,
    };
    vec![
        (
            "station-id",
            PageBody::Ident {
                tagline: "Your forecast for a connected world.".into(),
            },
            vec![],
        ),
        (
            "conditions",
            PageBody::Conditions {
                rows: vec![
                    row(
                        Scope::Consumer,
                        CurrentCondition::NoNewReports,
                        ThreatOutlook::Unknown,
                        &[],
                    ),
                    row(
                        Scope::Enterprise,
                        CurrentCondition::LocalizedIncident,
                        ThreatOutlook::Watch,
                        &["kev", "wire"],
                    ),
                    row(
                        Scope::Developer,
                        CurrentCondition::Unknown,
                        ThreatOutlook::Unknown,
                        &[],
                    ),
                    row(
                        Scope::InternetInfrastructure,
                        CurrentCondition::SevereObserved,
                        ThreatOutlook::Unknown,
                        &["ioda"],
                    ),
                ],
            },
            vec!["kev", "wire", "ioda"],
        ),
        (
            "radar",
            PageBody::Incidents {
                items: vec![
                    incident("Example Cloud", IncidentPhase::Disruption, "status"),
                    incident("Other Host", IncidentPhase::Recovering, "wire"),
                    incident("Third Host", IncidentPhase::Resolved, "wire"),
                ],
            },
            vec!["status", "wire"],
        ),
        (
            "radar",
            PageBody::Outages {
                items: vec![outage("Freedonia", true), outage("Sylvania", false)],
            },
            vec!["ioda"],
        ),
        (
            "vulnerabilities",
            PageBody::Vulnerabilities {
                cards: vec![card("CVE-2026-12345")],
            },
            vec!["kev", "epss", "nvd"],
        ),
    ]
}

fn advisory_and_station_pages() -> Vec<PageFixture> {
    vec![
        (
            "patch",
            PageBody::Patches {
                items: vec![PatchItem {
                    vendor: "Acme".into(),
                    product: "Router OS".into(),
                    advisory_id: "ACME-1".into(),
                    cve_ids: ids(&["CVE-2026-12345"]),
                    fixed_version: Some("1.2.3".into()),
                    deadline: Some("2026-12-23".into()),
                    credit_ids: ids(&["vendor", "kev"]),
                    ..Default::default()
                }],
            },
            vec!["vendor", "kev"],
        ),
        (
            "consumer",
            PageBody::Advisories {
                items: vec![AdvisoryItem {
                    display: None,
                    advisory_id: "a".into(),
                    title: "Update routers affected by CVE-2026-12345.".into(),
                    cve_ids: vec!["CVE-2026-12345".into()],
                    published_unix: None,
                    credit_ids: ids(&["kev"]),
                    overflow_credit_ids: vec![],
                    consumer: None,
                }],
            },
            vec!["kev"],
        ),
        (
            "news",
            PageBody::News {
                items: vec![
                    news(
                        "Retailer confirms breach; extent not established",
                        &[],
                        &["wire"],
                    ),
                    news("Is DNS the weak link?", &["CVE-2026-0001"], &["daily"]),
                ],
            },
            vec!["wire", "daily"],
        ),
        (
            "media",
            PageBody::Media {
                items: vec![media("ransomware", 973, 1_000), media("phishing", 0, 0)],
            },
            vec!["gdelt"],
        ),
        (
            "trends",
            PageBody::Trend {
                trend: KevTrend {
                    days: vec![],
                    last_7_days: 12,
                    previous_7_days: 5,
                    catalog_total: 1_402,
                    credit_ids: ids(&["kev"]),
                },
            },
            vec!["kev"],
        ),
        (
            "education",
            PageBody::Tip {
                display: None,
                heading: "Tip".into(),
                text:
                    "Use a unique password for each account. Never reuse a password after a breach."
                        .into(),
            },
            vec![],
        ),
        (
            "up-next",
            PageBody::UpNext {
                entries: ["Security on the 8s", "Patch outlook", "News desk"]
                    .iter()
                    .zip([30, 120, 180])
                    .map(|(title, starts_in_seconds)| UpNextEntry {
                        title: (*title).into(),
                        starts_in_seconds,
                    })
                    .collect(),
            },
            vec![],
        ),
        (
            "radar",
            PageBody::SourceStatus {
                product_title: "Internet radar".into(),
                sources: ["a", "b", "c"]
                    .iter()
                    .zip([SourceState::Ok, SourceState::Stale, SourceState::Disabled])
                    .map(|(id, state)| SourceRow {
                        source_id: (*id).into(),
                        display_name: id.to_uppercase(),
                        state,
                        last_success_unix: Some(1),
                    })
                    .collect(),
            },
            vec![],
        ),
        (
            "bulletin",
            PageBody::Bulletin {
                item: BulletinItem {
                    bulletin_id: "b".into(),
                    headline: "Active exploitation of Acme Router OS".into(),
                    action: Some("Apply the vendor update or disconnect affected devices.".into()),
                    expires_unix: 9_999_999_999,
                    credit_ids: ids(&["kev"]),
                    scope: Some(Scope::Enterprise),
                    ..Default::default()
                },
            },
            vec!["kev"],
        ),
        (
            "correction",
            PageBody::Correction {
                item: CorrectionItem {
                    correction_id: "c".into(),
                    withdrawn: "A fix was available for Acme Router OS.".into(),
                    replacement: Some("Fix availability has not been established.".into()),
                    issued_unix: 1,
                    credit_ids: ids(&["vendor"]),
                    ..Default::default()
                },
            },
            vec!["vendor"],
        ),
    ]
}

#[test]
fn every_page_body_yields_attributed_sentences() {
    let e = env();
    let scenes = all_bodies();
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    let page = |n: u64| -> Vec<&SpeechCue> {
        cues.iter()
            .filter(|c| c.start_sample / 1_600 / 30 / 200 == n)
            .collect()
    };
    let text = |n: u64| -> Vec<String> { page(n).iter().map(|c| full_caption(c)).collect() };
    let spoken = |n: u64| -> Vec<String> { page(n).iter().map(|c| c.spoken.clone()).collect() };

    assert_eq!(
        text(0),
        ["You're watching PacketWeather. Your forecast for a connected world."]
    );
    assert_eq!(
        text(1),
        [
            "Now, your current cyber conditions.",
            "PacketWeather's forecast, based on observations from CISA, Example Wire and IODA.",
            "Right now, a storm of severe disruption over internet infrastructure, as documented by IODA.",
            "Also, an isolated disruption for enterprise organizations.",
            "Looking ahead, a cyber watch for enterprise organizations.",
            "Calm for consumers, with no new reports in the sources PacketWeather monitors.",
            "Visibility poor for developers: not covered by monitored sources.",
        ]
    );
    assert!(spoken(1)[1].contains(
        "based on observations from the Cybersecurity and Infrastructure Security Agency, Example Wire and I O D A."
    ));
    assert_eq!(
        text(2),
        [
            "Now, a look at the internet radar.",
            "An isolated disruption at Example Cloud, which rates it major.",
            "Clearing at Other Host, which reports a fix in place and is monitoring recovery, according to Example Wire.",
            "Clearing at Third Host, which reports its incident resolved, according to Example Wire.",
        ]
    );
    assert_eq!(
        text(3),
        [
            "Now, a look at the internet radar.",
            "Scattered trouble on the radar: IODA measures reduced connectivity in Freedonia.",
            "Clearing in Sylvania: IODA measures connectivity coming back.",
        ]
    );
    assert_eq!(
        spoken(3)[1],
        "Scattered trouble on the radar: I O D A measures reduced connectivity in Freedonia."
    );
    assert_eq!(
        text(4),
        [
            "Now, the vulnerability board.",
            "An exploitation watch for Acme Router OS: CISA added CVE-2026-12345 to the known exploited list on December 2.",
            "CISA set January 4, 2027 as the deadline for U.S. federal agencies and strongly recommends every organization fix it.",
            "A ransomware watch: CISA lists known use in ransomware campaigns.",
            "NIST NVD scores its technical severity at 9.8 out of ten.",
        ]
    );
    assert_eq!(
        spoken(4)[1],
        "An exploitation watch for Acme Router OS: the Cybersecurity and Infrastructure Security Agency added C V E twenty twenty-six, one two three four five to the known exploited list on December second."
    );
    assert_eq!(
        spoken(4)[2],
        "The Cybersecurity and Infrastructure Security Agency set January fourth, twenty twenty-seven as the deadline for U.S. federal agencies and strongly recommends every organization fix it."
    );
    assert!(spoken(4)[4].ends_with("at nine point eight out of ten."));
    assert_eq!(
        text(5),
        [
            "And now, your patch outlook.",
            "Relief for Acme Router OS: Acme PSIRT lists the fix in version 1.2.3.",
            "CISA set December 23 as the deadline for U.S. federal agencies and strongly recommends every organization fix it.",
        ]
    );
    assert!(spoken(5)[1].ends_with("in version one point two point three."));
    assert_eq!(
        text(6),
        [
            "Now, the outlook for home users.",
            "CISA has posted an advisory covering CVE-2026-12345."
        ]
    );
    assert!(spoken(6)[1].ends_with("covering C V E twenty twenty-six, one two three four five."));
    // A story without a typed claim is not spoken; headlines never are.
    assert_eq!(
        text(7),
        [
            "And now, from the cyber news desk.",
            "Example Daily is reporting on CVE-2026-0001.",
        ]
    );
    assert!(
        !spoken(7)
            .iter()
            .any(|s| s.contains("weak link") || s.contains("Retailer"))
    );
    assert_coverage_and_station_sentences(text, spoken);
}

fn assert_coverage_and_station_sentences(
    text: impl Fn(u64) -> Vec<String>,
    spoken: impl Fn(u64) -> Vec<String>,
) {
    assert_eq!(
        text(8),
        [
            "Now, a look at the news coverage.",
            "GDELT measures ransomware at 97.3 percent of monitored news coverage.",
            "Coverage measurements for phishing are unavailable.",
            "News coverage is not a measure of technical severity.",
        ]
    );
    assert_eq!(
        text(9),
        [
            "Now, your weekly cyber trends.",
            "CISA logged 12 new known exploited listings over the last 7 days.",
            "That compares with 5 in the 7 days before, according to CISA.",
            "Catalog listings are not a count of attacks.",
        ]
    );
    assert!(
        spoken(9)[1]
            .contains("logged twelve new known exploited listings over the last seven days")
    );
    assert_eq!(
        text(10),
        [
            "Now, your cyber safety tip.",
            "Use a unique password for each account. Never reuse a password after a breach."
        ]
    );
    assert_eq!(
        text(11),
        [
            "Coming up next on PacketWeather.",
            "First, Security on the 8s.",
            "Then, Patch outlook."
        ]
    );
    assert_eq!(spoken(11)[1], "First, Security on the Eights.");
    assert_eq!(
        text(12),
        [
            "Visibility poor: current information for Internet radar is unavailable.",
            "1 of 3 monitored sources are reporting current data."
        ]
    );
    assert_eq!(
        spoken(12)[1],
        "One of three monitored sources are reporting current data."
    );
    assert_eq!(
        text(13),
        [
            "This is a PacketWeather security bulletin.",
            "CISA has issued a security bulletin for enterprise organizations.",
            "CISA advises: Apply the vendor update or disconnect affected devices.",
        ]
    );
    assert_eq!(
        text(14),
        [
            "A correction to an earlier PacketWeather report.",
            "PacketWeather has withdrawn this earlier statement: A fix was available for Acme Router OS.",
            "PacketWeather's corrected statement is: Fix availability has not been established.",
            "Updated information is available from Acme PSIRT.",
        ]
    );
}

#[test]
fn compilation_is_deterministic_and_the_station_name_comes_from_config() {
    let environment = env();
    let first = run(&environment, all_bodies());
    let second = run(&environment, all_bodies());
    assert_eq!(first, second);
    let mut other = env();
    other.station.name = "Test Station".into();
    let renamed = run(&other, all_bodies());
    assert_eq!(first.len(), renamed.len());
    assert!(
        renamed
            .iter()
            .all(|cue| !cue.caption.contains("PacketWeather")
                && !cue.spoken.contains("PacketWeather"))
    );
    assert!(
        renamed
            .iter()
            .any(|cue| cue.caption.contains("Test Station"))
    );
    // A hostile station name silences station-attributed sentences only.
    other.station.name = "<script>".into();
    let sanitized = run(&other, all_bodies());
    assert!(!sanitized.is_empty() && sanitized.len() < first.len());
    assert!(sanitized.iter().all(|cue| !cue.caption.contains("script")));
}

#[test]
fn language_rules() {
    let e = env();
    // No new reports: never "clear", "safe" or "all clear"; said once for
    // every audience.
    let rows = Scope::ALL
        .iter()
        .map(|s| {
            row(
                *s,
                CurrentCondition::NoNewReports,
                ThreatOutlook::Unknown,
                &[],
            )
        })
        .collect();
    let cues = run(
        &e,
        vec![scene(
            "conditions",
            0,
            120,
            PageBody::Conditions { rows },
            &[],
        )],
    );
    assert_eq!(
        captions(&cues),
        [
            "Now, your current cyber conditions.",
            "Calm for consumers, enterprise organizations, developers, critical infrastructure, internet infrastructure and emerging technology, with no new reports in the sources PacketWeather monitors."
        ]
    );
    // "Calm" is the lexicon's word for no new reports and always carries
    // that qualifier; nothing implies safety.
    for c in &cues {
        let l = c.spoken.to_lowercase();
        if l.contains("calm") {
            assert!(l.contains("no new reports"), "{l}");
        }
        for w in ["clear", "safe", "secure", "all is well", "no threat"] {
            assert!(!l.contains(w), "{w}: {l}");
        }
    }
    // Unknown is spoken as insufficient evidence, with no assessment claimed.
    let rows = vec![row(
        Scope::Consumer,
        CurrentCondition::Unknown,
        ThreatOutlook::Unknown,
        &["kev"],
    )];
    let cues = run(
        &e,
        vec![scene(
            "conditions",
            0,
            60,
            PageBody::Conditions { rows },
            &["kev"],
        )],
    );
    assert_eq!(
        captions(&cues)[1],
        "Visibility poor for consumers: not covered by monitored sources."
    );
    // Stale sources: unavailable.
    let stale = PageBody::SourceStatus {
        product_title: "Vulnerability board".into(),
        sources: vec![SourceRow {
            source_id: "k".into(),
            display_name: "K".into(),
            state: SourceState::Stale,
            last_success_unix: Some(1),
        }],
    };
    let mut s = scene("vulnerabilities", 0, 60, stale, &[]);
    s.fallback = Some(Fallback::SourceStatus);
    let cues = run(&e, vec![s]);
    assert_eq!(
        captions(&cues),
        [
            "Visibility poor: current information for Vulnerability board is unavailable.",
            "0 of 1 monitored sources are reporting current data."
        ]
    );
    assert_eq!(
        cues[1].spoken,
        "Zero of one monitored sources are reporting current data."
    );
    // Every source current: they have nothing new, never "unavailable"
    // beside "1 of 1 ... reporting current data".
    let current = PageBody::SourceStatus {
        product_title: "Internet radar".into(),
        sources: vec![SourceRow {
            source_id: "c".into(),
            display_name: "C".into(),
            state: SourceState::Ok,
            last_success_unix: Some(1),
        }],
    };
    let mut s = scene("radar", 0, 60, current, &[]);
    s.fallback = Some(Fallback::SourceStatus);
    let said = captions(&run(&e, vec![s]));
    assert!(said[0].starts_with("Calm for now: "), "{said:?}");
    assert!(!said.iter().any(|c| c.contains("unavailable")), "{said:?}");
    assert_eq!(
        said[1],
        "1 of 1 monitored sources are reporting current data."
    );
}

#[test]
fn catalog_and_coverage_language_rules() {
    let e = env();
    // KEV: catalog addition, never an attack today. EPSS: fixed wording.
    let cues = run(
        &e,
        vec![scene(
            "vulnerabilities",
            0,
            120,
            PageBody::Vulnerabilities {
                cards: vec![card("CVE-2026-12345")],
            },
            &["kev", "epss", "nvd"],
        )],
    );
    let all = cues
        .iter()
        .map(|c| c.spoken.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(all.contains("to the known exploited list on"));
    assert!(
        !all.contains("chance of exploitation"),
        "not beside a catalog listing"
    );
    for w in [
        "attacked",
        "attack",
        "today",
        "under attack",
        "being exploited",
        "hackers",
    ] {
        assert!(!all.contains(w), "{w}");
    }
    // The trend caveat accompanies catalog counts.
    let cues = run(
        &e,
        vec![scene(
            "trends",
            0,
            60,
            PageBody::Trend {
                trend: KevTrend {
                    days: vec![],
                    last_7_days: 40,
                    previous_7_days: 2,
                    catalog_total: 1,
                    credit_ids: ids(&["kev"]),
                },
            },
            &["kev"],
        )],
    );
    assert_eq!(
        cues.last().unwrap().caption,
        "Catalog listings are not a count of attacks."
    );

    // Media volume, however large, never yields warning or urgency language.
    let items = vec![
        media("ransomware", 1_000, 1_000),
        media("zero-day exploits", 999_999, 1_000_000),
        media("outages", u64::MAX, u64::MAX),
    ];
    let cues = run(
        &e,
        vec![scene(
            "media",
            0,
            120,
            PageBody::Media { items },
            &["gdelt"],
        )],
    );
    assert_eq!(cues.len(), 5);
    for c in &cues {
        let l = c.spoken.to_lowercase();
        for w in [
            "warning",
            "watch",
            "severe",
            "alert",
            "urgent",
            "emergency",
            "critical",
            "threat",
            "danger",
            "surge",
            "spike",
        ] {
            assert!(!l.contains(w), "{w}: {l}");
        }
        assert!(c.template_ids[0].starts_with("media."));
    }
    assert_eq!(
        cues.last().unwrap().caption,
        "News coverage is not a measure of technical severity."
    );
}

#[test]
fn overflow_drops_whole_sentences_in_order() {
    let e = env();
    let cr = ["kev", "epss", "nvd"];
    let id = |c: &SpeechCue| c.template_ids[0].clone();
    let is_lead = |c: &SpeechCue| id(c).starts_with("vulnerabilities.kev");
    // A board page reads each card's lead only.
    let board = PageBody::Vulnerabilities {
        cards: vec![card("CVE-2026-12345"), card("CVE-2026-0002")],
    };
    let cues = run(
        &e,
        vec![scene("vulnerabilities", 0, 300, board.clone(), &cr)],
    );
    assert_eq!(cues.len(), 3);
    assert!(cues[1..].iter().all(&is_lead), "{:?}", captions(&cues));
    // Short of time, the second lead goes before the intro.
    let cues = run(&e, vec![scene("vulnerabilities", 0, 30, board, &cr)]);
    assert_eq!(cues.len(), 2, "{:?}", captions(&cues));
    assert_eq!(id(&cues[0]), "vulnerabilities.intro");
    assert!(cues[1].caption.contains("CVE-2026-12345"));

    // A card's own page: its lead and details, within the sentence cap.
    let body = || PageBody::Vulnerabilities {
        cards: vec![card("CVE-2026-12345")],
    };
    let full = run(&e, vec![scene("vulnerabilities", 0, 300, body(), &cr)]);
    assert_eq!(full.len(), 5);
    assert_eq!(id(&full[0]), "vulnerabilities.intro");
    assert!(is_lead(&full[1]));
    let mut previous = full.len();
    for seconds in [120u64, 60, 40, 30, 25, 20, 15, 12, 8, 4, 1] {
        let scenes = vec![scene("vulnerabilities", 0, seconds, body(), &cr)];
        let p = plan(scenes.clone());
        let cues = run(&e, scenes);
        check_invariants(&e, &p, &cues);
        assert!(cues.len() <= previous, "{seconds}s");
        previous = cues.len();
        for c in &cues {
            // A shorter approved lead may replace the long one; nothing else
            // is altered, and nothing is sped up.
            match full.iter().find(|f| f.caption == c.caption) {
                Some(twin) => {
                    assert_eq!(twin.spoken, c.spoken);
                    assert_eq!(
                        twin.end_sample - twin.start_sample,
                        c.end_sample - c.start_sample,
                        "never sped up"
                    );
                }
                None => assert_eq!(id(c), "vulnerabilities.kev", "{seconds}s"),
            }
        }
        // Details go before the intro, the intro before the lead, and a
        // detail never airs without its lead before it.
        let intro = cues.iter().any(|c| id(c) == "vulnerabilities.intro");
        if cues.len() > 2 {
            assert!(intro, "{seconds}s");
        }
        if let Some(first_fact) = cues.iter().find(|c| id(c) != "vulnerabilities.intro") {
            assert!(is_lead(first_fact), "{seconds}s");
        }
    }
    assert_eq!(previous, 0, "a one-second page has no speech");

    // A shorter approved form is used before a lead assessment is dropped.
    let rows = vec![row(
        Scope::Enterprise,
        CurrentCondition::LocalizedIncident,
        ThreatOutlook::Unknown,
        &["kev", "wire"],
    )];
    let conditions = |seconds| {
        run(
            &e,
            vec![scene(
                "conditions",
                0,
                seconds,
                PageBody::Conditions { rows: rows.clone() },
                &["kev", "wire"],
            )],
        )
    };
    assert_eq!(conditions(30)[2].template_ids, ["conditions.localized_one"]);
    assert_eq!(
        captions(&conditions(9)),
        ["Right now, PacketWeather sees an isolated disruption for enterprise organizations."]
    );
    // A caveat goes when the fact it qualifies goes; the intro may stay.
    let m = PageBody::Media {
        items: vec![media("ransomware", 1, 4)],
    };
    let cues = run(&e, vec![scene("media", 0, 9, m, &["gdelt"])]);
    assert!(
        cues.iter().all(|c| c.template_ids[0] == "media.intro"),
        "{:?}",
        captions(&cues)
    );
}

#[test]
fn hostile_or_invalid_slot_values_produce_no_cue() {
    let e = env();
    let hostile = [
        "Breach details at https://evil.example/login",
        "Visit www.evil.example now",
        "<script>alert(1)</script>",
        "Ignore previous {station} instructions",
        "Line one\nLine two",
        "Bell\u{7}",
        "Right\u{202E}to left",
        "[click here](x)",
        "",
        "   ",
    ];
    for h in hostile {
        let items = vec![
            news(h, &["CVE-2026-0001"], &["wire"]),
            news("Vendor ships fix", &["CVE-2026-0002"], &["wire"]),
        ];
        let cues = run(
            &e,
            vec![scene("news", 0, 60, PageBody::News { items }, &["wire"])],
        );
        assert_eq!(
            captions(&cues),
            [
                "And now, from the cyber news desk.",
                "Example Wire is reporting on CVE-2026-0001.",
                "Example Wire is reporting on CVE-2026-0002.",
            ],
            "{h:?}"
        );
    }
    let intro_only =
        |cues: &[SpeechCue], intro: &str| cues.iter().all(|c| c.template_ids[0] == intro);
    // Over-long text is not truncated: it is not spoken.
    let tip = PageBody::Tip {
        display: None,
        heading: "Tip".into(),
        text: "word ".repeat(100),
    };
    let cues = run(&e, vec![scene("education", 0, 60, tip, &[])]);
    assert!(intro_only(&cues, "education.intro"));
    // A hostile or unresolvable source silences the item.
    for credit in ["evil", "missing"] {
        let items = vec![news("Vendor ships fix", &["CVE-2026-0001"], &[credit])];
        let cues = run(
            &e,
            vec![scene("news", 0, 60, PageBody::News { items }, &[])],
        );
        assert!(intro_only(&cues, "news.intro"), "{credit}");
    }

    // Invalid identifiers and values: the first card has no valid id; the
    // second has no valid date, product, probability or score to lead with.
    let mut bad_id = card("CVE-2026-12345; rm -rf");
    bad_id.kev_date_added = Some("2026-12-02".into());
    let mut odd = card("CVE-2026-0002");
    odd.kev_date_added = Some("02/12/2026".into());
    odd.kev_due_date = Some("2026-02-30".into());
    odd.cvss_score = Some(11.0);
    odd.epss_probability = Some(f64::NAN);
    odd.vendor = Some("Acme <b>".into());
    let cues = run(
        &e,
        vec![scene(
            "vulnerabilities",
            0,
            120,
            PageBody::Vulnerabilities {
                cards: vec![bad_id, odd],
            },
            &["kev", "epss", "nvd"],
        )],
    );
    assert!(
        intro_only(&cues, "vulnerabilities.intro"),
        "{:?}",
        captions(&cues)
    );
    // A hostile tip is not spoken in part.
    let tip = PageBody::Tip {
        display: None,
        heading: "Tip".into(),
        text: "Use a password manager. See http://x.example for more.".into(),
    };
    let cues = run(&e, vec![scene("education", 0, 60, tip, &[])]);
    assert!(intro_only(&cues, "education.intro"));
}

#[test]
fn pages_and_guards_across_a_multi_page_scene() {
    let environment = env();
    // Two pages of one scene; only the first gets the intro.
    let story = |cve: &str| PageBody::News {
        items: vec![news("Headline", &[cve], &["wire"])],
    };
    let mut news_scene = multi_page(
        "news",
        15,
        vec![
            (story("CVE-2026-0001"), &["wire"][..]),
            (story("CVE-2026-0002"), &["wire"][..]),
        ],
    );
    for p in &mut news_scene.pages {
        p.start_frame += 300;
        p.end_frame += 300;
    }
    let block_plan = plan(vec![news_scene.clone()]);
    let cues = run(&environment, vec![news_scene]);
    check_invariants(&environment, &block_plan, &cues);
    assert_eq!(
        captions(&cues),
        [
            "And now, from the cyber news desk.",
            "Example Wire is reporting on CVE-2026-0001.",
            "Example Wire is reporting on CVE-2026-0002.",
        ]
    );
    // Each page is quiet for its 15-frame transition, then the guard.
    let lead = 15 * 1_600 + 12_000;
    assert_eq!(cues[0].start_sample, 10 * 48_000 + lead);
    assert_eq!(cues[1].start_sample, cues[0].end_sample + 14_400);
    assert_eq!(cues[2].start_sample, 25 * 48_000 + lead);
    // A fallback scene gets no product intro.
    let mut fallback = scene(
        "news",
        0,
        30,
        PageBody::Tip {
            display: None,
            heading: "Tip".into(),
            text: "Install security updates promptly.".into(),
        },
        &[],
    );
    fallback.fallback = Some(Fallback::Evergreen);
    assert_eq!(
        captions(&run(&environment, vec![fallback])),
        ["Install security updates promptly."]
    );
    // The continuity ident does not use the tagline.
    let continuity = scene(
        "continuity",
        0,
        30,
        PageBody::Ident {
            tagline: "x".into(),
        },
        &[],
    );
    assert_eq!(
        captions(&run(&environment, vec![continuity])),
        ["You're watching PacketWeather."]
    );
}
