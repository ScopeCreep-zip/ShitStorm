//! The forecast lexicon: the shipped file validates, and the validator
//! refuses every way a weather word could outrun its evidence.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use station_contracts::publication::{CurrentCondition, ThreatOutlook};
use station_narration::forecast::{SHIPPED_FORECAST_LEXICON, UNKNOWN_ORDER, word_problems};
use station_narration::{Catalog, Evidence, ForecastLexicon, SkyClass};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped() -> Value {
    serde_json::from_str(SHIPPED_FORECAST_LEXICON).unwrap()
}

/// The validator's complaints about the shipped file with one change.
fn problems(edit: impl FnOnce(&mut Value)) -> String {
    let mut v = shipped();
    edit(&mut v);
    match ForecastLexicon::from_bytes(v.to_string().as_bytes()) {
        Ok(_) => String::new(),
        Err(e) => e.join("; "),
    }
}

#[test]
fn the_shipped_lexicon_validates_and_matches_the_file_on_disk() {
    let on_disk =
        std::fs::read_to_string(root().join(station_narration::forecast::FORECAST_LEXICON_PATH))
            .unwrap();
    assert_eq!(on_disk, SHIPPED_FORECAST_LEXICON);
    let lexicon = ForecastLexicon::from_bytes(on_disk.as_bytes()).expect("validates");
    assert_eq!(lexicon.rule_id, "forecast-lexicon-1");
    // A strong word appears only with its level.
    assert_eq!(lexicon.outlook(ThreatOutlook::Watch).class, SkyClass::Watch);
    assert_eq!(
        lexicon.outlook(ThreatOutlook::ScopedWarning).class,
        SkyClass::Warning
    );
    assert_eq!(
        lexicon.current(CurrentCondition::Unknown, false).class,
        SkyClass::Unknown
    );
    assert_eq!(
        lexicon.current(CurrentCondition::Recovering, false).class,
        SkyClass::Clearing
    );
    for c in [
        CurrentCondition::NoNewReports,
        CurrentCondition::NoWidespreadHarmEstablished,
        CurrentCondition::LocalizedIncident,
    ] {
        let phrase = &lexicon.current(c, false).phrase;
        assert!(
            !phrase.contains("storm") && !phrase.contains("warning"),
            "{phrase}"
        );
    }
}

#[test]
fn a_level_mapped_to_a_stronger_class_is_rejected() {
    assert_eq!(problems(|_| {}), "");
    let p = problems(|v| v["outlook"]["watch"]["class"] = json!("warning"));
    assert!(
        p.contains("outlook.watch: class Warning is stronger"),
        "{p}"
    );
    let p = problems(|v| v["outlook"]["research_advisory"]["class"] = json!("storm"));
    assert!(p.contains("outlook.research_advisory: class Storm"), "{p}");
    let p = problems(|v| v["evidence"]["kev_added"]["class"] = json!("storm"));
    assert!(p.contains("evidence.KevAdded: class Storm"), "{p}");
    // A weaker class is allowed: understatement needs no new evidence.
    let p = problems(|v| {
        v["outlook"]["scoped_warning"] =
            json!({"class": "watch", "phrase": "a cyber watch for {scope}"});
    });
    assert_eq!(p, "");
}

#[test]
fn unknown_and_clearing_say_only_what_they_are() {
    // Missing evidence is never calm, and calm is never "visibility poor".
    let p = problems(|v| {
        v["current"]["unknown"] = json!({"class": "calm", "phrase": "calm for {scope}"});
    });
    assert!(p.contains("current.unknown: class Calm"), "{p}");
    let p = problems(|v| {
        v["current"]["no_new_reports"] =
            json!({"class": "unknown", "phrase": "visibility poor for {scope}"});
    });
    assert!(p.contains("current.no_new_reports: class Unknown"), "{p}");
    // Clearing needs recovery evidence.
    let p = problems(|v| {
        v["current"]["no_new_reports"] =
            json!({"class": "clearing", "phrase": "clearing for {scope}"});
    });
    assert!(p.contains("current.no_new_reports: class Clearing"), "{p}");
    let p = problems(|v| {
        v["current"]["recovering"]["phrase"] = json!("calm again for {scope}");
    });
    assert!(
        p.contains("`calm`, reserved for Calm, under Clearing"),
        "{p}"
    );
}

#[test]
fn a_strong_word_needs_its_class() {
    let p = problems(|v| v["outlook"]["watch"]["phrase"] = json!("a storm watch for {scope}"));
    assert!(
        p.contains("`storm`, reserved for Storm, under Watch"),
        "{p}"
    );
    let p = problems(|v| {
        v["outlook"]["research_advisory"]["phrase"] = json!("a warning on the horizon for {scope}");
    });
    assert!(p.contains("`warning`, reserved for Warning"), "{p}");
    let p = problems(|v| v["classes"]["watch"]["label"] = json!("SEVERE WATCH"));
    assert!(p.contains("classes.Watch.label"), "{p}");
}

#[test]
fn safety_and_global_reach_are_never_said() {
    for phrase in [
        "all clear for {scope}",
        "safe for {scope}",
        "calm for {scope} and worldwide",
    ] {
        let p = problems(|v| v["current"]["no_new_reports"]["phrase"] = json!(phrase));
        assert!(p.contains("which no evidence can support"), "{phrase}: {p}");
    }
}

#[test]
fn every_phrase_names_its_scope_or_subject() {
    let p = problems(|v| {
        v["current"]["severe_observed"]["phrase"] = json!("a storm of severe disruption");
    });
    assert!(p.contains("current.severe_observed: slots []"), "{p}");
    let p = problems(|v| {
        v["evidence"]["epss"]["phrase"] = json!("a chance of exploitation for {subject}");
    });
    assert!(p.contains("evidence.Epss: slots"), "{p}");
    let p = problems(|v| {
        v["current"]["no_new_reports"]["phrase"] = json!("calm for {scope} and {scope}");
    });
    assert!(p.contains("each slot is used once"), "{p}");
    let p = problems(|v| {
        v["current"].as_object_mut().unwrap().remove("recovering");
    });
    assert!(p.contains("current.recovering: missing"), "{p}");
    let p =
        problems(|v| v["outlook"]["imminent"] = json!({"class": "watch", "phrase": "x {scope}"}));
    assert!(p.contains("outlook.imminent: not a level"), "{p}");
}

#[test]
fn a_catalog_template_with_an_unbound_weather_word_is_rejected() {
    let vocabulary = std::fs::read(root().join("production/narration/vocabulary.json")).unwrap();
    let template = |id: &str, text: &str| {
        format!(
            r#"{{"news":[{{"id":"{id}","text":"{text}","fields":[],"attribution":"none","authorization":"reviewed_local","dynamic_binding":"fixed text"}}]}}"#
        )
    };
    let err = Catalog::from_bytes(
        template("news.a", "A storm is brewing.").as_bytes(),
        &vocabulary,
    )
    .unwrap_err()
    .join("; ");
    assert!(err.contains("news.a: uses `storm`"), "{err}");
    let err = Catalog::from_bytes(
        template("news.a", "Skies are clear.").as_bytes(),
        &vocabulary,
    )
    .unwrap_err()
    .join("; ");
    assert!(err.contains("`clear`"), "{err}");
    // "watching" is not "watch": words match whole.
    assert!(
        Catalog::from_bytes(template("news.a", "Keep watching.").as_bytes(), &vocabulary).is_ok()
    );
}

#[test]
fn every_catalog_binding_is_live_and_uses_its_class() {
    let catalog = Catalog::load(&root().join(station_narration::CATALOG_PATH)).unwrap();
    let lexicon = ForecastLexicon::builtin();
    for id in lexicon.bound_ids() {
        let template = catalog
            .get(id)
            .unwrap_or_else(|| panic!("{id} is bound but not in the catalog"));
        let class = lexicon.binding(id).unwrap();
        // Unbinding the template must make its text fail: the binding is
        // what licenses a word in it.
        let unbound = word_problems(&template.text, None);
        assert!(
            !unbound.is_empty(),
            "{id} is bound to {class:?} but uses no weather word"
        );
        assert_eq!(
            word_problems(&template.text, Some(class)),
            Vec::<String>::new()
        );
    }
}

#[test]
fn each_class_has_its_own_sky_and_an_acquired_fallback_icon() {
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root().join("assets/manifest.json")).unwrap())
            .unwrap();
    let acquired: BTreeSet<&str> = manifest
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    let lexicon = ForecastLexicon::builtin();
    let mut skies = BTreeSet::new();
    for class in SkyClass::ALL {
        let style = lexicon.style(class);
        assert!(acquired.contains(style.fallback_icon.as_str()), "{class:?}");
        assert!(skies.insert(style.sky.clone()), "{class:?} shares a sky");
    }
    // Unknown never looks like calm (research note: CAP-style unknown).
    let (unknown, calm) = (
        lexicon.style(SkyClass::Unknown),
        lexicon.style(SkyClass::Calm),
    );
    assert_ne!(unknown.fallback_icon, calm.fallback_icon);
    assert_ne!(unknown.label, calm.label);
}

#[test]
fn evidence_phrases_fill_their_slots() {
    let lexicon = ForecastLexicon::builtin();
    let epss = lexicon
        .evidence(Evidence::Epss)
        .fill(&[("percent", "34"), ("subject", "Ping Identity PingIDM")]);
    assert_eq!(
        epss,
        "FIRST estimates a 34 percent chance of exploitation activity for Ping Identity PingIDM in the next 30 days"
    );
    assert!(!epss.contains('{'));
}

#[test]
fn each_unknown_reason_is_said_as_unknown_with_its_scope() {
    let lexicon = ForecastLexicon::builtin();
    assert!(lexicon.unknown_reason(None).is_none());
    let mut said = BTreeSet::new();
    for reason in UNKNOWN_ORDER {
        let r = lexicon.unknown_reason(Some(reason)).unwrap();
        assert_eq!(r.phrase.class, SkyClass::Unknown);
        assert!(r.phrase.phrase.starts_with("visibility poor for {scope}: "));
        said.insert(r.phrase.phrase.clone());
    }
    assert_eq!(said.len(), UNKNOWN_ORDER.len(), "each reason says why");

    let p = problems(|v| v["unknown_reasons"]["stale"]["class"] = json!("calm"));
    assert!(
        p.contains(
            "unknown_reasons.Stale: class Calm is stronger than or outside the allowed Unknown"
        ),
        "{p}"
    );
    let p = problems(|v| {
        v["unknown_reasons"]["conflict"]["phrase"] = json!("visibility poor: sources disagree");
    });
    assert!(
        p.contains("unknown_reasons.Conflict: slots [], wanted [\"scope\"]"),
        "{p}"
    );
    let p = problems(|v| v["unknown_reasons"]["no_coverage"]["figure"] = json!("All clear"));
    assert!(p.contains("unknown_reasons.NoCoverage.figure"), "{p}");
    let p = problems(|v| {
        v["unknown_reasons"]
            .as_object_mut()
            .unwrap()
            .remove("incident_unconfirmed");
    });
    assert!(
        p.contains("unknown_reasons.IncidentUnconfirmed: missing"),
        "{p}"
    );
    let p = problems(|v| v["unknown_reasons"]["outage"] = v["unknown_reasons"]["stale"].clone());
    assert!(
        p.contains("forecast lexicon:"),
        "an unknown reason is refused: {p}"
    );
}
