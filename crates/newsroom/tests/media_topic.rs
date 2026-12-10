//! A media source's on-air topic is its registry query, never its id.

use station_newsroom::media_topic::media_topic;

#[test]
fn the_gdelt_topic_is_the_query_its_registry_url_asks() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("intelligence/source-registry.json")).unwrap(),
    )
    .unwrap();
    let url = registry["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "gdelt")
        .and_then(|s| s["url"].as_str())
        .unwrap();
    let query = url
        .split(['?', '&'])
        .find_map(|p| p.strip_prefix("query="))
        .unwrap();
    assert_eq!(media_topic("gdelt"), Some(query));
    assert_eq!(media_topic("bleeping"), None);
}
