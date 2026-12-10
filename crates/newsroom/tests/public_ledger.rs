//! The public ledger export (02 "Companion public ledger"): the provenance
//! projection against its schema, the report's allow-list, the static site
//! and feeds, the asset and music credits, and the whole-directory swap.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use pipeline::Pipeline;
use serde_json::Value;
use station_contracts::observation::*;
use station_newsroom::Config;
use station_newsroom::export::{self, schema};
use station_newsroom::publish;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The test registry with the real station name and asset manifests.
fn cfg(live: &[&str]) -> Config {
    let mut cfg = config(live);
    cfg.site = export::SiteInputs::load(&repo_root()).unwrap();
    cfg
}

fn site(p: &Pipeline, rel: &str) -> String {
    fs::read_to_string(p.state.join(export::SITE_LINK).join(rel)).unwrap()
}

fn json(p: &Pipeline, rel: &str) -> Value {
    serde_json::from_str(&site(p, rel)).unwrap()
}

fn inputs(t: i64) -> Vec<Observation> {
    let mut named = kev("CVE-2026-0001", t - DAY, t - MINUTE, None);
    if let Payload::Kev(k) = &mut named.payload {
        k.name = "Acme <script>alert(1)</script> & \"flaw\"".into();
    }
    let named = seal(named);
    vec![
        named,
        record("cve", "CVE-2026-0001", 9.8, t - 2 * DAY),
        epss("CVE-2026-0001", 0.4, t - 2 * HOUR),
        incident(
            "github_status",
            "g1",
            IncidentState::Investigating,
            t - MINUTE,
        ),
    ]
}

fn published(
    name: &str,
) -> (
    Config,
    Pipeline,
    station_contracts::publication::Publication,
) {
    let cfg = cfg(&["kev", "cve", "epss", "github_status", "cloudflare_status"]);
    let t = now();
    let mut p = Pipeline::new(name);
    p.deliver(&inputs(t), t);
    let publication = p.publish(&cfg, t);
    (cfg, p, publication)
}

#[test]
fn the_provenance_projection_is_valid_against_the_schema() {
    let (cfg, p, publication) = published("provenance");
    let provenance = json(&p, "provenance/current.json");
    schema::validate_provenance(&provenance).unwrap();
    assert_eq!(
        provenance["policy_version"],
        cfg.provenance.version.as_str()
    );
    assert_eq!(
        provenance,
        json(&p, &format!("provenance/{}.json", publication.revision))
    );
    let claims = provenance["claims"].as_array().unwrap();
    assert!(claims.len() >= 4, "{claims:?}");
    for c in claims {
        let kind = c["kind"].as_str().unwrap();
        if kind != "local" {
            assert!(!c["evidence_ids"].as_array().unwrap().is_empty(), "{c}");
            assert!(!c["credits"].as_array().unwrap().is_empty(), "{c}");
        }
        if kind == "derived" {
            let by = c["derived_by"].as_str().unwrap();
            assert!(
                by.contains("PacketWeather CICM") && by.contains("assessed"),
                "{by}"
            );
        }
        for credit in c["credits"].as_array().unwrap() {
            assert!(
                credit["evidence_id"].as_str().unwrap().contains(':'),
                "{credit}"
            );
            assert_eq!(credit["retrospective"], false);
            if let Some(url) = credit.get("public_url") {
                assert!(url.as_str().unwrap().starts_with("https://"));
            }
        }
    }

    // The validator is not a rubber stamp.
    let mut extra = provenance.clone();
    extra["headline"] = "x".into();
    assert!(schema::validate_provenance(&extra).is_err());
    let mut wrong = provenance.clone();
    wrong["claims"][0]["kind"] = "rumour".into();
    assert!(schema::validate_provenance(&wrong).is_err());
    let mut uncredited = provenance;
    uncredited["claims"][0]["kind"] = "external".into();
    uncredited["claims"][0]["credits"] = Value::Array(vec![]);
    assert!(schema::validate_provenance(&uncredited).is_err());
}

#[test]
fn the_report_has_only_allow_listed_fields_and_nothing_internal() {
    let (cfg, p, publication) = published("allow-list");
    let text = site(&p, "current.json");
    let report: Value = serde_json::from_str(&text).unwrap();
    let allowed: BTreeSet<&str> = cfg
        .provenance
        .public_export_allowlist
        .iter()
        .map(String::as_str)
        .collect();
    let keys: BTreeSet<&str> = report
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, allowed);
    assert_eq!(report["report_id"], publication.publication_id.as_str());
    assert_eq!(
        report["credits"].as_array().unwrap().len(),
        publication.credits.len()
    );
    for o in p.store.load_observations(now()).unwrap() {
        assert!(!text.contains(&o.obs.digest));
    }
    for needle in [
        "digest",
        "record_id",
        "received_at",
        "sqlite",
        "spool",
        "/var/",
    ] {
        assert!(!text.contains(needle), "{needle}");
    }
    let mut narrow = cfg.clone();
    narrow.provenance.public_export_allowlist = vec!["report_id".into(), "revision".into()];
    let claims = p.store.publication_claims(publication.revision).unwrap();
    let projected = publish::export_projection(&narrow, &publication, &claims);
    assert_eq!(projected.as_object().unwrap().len(), 2);
}

#[test]
fn pages_and_feeds_escape_feed_text_and_link_only_safely() {
    let (_, p, publication) = published("site");
    let index = site(&p, "index.html");
    assert!(
        index.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;flaw&quot;"),
        "{index}"
    );
    for page in [
        "index.html",
        "history.html",
        "advisories.html",
        "corrections.html",
        "methodology.html",
        "credits.html",
        "feed.xml",
        "atom.xml",
    ] {
        let text = site(&p, page);
        assert!(!text.contains("<script"), "{page}");
        export::check_markup(&text).unwrap();
    }
    assert!(site(&p, "feed.xml").contains("<rss version=\"2.0\">"));
    assert!(site(&p, "atom.xml").contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
    let feed = json(&p, "feed.json");
    assert_eq!(feed["version"], "https://jsonfeed.org/version/1.1");
    let claims = p.store.publication_claims(publication.revision).unwrap();
    assert_eq!(feed["items"].as_array().unwrap().len(), claims.len());
    assert!(feed["items"][0]["content_text"].as_str().unwrap().len() > 10);

    // The markup check refuses what escaping must prevent.
    for bad in [
        "<a href=\"javascript:x\">",
        "<img src=x onerror=alert(1)>",
        "<a href=\"http://x\">",
    ] {
        assert!(export::check_markup(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_archive_indexes_and_credits_are_published() {
    let (_, p, publication) = published("indexes");
    let history = json(&p, "history.json");
    assert_eq!(history["reports"][0]["revision"], publication.revision);
    let day = history["reports"][0]["assessment_time"].as_str().unwrap()[..10].to_string();
    assert_eq!(
        json(&p, &format!("archive/{day}.json"))["reports"][0]["revision"],
        publication.revision
    );
    assert!(site(&p, &format!("archive/{day}.html")).contains("revision 1"));
    let advisories = json(&p, "advisories.json");
    assert!(
        advisories["advisories"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["kind"] == "vulnerability_card")
    );
    assert!(json(&p, "corrections.json")["corrections"].is_array());
    let methodology = json(&p, "methodology.json");
    assert_eq!(
        methodology["methodology_version"],
        publication.policy_version.as_str()
    );

    // Every asset and track in the manifests is credited, with its licence.
    let count = |rel: &str| -> usize {
        let v: Value =
            serde_json::from_str(&fs::read_to_string(repo_root().join(rel)).unwrap()).unwrap();
        v.as_array()
            .map_or_else(|| v["tracks"].as_array().unwrap().len(), Vec::len)
    };
    let expected: usize = export::ASSET_MANIFESTS
        .iter()
        .map(|m| count(m))
        .sum::<usize>()
        + count(export::MUSIC_CATALOG_PATH);
    let credits = json(&p, "credits.json");
    let list = credits["credits"].as_array().unwrap();
    assert_eq!(list.len(), expected);
    assert!(
        list.iter()
            .all(|c| !c["license"].as_str().unwrap().is_empty())
    );
    assert!(site(&p, "credits.html").contains("Kevin MacLeod"));
}

#[test]
fn a_new_generation_replaces_the_site_whole_and_keeps_retained_revisions() {
    let (cfg, mut p, first) = published("generations");
    let t = now();
    let link = p.state.join(export::SITE_LINK);
    let before = fs::read_link(&link).unwrap();
    p.deliver(
        &[kev("CVE-2026-0002", t - DAY, t + 20 * MINUTE, None)],
        t + 20 * MINUTE,
    );
    let second = p.publish(&cfg, t + 21 * MINUTE);
    let after = fs::read_link(&link).unwrap();
    assert_ne!(before, after, "the link moved to a new generation");
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    // The previous generation is intact for a reader still walking it.
    let old = p.state.join(export::EXPORT_DIR).join(&before);
    assert!(
        fs::read_to_string(old.join("current.json"))
            .unwrap()
            .contains(&first.publication_id)
    );
    // The new one carries every retained revision.
    for rev in [first.revision, second.revision] {
        assert!(
            link.join(format!("revisions/{rev}.json")).is_file(),
            "{rev}"
        );
        assert!(
            link.join(format!("provenance/{rev}.json")).is_file(),
            "{rev}"
        );
    }
    assert!(site(&p, "current.json").contains(&second.publication_id));
    let names: Vec<String> = fs::read_dir(p.state.join(export::GENERATIONS_DIR))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(
        names.len() <= 2 && names.iter().all(|n| !n.starts_with('.')),
        "{names:?}"
    );
}
