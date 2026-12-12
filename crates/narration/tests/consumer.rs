//! The consumer page: each advisory by its title claim, which names what
//! is affected and the issuer, then what a home user should do. Guidance from a source the vocabulary names for an
//! action is credited to it; the station's reviewed library text is said as
//! the station's own advice and never credited to the issuer.

pub mod common;

use common::*;
use station_contracts::publication::PublishedClaim;
use station_contracts::scene::{ConsumerItem, PageBody};

fn action(text: &str, kind: &str, credit: &str) -> PublishedClaim {
    PublishedClaim {
        claim_id: format!("claim-{credit}"),
        text: text.into(),
        kind: kind.into(),
        verification: kind.into(),
        credit_ids: ids(&[credit]),
    }
}

fn item(cve_ids: &[&str], actions: Vec<PublishedClaim>) -> ConsumerItem {
    ConsumerItem {
        display: None,
        advisory_id: "ADV-1".into(),
        title: "On the radar for Windows PCs: a security advisory from Acme PSIRT.".into(),
        body: vec!["The advisory covers CVE-2026-12345.".into()],
        actions,
        cve_ids: ids(cve_ids),
        published_unix: Some(1_796_774_000),
        credit_ids: ids(&["vendor", "library", "owasp"]),
        issuer_credit_ids: ids(&["vendor"]),
    }
}

fn said(items: Vec<ConsumerItem>) -> Vec<String> {
    let e = env();
    let body = PageBody::ConsumerAdvisories { items };
    let cr = ["vendor", "library", "owasp"];
    let scenes = vec![scene("consumer", 0, 60, body, &cr)];
    let p = plan(scenes.clone());
    let cues = run(&e, scenes);
    check_invariants(&e, &p, &cues);
    captions(&cues)
}

fn advice(text: Vec<String>) -> Vec<String> {
    text.into_iter()
        .filter(|t| t.starts_with("What to do") || t.starts_with("Our advice"))
        .collect()
}

#[test]
fn the_station_advice_and_the_guidance_follow_their_advisory() {
    let text = said(vec![item(
        &["CVE-2026-12345"],
        vec![
            action(
                "Install the latest Windows updates from Settings, then restart.",
                "local",
                "library",
            ),
            action(
                "Install apps only from the official store. Guidance: OWASP MASVS 2.1.",
                "local",
                "owasp",
            ),
        ],
    )]);
    let i = text
        .iter()
        .position(|t| t == "On the radar for Windows PCs: a security advisory from Acme PSIRT.")
        .unwrap_or_else(|| panic!("{text:?}"));
    assert_eq!(
        text[i + 1..i + 3],
        [
            "Our advice: Install the latest Windows updates from Settings, then restart.",
            "What to do: Install apps only from the official store, says OWASP.",
        ]
    );
}

#[test]
fn an_action_is_never_credited_to_the_issuer() {
    let issuer_credited = action("Install the latest system update.", "external", "vendor");
    assert_eq!(
        advice(said(vec![item(&["CVE-2026-12345"], vec![issuer_credited])])),
        Vec::<String>::new()
    );
}

#[test]
fn an_action_without_its_advisory_sentence_is_unsaid() {
    let library = action("Install the latest system update.", "local", "library");
    let untitled = ConsumerItem {
        title: String::new(),
        ..item(&[], vec![library])
    };
    assert_eq!(advice(said(vec![untitled])), Vec::<String>::new());
}

/// Live, the JPCERT/CC Acrobat advisory names no CVE, so only the
/// introduction aired; and "Microsoft MSRC has posted an advisory covering
/// CVE-2026-145712." never said what it was for (owner review).
#[test]
fn an_advisory_names_what_it_affects_with_or_without_a_cve() {
    for cves in [&["CVE-2026-12345"][..], &[]] {
        let library = action("Install the latest Windows updates.", "local", "library");
        let text = said(vec![item(cves, vec![library])]);
        assert_eq!(
            text[1..],
            [
                "On the radar for Windows PCs: a security advisory from Acme PSIRT.",
                "Our advice: Install the latest Windows updates.",
            ],
            "{cves:?}"
        );
    }
}
