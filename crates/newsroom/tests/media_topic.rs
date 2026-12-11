//! A media source's on-air topic is what its registry entry measures,
//! never its id.

use station_newsroom::media_topic::media_topic;

fn registry_entry(id: &str) -> serde_json::Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("intelligence/source-registry.json")).unwrap(),
    )
    .unwrap();
    registry["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
        .unwrap()
}

#[test]
fn the_gdelt_topic_is_the_query_its_registry_url_asks() {
    let entry = registry_entry("gdelt");
    let query = entry["url"]
        .as_str()
        .unwrap()
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("query="))
        .unwrap();
    assert_eq!(media_topic("gdelt"), Some(query));
    assert_eq!(media_topic("bleeping"), None);
}

#[test]
fn the_gkg_topic_names_the_theme_its_adapter_counts() {
    // The gdelt_gkg adapter matches documents carrying GKG theme
    // CYBER_ATTACK (crates/parsers/src/adapters/gdelt_gkg.rs).
    assert_eq!(registry_entry("gdelt_gkg")["adapter"], "gdelt_gkg");
    assert_eq!(media_topic("gdelt_gkg"), Some("cyberattacks"));
}
