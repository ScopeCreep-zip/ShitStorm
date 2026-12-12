//! The shipped OWASP guidance snapshot and the checks its loader enforces.

use std::path::Path;

use serde_json::Value;
use station_contracts::owasp_guidance::{
    GuidanceQuery, OWASP_GUIDANCE_PATH, OwaspGuidance, SHIPPED_OWASP_GUIDANCE, is_owasp_url,
};
use station_contracts::publication::Scope;

fn shipped() -> OwaspGuidance {
    OwaspGuidance::from_json(SHIPPED_OWASP_GUIDANCE).expect("shipped snapshot is valid")
}

fn repo(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn shipped_value() -> Value {
    serde_json::from_str(SHIPPED_OWASP_GUIDANCE).unwrap()
}

fn rejects(v: &Value, needle: &str) {
    let err = OwaspGuidance::from_json(&v.to_string()).expect_err("snapshot must be refused");
    assert!(err.to_string().contains(needle), "{err}");
}

#[test]
fn configured_copy_is_the_shipped_snapshot() {
    let on_disk = std::fs::read_to_string(repo(OWASP_GUIDANCE_PATH)).unwrap();
    assert_eq!(OwaspGuidance::from_json(&on_disk).unwrap(), shipped());
}

#[test]
fn every_evidence_cwe_resolves_or_is_an_explicit_gap() {
    let g = shipped();
    let ev = &g.evidence;
    assert!(
        ev.kev.cwes.len() > 100,
        "KEV evidence lists {} CWEs",
        ev.kev.cwes.len()
    );
    assert_eq!(ev.cwe.top25.len(), 25);
    for cwe in ev
        .kev
        .cwes
        .iter()
        .chain(&ev.cve_sample.cwes)
        .chain(&ev.cwe.top25)
    {
        let mapped = g.for_cwe(cwe).is_some();
        assert!(mapped != g.gaps.contains_key(cwe), "{cwe}: mapped {mapped}");
    }
}

#[test]
fn the_parser_kev_fixture_resolves() {
    let g = shipped();
    let text = std::fs::read_to_string(repo("crates/parsers/tests/fixtures/kev.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    let cwes: Vec<&str> = fixture["vulnerabilities"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|v| v["cwes"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    assert_ne!(cwes, Vec::<&str>::new());
    for cwe in cwes {
        assert!(
            g.for_cwe(cwe).is_some() || g.gaps.contains_key(cwe),
            "{cwe}"
        );
    }
}

#[test]
fn every_entry_cites_a_pinned_owasp_document() {
    let g = shipped();
    let entries = g
        .cwe
        .values()
        .flat_map(|c| &c.guidance)
        .chain(g.categories.iter().flat_map(|c| &c.guidance));
    for e in entries {
        assert!(is_owasp_url(&e.url), "{}", e.url);
        let project = &g.projects[&e.project];
        assert_eq!(project.commit.len(), 40, "{}", e.project);
        assert!(g.credit_line(e).unwrap().starts_with("Guidance: OWASP "));
    }
}

#[test]
fn credit_line_names_project_and_version() {
    let g = shipped();
    let xss = &g.for_cwe("CWE-79").unwrap().guidance[0];
    let p = &g.projects[&xss.project];
    assert_eq!(
        g.credit_line(xss).unwrap(),
        format!("Guidance: OWASP {} {}", p.name, p.version)
    );
}

#[test]
fn url_rule_admits_only_https_owasp_hosts() {
    for ok in [
        "https://owasp.org/Top10/2025/A01_2025-Broken_Access_Control/",
        "https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html",
        "https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x10-V1-Encoding-and-Sanitization.md",
    ] {
        assert!(is_owasp_url(ok), "{ok}");
    }
    for bad in [
        "http://owasp.org/Top10/",
        "https://owasp.org.example.com/",
        "https://notowasp.org/",
        "https://github.com/OWASPfake/x",
        "https://github.com/CycloneDX/specification",
        "https://owasp.org/Top10/?q=1",
        "https://owasp.org/Top10/#a01",
        "https://user@owasp.org/",
    ] {
        assert!(!is_owasp_url(bad), "{bad}");
    }
}

#[test]
fn refuses_a_non_owasp_document() {
    let mut v = shipped_value();
    let cwe = v["cwe"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    cwe["guidance"][0]["url"] = "https://example.com/guide".into();
    rejects(&v, "not an https owasp.org");
}

#[test]
fn refuses_an_unpinned_project() {
    let mut v = shipped_value();
    let project = v["projects"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    project["commit"] = "master".into();
    rejects(&v, "40-hex commit");
}

#[test]
fn refuses_an_evidence_cwe_without_guidance_or_gap() {
    let mut v = shipped_value();
    let kev_cwe = v["evidence"]["kev"]["cwes"][0]
        .as_str()
        .unwrap()
        .to_string();
    v["cwe"].as_object_mut().unwrap().remove(&kev_cwe);
    v["gaps"].as_object_mut().unwrap().remove(&kev_cwe);
    rejects(&v, &kev_cwe);
}

#[test]
fn refuses_a_copied_paragraph_as_an_action() {
    let mut v = shipped_value();
    let cwe = v["cwe"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    cwe["guidance"][0]["action"] = "Patch it. Then test it.".into();
    rejects(&v, "one capitalised sentence");
}

fn category_ids(g: &OwaspGuidance, kind: &str, text: &str, ecosystem: Option<&str>) -> Vec<String> {
    g.categories(&GuidanceQuery {
        kind,
        text,
        ecosystem,
    })
    .map(|c| c.id.clone())
    .collect()
}

#[test]
fn categories_follow_the_evidence() {
    let g = shipped();
    let kev = category_ids(&g, "kev", "Apple iOS, iPadOS, and macOS", None);
    assert!(kev.contains(&"known_exploited".into()), "{kev:?}");
    assert!(kev.contains(&"mobile".into()), "{kev:?}");
    let cisco = category_ids(&g, "advisory", "Cisco IOS XE Software", None);
    assert!(!cisco.contains(&"mobile".into()), "{cisco:?}");
    let npm = category_ids(&g, "vendor", "lodash", Some("npm"));
    assert_eq!(npm, ["package_ecosystem"]);
    let ai = category_ids(&g, "vulnerability", "Langflow code injection", None);
    assert_eq!(ai, ["ai_llm"]);
    let api = category_ids(&g, "vulnerability", "vRealize Operations Manager API", None);
    assert_eq!(api, ["web_api"]);
}

#[test]
fn mobile_category_speaks_to_consumers_and_developers() {
    let g = shipped();
    let mobile = g.categories.iter().find(|c| c.id == "mobile").unwrap();
    let audiences: Vec<Scope> = mobile.guidance.iter().map(|e| e.audience).collect();
    assert!(audiences.contains(&Scope::Consumer) && audiences.contains(&Scope::Developer));
}
