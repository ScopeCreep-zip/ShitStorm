//! What a media-attention source's fixed query is about, as the station
//! names it on air ("GDELT measures cyberattacks at 3.5 percent of
//! monitored news coverage"). A registry source is one fixed query whose
//! id is the source id, which is not a topic; a source with no entry here
//! airs no media item rather than its id.

/// The topic of `source_id`'s fixed query: the query term in its registry
/// URL, or the GKG theme its adapter matches (tests/media_topic.rs holds
/// each pair together).
#[must_use]
pub fn media_topic(source_id: &str) -> Option<&'static str> {
    match source_id {
        "gdelt" => Some("cybersecurity"),
        // GKG theme CYBER_ATTACK (docs/08 "GDELT bulk files").
        "gdelt_gkg" => Some("cyberattacks"),
        _ => None,
    }
}
