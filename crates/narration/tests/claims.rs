//! What each spoken sentence claims and whom it credits: per-claim
//! attribution, package ecosystems, no filler, grouped conditions, typed
//! defensive actions, product introductions and sentence density.

pub mod common;

use common::*;
use station_contracts::publication::*;
use station_contracts::scene::*;
use station_narration::compile::{MAX_SENTENCE_WORDS, MAX_VALUE_SENTENCES};

fn one_page(product: &str, seconds: u64, body: PageBody, cr: &[&str]) -> Vec<String> {
    let e = env();
    let scenes = vec![scene(product, 0, seconds, body, cr)];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

fn cards(list: Vec<VulnerabilityCard>, cr: &[&str]) -> Vec<String> {
    one_page(
        "vulnerabilities",
        120,
        PageBody::Vulnerabilities { cards: list },
        cr,
    )
}

#[test]
fn a_card_says_what_to_do_only_from_its_credited_guidance_claim() {
    let e = env();
    let said = |claim_credit: &str, on_page: bool| {
        let mut c = card("CVE-2026-12345");
        c.action_claim_id = Some("claim-action".into());
        let body = PageBody::Vulnerabilities { cards: vec![c] };
        let mut s = scene(
            "vulnerabilities",
            0,
            120,
            body,
            &["kev", "epss", "nvd", "owasp"],
        );
        if on_page {
            s.pages[0].claims = vec![PublishedClaim {
                claim_id: "claim-action".into(),
                text: "Apply the vendor update and restrict the management interface. \
                       Guidance: OWASP Cheat Sheet Series 2026."
                    .into(),
                kind: "local".into(),
                verification: "local".into(),
                credit_ids: ids(&[claim_credit]),
            }];
        }
        let scenes = vec![s];
        let p = plan(scenes.clone());
        let cues = run(&e, scenes);
        check_invariants(&e, &p, &cues);
        captions(&cues)
            .into_iter()
            .filter(|t| t.starts_with("What to do"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        said("owasp", true),
        ["What to do: Apply the vendor update and restrict the management interface, says OWASP."]
    );
    assert!(
        said("owasp", false).is_empty(),
        "no claim on the page, no line"
    );
    assert!(
        said("kev", true).is_empty(),
        "only the guidance source backs an action"
    );
}

#[test]
fn each_vulnerability_claim_names_only_its_own_source() {
    let text = cards(vec![card("CVE-2026-12345")], &["kev", "epss", "nvd"]);
    let with = |needle: &str| -> &String {
        text.iter()
            .find(|t| t.contains(needle))
            .unwrap_or_else(|| panic!("{needle} not said: {text:?}"))
    };
    // Catalog listing, date, deadline and ransomware use: CISA only.
    for claim in ["known exploited list", "Fix by", "ransomware"] {
        let t = with(claim);
        assert!(t.contains("CISA"), "{t}");
        assert!(
            !t.contains("FIRST") && !t.contains("NIST"),
            "misattributed: {t}"
        );
    }
    // Probability: FIRST EPSS only. Score: the record that scored it only.
    let t = with("chance of exploitation");
    assert!(
        t.contains("FIRST EPSS") && !t.contains("CISA") && !t.contains("NIST"),
        "{t}"
    );
    let t = with("technical severity");
    assert!(
        t.contains("NIST NVD") && !t.contains("CISA") && !t.contains("FIRST"),
        "{t}"
    );
    // No sentence joins the card's credits.
    assert!(
        text.iter()
            .all(|t| !t.contains(" and FIRST") && !t.contains("CISA and"))
    );

    // A field whose source is not credited is not spoken, even though the
    // card carries the value.
    let text = cards(vec![card("CVE-2026-12345")], &["kev"]);
    let mut kev_only = card("CVE-2026-12345");
    kev_only.credit_ids = ids(&["kev"]);
    let only = cards(vec![kev_only], &["kev"]);
    assert!(
        only.iter()
            .all(|t| !t.contains("probability") && !t.contains("severity")),
        "{only:?}"
    );
    assert!(text.len() >= only.len());

    // Without a KEV credit there is no catalog claim; the lead falls to the
    // probability, credited to FIRST EPSS.
    let mut no_kev = card("CVE-2026-12345");
    no_kev.credit_ids = ids(&["epss"]);
    let text = cards(vec![no_kev], &["epss"]);
    assert_eq!(
        text[1..],
        [
            "FIRST EPSS puts the chance that CVE-2026-12345 is exploited at 3.2 percent over the next thirty days."
        ]
    );

    // Two records that could have scored it: ambiguous, so unspoken. The
    // overflow credits count as the card's sources too.
    let mut two_scorers = card("CVE-2026-12345");
    two_scorers.credit_ids = ids(&["kev", "epss"]);
    two_scorers.overflow_credit_ids = ids(&["nvd", "cve"]);
    let text = cards(vec![two_scorers], &["kev", "epss", "nvd", "cve"]);
    assert!(text.iter().all(|t| !t.contains("severity")), "{text:?}");
    assert!(text.iter().any(|t| t.contains("FIRST EPSS")), "{text:?}");

    // An uncatalogued CVE names its product on the authority of the record.
    let record = VulnerabilityCard {
        cve_id: "CVE-2026-5555".into(),
        vendor: Some("Example".into()),
        product: Some("Gateway".into()),
        credit_ids: ids(&["cve"]),
        ..Default::default()
    };
    assert_eq!(
        cards(vec![record], &["cve"])[1],
        "The CVE Program says CVE-2026-5555 affects Example Gateway."
    );
}

fn patch(vendor: &str, product: &str, fixed: Option<&str>, cr: &[&str]) -> PatchItem {
    PatchItem {
        vendor: vendor.into(),
        product: product.into(),
        advisory_id: "GHSA-xxxx-yyyy-zzzz".into(),
        cve_ids: ids(&["CVE-2026-30001"]),
        fixed_version: fixed.map(Into::into),
        credit_ids: ids(cr),
        ..Default::default()
    }
}

#[test]
fn a_package_ecosystem_is_never_spoken_as_a_vendor() {
    let items = vec![
        patch("pip", "example-bindings", Some("1.4.2"), &["ghsa"]),
        patch("rust", "example-crate", None, &["ghsa"]),
        patch("npm", "left-pad", Some("2.0.0"), &["ghsa"]),
    ];
    let text = one_page("patch", 120, PageBody::Patches { items }, &["ghsa"]);
    assert_eq!(
        text,
        [
            "And now, your extended patch forecast.",
            "Relief for example-bindings, a Python package: the GitHub Advisory Database lists the fix in version 1.4.2.",
            "The GitHub Advisory Database has posted a security advisory for example-crate, a Rust crate.",
            "Relief for left-pad, a JavaScript package: the GitHub Advisory Database lists the fix in version 2.0.0.",
        ]
    );
    for t in &text {
        for vendor in ["pip ", "rust ", "npm "] {
            assert!(!t.contains(vendor), "ecosystem as vendor: {t}");
        }
        assert!(!t.contains("has released"), "{t}");
    }
}

#[test]
fn a_record_with_no_typed_claim_is_not_spoken() {
    let advisory = |cves: &[&str]| AdvisoryItem {
        advisory_id: "a".into(),
        title: "Vendor publishes guidance".into(),
        cve_ids: ids(cves),
        published_unix: None,
        credit_ids: ids(&["kev"]),
        overflow_credit_ids: vec![],
        consumer: None,
    };
    let text = one_page(
        "consumer",
        60,
        PageBody::Advisories {
            items: vec![advisory(&[]), advisory(&[]), advisory(&["CVE-2026-1111"])],
        },
        &["kev"],
    );
    assert_eq!(
        text,
        [
            "Now, the outlook for home users.",
            "CISA has posted an advisory covering CVE-2026-1111.",
        ]
    );
    let text = one_page(
        "news",
        60,
        PageBody::News {
            items: vec![news("A", &[], &["wire"]), news("B", &[], &["daily"])],
        },
        &["wire", "daily"],
    );
    assert_eq!(text, ["And now, from the cyber news desk."]);
    // The same claim twice on a page is said once.
    let text = one_page(
        "news",
        60,
        PageBody::News {
            items: vec![
                news("A", &["CVE-2026-1111"], &["wire"]),
                news("B", &["CVE-2026-1111"], &["wire"]),
            ],
        },
        &["wire"],
    );
    assert_eq!(text.len(), 2, "{text:?}");
}

#[test]
fn an_unknown_audience_is_said_with_its_reason_or_generically_without_one() {
    let unknown = |scope, reason| ScopeAssessment {
        unknown_reason: reason,
        ..row(
            scope,
            CurrentCondition::Unknown,
            ThreatOutlook::Unknown,
            &[],
        )
    };
    let rows = vec![
        unknown(Scope::Consumer, Some(UnknownReason::Stale)),
        unknown(Scope::Enterprise, Some(UnknownReason::Conflict)),
        unknown(Scope::Developer, Some(UnknownReason::Stale)),
        unknown(
            Scope::InternetInfrastructure,
            Some(UnknownReason::IncidentUnconfirmed),
        ),
        unknown(Scope::CriticalInfrastructure, None),
        row(
            Scope::EmergingTechnology,
            CurrentCondition::NoNewReports,
            ThreatOutlook::Unknown,
            &[],
        ),
    ];
    let text = one_page("conditions", 60, PageBody::Conditions { rows }, &[]);
    assert_eq!(
        text,
        [
            "Now, your current cyber conditions.",
            "Calm for emerging technology, with no new reports in the sources PacketWeather monitors.",
            "Visibility poor for internet infrastructure: a provider incident is open with no recent update.",
            "Visibility poor for enterprise organizations: sources disagree.",
            "Visibility poor for consumers and developers: the latest readings are out of date.",
            "Visibility poor for critical infrastructure: not enough current observations to make the call.",
        ]
    );
}

#[test]
fn conditions_group_audiences_by_state_and_attribute_once() {
    let rows = vec![
        row(
            Scope::Consumer,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::Unknown,
            &["radar"],
        ),
        row(
            Scope::Enterprise,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::Watch,
            &["kev"],
        ),
        row(
            Scope::Developer,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::ResearchAdvisory,
            &["kev"],
        ),
        row(
            Scope::CriticalInfrastructure,
            CurrentCondition::Unknown,
            ThreatOutlook::Unknown,
            &[],
        ),
        row(
            Scope::InternetInfrastructure,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::Unknown,
            &["radar"],
        ),
        row(
            Scope::EmergingTechnology,
            CurrentCondition::Unknown,
            ThreatOutlook::Unknown,
            &[],
        ),
    ];
    let text = one_page(
        "conditions",
        60,
        PageBody::Conditions { rows },
        &["radar", "kev"],
    );
    assert_eq!(
        text,
        [
            "Now, your current cyber conditions.",
            "Right now, scattered disruptions for consumers, enterprise organizations, developers and internet infrastructure, going by reports from Cloudflare Radar and CISA.",
            "Looking ahead, a cyber watch for enterprise organizations.",
            "Further out, a disturbance on the horizon for developers.",
            "Visibility poor for critical infrastructure and emerging technology: not covered by monitored sources.",
        ]
    );
    let all = text.join(" ");
    assert_eq!(all.matches("going by reports from").count(), 1);
    assert_eq!(
        all.matches("scattered").count(),
        1,
        "one sentence per state"
    );
}

#[test]
fn the_defensive_action_is_a_sentence_crediting_the_deadline_authority() {
    let e = env();
    let action = |cr: &[&str]| PatchItem {
        vendor: "Example Vendor".into(),
        product: "Example Gateway".into(),
        advisory_id: "CVE-2026-142748".into(),
        cve_ids: ids(&["CVE-2026-142748"]),
        deadline: Some("2026-12-12".into()),
        credit_ids: ids(cr),
        ..Default::default()
    };
    let briefing = |cr: &[&str]| {
        let mut s = scene(
            "briefing",
            0,
            25,
            PageBody::Patches {
                items: vec![action(cr)],
            },
            cr,
        );
        s.pages[0].title = "Defensive action".into();
        let cues = run(&e, vec![s]);
        (captions(&cues), cues)
    };
    let (text, cues) = briefing(&["kev"]);
    assert_eq!(
        text,
        [
            "Due December 12: the fix-by date from CISA for CVE-2026-142748, so apply the vendor's update or mitigation before then."
        ]
    );
    assert_eq!(
        cues[0].spoken,
        "Due December twelfth: the fix-by date from the Cybersecurity and Infrastructure Security Agency for C V E twenty twenty-six, one four two seven four eight, so apply the vendor's update or mitigation before then."
    );
    // A deadline whose authority is not credited is not stated.
    assert!(briefing(&["vendor"]).0.is_empty());
    // Outside the briefing the same item is a patch-outlook sentence.
    let text = one_page(
        "patch",
        60,
        PageBody::Patches {
            items: vec![action(&["kev"])],
        },
        &["kev"],
    );
    assert_eq!(
        text[1],
        "Due December 12: the fix-by date from CISA for CVE-2026-142748 in Example Vendor Example Gateway."
    );
}

#[test]
fn every_product_opens_with_its_introduction_on_its_first_page_only() {
    let e = env();
    let story = || PageBody::News {
        items: vec![news("x", &["CVE-2026-0001"], &["wire"])],
    };
    for (product, body, cr, intro) in [
        (
            "news",
            story(),
            vec!["wire"],
            "And now, from the cyber news desk.",
        ),
        (
            "vulnerabilities",
            PageBody::Vulnerabilities {
                cards: vec![card("CVE-2026-12345")],
            },
            vec!["kev", "epss", "nvd"],
            "Now, the vulnerability board.",
        ),
        (
            "patch",
            PageBody::Patches {
                items: vec![patch("pip", "x", Some("1.0"), &["ghsa"])],
            },
            vec!["ghsa"],
            "And now, your extended patch forecast.",
        ),
        (
            "conditions",
            PageBody::Conditions {
                rows: vec![row(
                    Scope::Consumer,
                    CurrentCondition::NoNewReports,
                    ThreatOutlook::Unknown,
                    &[],
                )],
            },
            vec![],
            "Now, your current cyber conditions.",
        ),
        (
            "up-next",
            PageBody::UpNext {
                entries: vec![UpNextEntry {
                    title: "News desk".into(),
                    starts_in_seconds: 9,
                }],
            },
            vec![],
            "Coming up next on PacketWeather.",
        ),
    ] {
        let s = multi_page(product, 40, vec![(body.clone(), &cr[..]), (body, &cr[..])]);
        let cues = run(&e, vec![s]);
        let first: Vec<&SpeechCue> = cues
            .iter()
            .filter(|c| c.start_sample < 40 * 48_000)
            .collect();
        assert_eq!(first[0].caption, intro, "{product}");
        assert!(first.len() > 1, "{product}: intro alone");
        assert!(
            cues.iter().filter(|c| c.caption == intro).count() == 1,
            "{product}: intro repeated"
        );
    }
    // Security on the 8s: its own opening, then one introduction per part.
    let conditions = || PageBody::Conditions {
        rows: vec![row(
            Scope::Consumer,
            CurrentCondition::LocalizedIncident,
            ThreatOutlook::Unknown,
            &["radar"],
        )],
    };
    let s = multi_page(
        "briefing",
        20,
        vec![
            (
                PageBody::Ident {
                    tagline: "t".into(),
                },
                &[][..],
            ),
            (conditions(), &["radar"][..]),
            (conditions(), &["radar"][..]),
        ],
    );
    let text = captions(&run(&e, vec![s]));
    assert_eq!(
        text[0],
        "This is Security on the 8s. Here's a look at your local cyber forecast."
    );
    assert_eq!(text[1], "First, your current cyber conditions.");
    assert!(
        text.contains(&"Once again, your current cyber conditions.".to_string()),
        "{text:?}"
    );
}

#[test]
fn sentences_are_short_and_pages_carry_few_of_them() {
    let e = env();
    let many: Vec<VulnerabilityCard> = (1..=6).map(|i| card(&format!("CVE-2026-{i:04}"))).collect();
    let scenes = vec![scene(
        "vulnerabilities",
        0,
        600,
        PageBody::Vulnerabilities { cards: many },
        &["kev", "epss", "nvd"],
    )];
    let cues = run(&e, scenes);
    let values = cues
        .iter()
        .filter(|c| c.template_ids[0] != "vulnerabilities.intro")
        .count();
    assert_eq!(values, MAX_VALUE_SENTENCES);
    for c in &cues {
        let words = full_caption(c).split_whitespace().count();
        assert!(words <= MAX_SENTENCE_WORDS, "{words}: {}", full_caption(c));
    }
    // Six audiences in one state is still one sentence within the bound.
    let rows = Scope::ALL
        .iter()
        .map(|s| {
            row(
                *s,
                CurrentCondition::LocalizedIncident,
                ThreatOutlook::Unknown,
                &["radar", "kev", "ioda"],
            )
        })
        .collect();
    let text = one_page(
        "conditions",
        60,
        PageBody::Conditions { rows },
        &["radar", "kev", "ioda"],
    );
    assert_eq!(text.len(), 2, "{text:?}");
}

#[test]
fn a_local_forecast_is_said_as_shown_and_closes_with_its_sources() {
    let line = |text: &str, credit: &[&str]| ForecastLine {
        text: text.into(),
        credit_ids: ids(credit),
        evidence_ids: vec![],
    };
    let page = |lines| LocalForecast {
        periods: vec![ForecastPeriod {
            label: "Tonight".into(),
            lines,
        }],
    };
    let forecast = page(vec![
        line("A cyber watch for enterprise organizations.", &["kev"]),
        line(
            "Scattered disruptions for internet infrastructure.",
            &["radar", "kev"],
        ),
        line("Visibility poor for developers: sources disagree.", &[]),
    ]);
    let text = one_page(
        "conditions",
        60,
        PageBody::LocalForecast { forecast },
        &["kev", "radar"],
    );
    assert_eq!(
        text,
        [
            "Now, your current cyber conditions.",
            "A cyber watch for enterprise organizations.",
            "Scattered disruptions for internet infrastructure.",
            "Visibility poor for developers: sources disagree.",
            "That forecast is from CISA and Cloudflare Radar.",
        ]
    );

    // Nothing on the page rests on a source: no closing attribution.
    let forecast = page(vec![line(
        "Visibility poor for developers: sources disagree.",
        &[],
    )]);
    let text = one_page("conditions", 60, PageBody::LocalForecast { forecast }, &[]);
    assert!(
        text.iter().all(|t| !t.contains("forecast is from")),
        "{text:?}"
    );
}
