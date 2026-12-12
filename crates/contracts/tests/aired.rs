use station_contracts::aired::{AIRED_INDEX_MAX, AiredIndex, AiredItem};
use station_contracts::scene::AiredPage;

fn page(variant: &str, revision: Option<u64>, end: i64, items: &[&str]) -> AiredPage {
    serde_json::from_value(serde_json::json!({
        "block_index": 1, "product_id": "vulnerabilities", "slot_index": 0, "page_index": 0,
        "title": "Vulnerability board", "start_frame": 0, "end_frame": 10,
        "start_unix": end - 10, "end_unix": end, "variant": variant, "scene_fallback": null,
        "publication_id": revision.map(|r| format!("pub-{r}")), "publication_revision": revision,
        "media_epoch": 0, "programme_epoch": 0, "captions": [], "speech_cues": 0,
        "speech_clips": 0, "credit_ids": [], "evidence_ids": items,
    }))
    .unwrap()
}

#[test]
fn live_pages_record_their_items_with_the_latest_revision() {
    let mut index = AiredIndex::default();
    assert!(index.record(&page("live", Some(4), 100, &["cve:CVE-2026-0001"])));
    assert!(index.record(&page(
        "live",
        Some(5),
        200,
        &["cve:CVE-2026-0001", "patch:A-1"]
    )));
    assert!(
        !index.record(&page("live", Some(5), 200, &["patch:A-1"])),
        "nothing new"
    );
    assert_eq!(
        index.items["cve:CVE-2026-0001"],
        AiredItem {
            publication_id: "pub-5".into(),
            publication_revision: 5,
            aired_unix: 200
        }
    );
    // A fallback page states nothing from the publication.
    assert!(!index.record(&page(
        "forced_fallback",
        Some(6),
        300,
        &["cve:CVE-2026-0002"]
    )));
    assert!(!index.record(&page("live", None, 300, &["cve:CVE-2026-0002"])));
    assert!(!index.items.contains_key("cve:CVE-2026-0002"));
    let text = serde_json::to_string(&index).unwrap();
    assert_eq!(AiredIndex::from_json(&text).unwrap(), index);
    assert!(AiredIndex::from_json(&text.replace("\"version\":1", "\"version\":2")).is_err());
}

#[test]
fn the_index_is_bounded_by_dropping_the_oldest_airings() {
    let mut index = AiredIndex::default();
    for i in 0..AIRED_INDEX_MAX + 5 {
        let t = i64::try_from(i).unwrap();
        index.record(&page("live", Some(1), t, &[&format!("news:{i}")]));
    }
    assert_eq!(index.items.len(), AIRED_INDEX_MAX);
    assert!(!index.items.contains_key("news:4"));
    assert!(index.items.contains_key("news:5"));
}

#[test]
fn a_correction_s_airing_round_trips_through_json() {
    use station_contracts::aired::AiredStatus;
    let aired = AiredStatus::Aired(AiredItem {
        publication_id: "pub-5".into(),
        publication_revision: 5,
        aired_unix: 200,
    });
    for status in [aired, AiredStatus::NotYetAired, AiredStatus::Unknown] {
        let text = serde_json::to_string(&status).unwrap();
        assert_eq!(
            serde_json::from_str::<AiredStatus>(&text).unwrap(),
            status,
            "{text}"
        );
    }
    assert_eq!(
        serde_json::to_string(&AiredStatus::NotYetAired).unwrap(),
        r#"{"status":"not_yet_aired"}"#
    );
}
