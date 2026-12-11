//! Narration catalog tests: the production catalog's declarations and the
//! validator's rejection of drift.

use std::path::{Path, PathBuf};

use station_narration::{Attribution, Catalog};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn vocabulary() -> Vec<u8> {
    std::fs::read(root().join("production/narration/vocabulary.json")).unwrap()
}

#[test]
fn catalog_declarations_are_exact() {
    let bytes = std::fs::read(root().join(station_narration::CATALOG_PATH)).unwrap();
    let catalog = Catalog::from_bytes(&bytes, &vocabulary()).expect("catalog validates");
    assert_eq!(catalog.len(), 162);
    // Independent check of the declarations against the raw JSON.
    let raw: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let families: Vec<&str> = raw
        .as_object()
        .unwrap()
        .keys()
        .map(std::string::String::as_str)
        .collect();
    let mut expected = vec![
        "station-id",
        "conditions",
        "radar",
        "vulnerabilities",
        "patch",
        "consumer",
        "news",
        "feature",
        "up-next",
        "briefing",
        "continuity",
        "media",
        "trends",
        "regional",
        "education",
        "bulletin",
        "correction",
        "fallback",
    ];
    expected.sort_unstable();
    assert_eq!(families, expected, "the 17 product families plus fallback");
    for (family, list) in raw.as_object().unwrap() {
        for t in list.as_array().unwrap() {
            let text = t["text"].as_str().unwrap();
            let id = t["id"].as_str().unwrap();
            assert!(id.starts_with(&format!("{family}.")));
            let mut slots: Vec<String> = Vec::new();
            let mut rest = text;
            while let Some(a) = rest.find('{') {
                let b = rest[a..].find('}').expect("closing brace") + a;
                slots.push(rest[a + 1..b].to_string());
                rest = &rest[b + 1..];
            }
            slots.sort();
            slots.dedup();
            let mut fields: Vec<String> = t["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap().to_string())
                .collect();
            fields.sort();
            assert_eq!(
                slots, fields,
                "{id}: every slot declared and every field used"
            );
            // The station name is a slot, never literal text.
            assert!(
                !text.contains("PacketWeather"),
                "{id} hard-codes the station name"
            );
            let sourced = slots.iter().any(|s| s == "source" || s == "sources");
            match t["attribution"].as_str().unwrap() {
                "source" => assert!(sourced, "{id}"),
                "station" => assert!(slots.iter().any(|s| s == "station"), "{id}"),
                "none" => assert!(!sourced, "{id}"),
                other => panic!("{id}: unknown attribution {other}"),
            }
        }
    }
    assert_catalog_ids(&catalog);
    assert_no_filler(&catalog);

    // Templates that state what a named third party said or measured are sourced.
    for t in catalog.iter() {
        let text = t.text.to_lowercase();
        if [
            "according to",
            " reports ",
            " advises",
            "published by",
            "measured by",
            "observations from",
            "reports from",
            "draws on",
        ]
        .iter()
        .any(|m| text.contains(m))
        {
            assert_ne!(
                t.attribution,
                Attribution::None,
                "{} states a sourced fact without a source",
                t.id
            );
        }
    }
}

fn assert_catalog_ids(catalog: &Catalog) {
    // Every pre-existing id is still present, and the new states exist.
    for id in [
        "station-id.ident",
        "station-id.hour",
        "conditions.intro",
        "conditions.no_harm",
        "conditions.localized",
        "conditions.severe",
        "conditions.unknown",
        "conditions.watch",
        "conditions.migration",
        "conditions.strategic",
        "radar.intro",
        "radar.outage",
        "radar.network_outage",
        "radar.recovery",
        "radar.unknown",
        "vulnerabilities.intro",
        "vulnerabilities.kev",
        "vulnerabilities.severity",
        "vulnerabilities.epss",
        "patch.intro",
        "patch.deadline",
        "patch.unknown",
        "consumer.intro",
        "consumer.phishing",
        "consumer.update",
        "consumer.scope",
        "news.intro",
        "news.report",
        "news.confirmed",
        "news.unverified",
        "feature.intro",
        "feature.strategic",
        "feature.research",
        "up-next.briefing",
        "up-next.next",
        "briefing.intro",
        "briefing.scope",
        "briefing.no_harm",
        "continuity.ident",
        "continuity.return",
        "media.intro",
        "media.share",
        "media.caveat",
        "trends.intro",
        "trends.kev",
        "trends.caveat",
        "regional.intro",
        "regional.observed",
        "regional.unknown",
        "education.intro",
        "education.password",
        "education.verify",
        "bulletin.intro",
        "bulletin.warning",
        "bulletin.action",
        "bulletin.disruption",
        "correction.intro",
        "correction.withdraw",
        "correction.revised",
        "fallback.unavailable",
        "fallback.stale",
        "fallback.silent",
        // Added.
        "conditions.recovering",
        "conditions.no_new_reports",
        "conditions.research_advisory",
        "conditions.scoped_warning",
        "conditions.severe_warning",
        "vulnerabilities.ransomware",
        "vulnerabilities.deadline",
        "radar.provider_incident",
        "news.cve",
        "consumer.advisory_cve",
        "consumer.advice",
        "up-next.intro",
        "briefing.action_cve",
    ] {
        assert!(catalog.get(id).is_some(), "{id} missing");
    }
}

#[test]
fn catalog_validation_rejects_drift() {
    let vocabulary = vocabulary();
    let bad = |json: &str| {
        Catalog::from_bytes(json.as_bytes(), &vocabulary)
            .unwrap_err()
            .join("; ")
    };
    assert!(bad(r#"{"news":[{"id":"news.a","text":"{source} says {x}.","fields":["source"],"attribution":"source","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#).contains("not declared"));
    assert!(bad(r#"{"news":[{"id":"news.a","text":"{source} says.","fields":["source","x"],"attribution":"source","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#).contains("not used"));
    assert!(
        bad(
            r#"{"news":[{"id":"news.a","text":"It happened.","fields":[],"attribution":"source","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#
        )
        .contains("attribution")
    );
    assert!(bad(r#"{"news":[{"id":"news.a","text":"{source} says.","fields":["source"],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#).contains("attribution"));
    assert!(
        bad(r#"{"news":[{"id":"other.a","text":"Hello.","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#)
            .contains("family")
    );
    assert!(
        bad(
            r#"{"news":[{"id":"news.a","text":"Broken {slot.","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#
        )
        .contains("unmatched")
    );
    assert!(bad(r#"{"news":[{"id":"news.a","text":"Hi.","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"},{"id":"news.a","text":"Hi.","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"}]}"#).contains("duplicate"));
    assert!(
        bad(
            r#"{"news":[{"id":"news.a","text":"Hi.","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text","extra":1}]}"#
        )
        .contains("unknown field")
    );
}

/// A sourced sentence whose only slot is the source must still state a
/// claim. The ones that do are reviewed here by id; "{source} has published
/// a new report" and "{source} issued a security advisory" say nothing and
/// must never come back.
fn assert_no_filler(catalog: &Catalog) {
    let claim_bearing = [
        "vulnerabilities.ransomware",
        "vulnerabilities.fix_available",
        "radar.provider_incident_unrated_direct",
        "radar.provider_recovering_direct",
        "radar.provider_resolved_direct",
        "correction.revised",
        "conditions.migration",
        // Attributes the Local Forecast lines just said (their own text
        // carries no source); it names exactly the sources behind them.
        "conditions.forecast_sources",
        "conditions.forecast_sources_also",
    ];
    for t in catalog.iter() {
        let only_source = t
            .slots()
            .iter()
            .all(|s| matches!(*s, "source" | "sources" | "station"));
        if t.attribution == Attribution::Source && only_source {
            assert!(
                claim_bearing.contains(&t.id.as_str()),
                "{} names a source but states no claim: {}",
                t.id,
                t.text
            );
        }
    }
    for gone in [
        "news.story",
        "news.stories",
        "consumer.advisory",
        "consumer.advisories",
        "patch.available",
    ] {
        assert!(catalog.get(gone).is_none(), "{gone} is filler");
    }
}

#[test]
fn product_introductions_use_the_forecaster_cadence() {
    let bytes = std::fs::read(root().join(station_narration::CATALOG_PATH)).unwrap();
    let catalog = Catalog::from_bytes(&bytes, &vocabulary()).unwrap();
    for (id, text) in [
        ("conditions.intro", "Now, your current cyber conditions."),
        ("radar.intro", "Now, a look at the internet radar."),
        ("vulnerabilities.intro", "Now, the vulnerability board."),
        ("conditions.local_forecast", "Here is your local forecast."),
        ("patch.intro", "And now, your patch outlook."),
        ("patch.extended_forecast", "Now, the extended forecast."),
        ("consumer.intro", "Now, the outlook for home users."),
        ("news.intro", "And now, from the cyber news desk."),
        ("up-next.intro", "Coming up next on {station}."),
        (
            "briefing.intro",
            "This is Security on the 8s. Here's a look at your local cyber forecast.",
        ),
        ("station-id.ident", "You're watching {station}. {tagline}"),
    ] {
        assert_eq!(catalog.get(id).map(|t| t.text.as_str()), Some(text), "{id}");
    }
}

#[test]
fn vocabulary_maps_ecosystems_and_claim_sources() {
    use station_narration::Vocabulary;
    use station_narration::vocabulary::Claim;
    let v = Vocabulary::from_bytes(&vocabulary()).unwrap();
    assert_eq!(v.ecosystem("pip"), Some("Python package"));
    assert_eq!(v.ecosystem("npm"), Some("JavaScript package"));
    assert_eq!(v.ecosystem("rust"), Some("Rust crate"));
    assert_eq!(v.ecosystem("crates.io"), Some("Rust crate"));
    assert_eq!(v.ecosystem("Microsoft"), None);
    assert!(v.supports(Claim::KnownExploitation, "kev"));
    assert!(!v.supports(Claim::KnownExploitation, "epss"));
    assert!(v.supports(Claim::Probability, "epss"));
    assert!(!v.supports(Claim::Severity, "kev"));
    assert!(
        Vocabulary::from_bytes(br#"{"version":1,"claim_sources":{},"definite_article":[],"ecosystems":{"pip":"<b>"},"note":""}"#)
            .is_err()
    );
}
