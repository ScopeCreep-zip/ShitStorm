//! What a publication airs, apart from the fields a refresh alone moves.
//!
//! The newsroom re-derives on every delivery, and most deliveries (a 304
//! receipt, IODA's next five-minute window over the same outages) change
//! only stamps: the revision and its times, a source's last success, an
//! evidence time and the credit and claim ids made from it. Publishing
//! those as a new revision made playout recompile and take over the block
//! on air every 15-20 seconds (docs/08 "Revision churn"). Two publications
//! with the same digest here air the same pages, text and speech, apart
//! from those stamps; the newsroom refreshes them before `valid_until`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::Publication;
use crate::observation::{canonical_json, sha256_hex};

/// When evidence or a source was last seen: refreshed by every poll.
const REFRESHED: [&str; 2] = ["evidence_unix", "last_success_unix"];
/// A measured outage's window is the hour before the poll that saw it
/// (docs/08 "IODA"), so it moves with every poll while the drop holds.
const MEASURED_WINDOW: [&str; 2] = ["window_start_unix", "window_end_unix"];

impl Publication {
    /// SHA-256 of the publication with its stamps, refresh times and
    /// measured windows left out, and every credit and claim id replaced
    /// by what it stands for (a credit's source and names, a claim's text,
    /// kind, verification and credits).
    pub fn content_digest(&self) -> Result<String, serde_json::Error> {
        // Destructured so that a new field must be placed on one side.
        let Publication {
            schema_version,
            policy_version,
            credits: credit_list,
            claims: claim_list,
            views,
            publication_id: _,
            revision: _,
            created_unix: _,
            valid_until_unix: _,
        } = self;
        let mut ids = BTreeMap::new();
        let mut credits = BTreeSet::new();
        for credit in credit_list {
            let mut value = serde_json::to_value(credit)?;
            scrub(&mut value, &BTreeMap::new());
            if let Value::Object(map) = &mut value {
                map.remove("id");
            }
            let identity = canonical_json(&value);
            ids.insert(credit.id.clone(), identity.clone());
            credits.insert(identity);
        }
        let mut claims = Vec::with_capacity(claim_list.len());
        for claim in claim_list {
            let mut value = serde_json::to_value(claim)?;
            scrub(&mut value, &ids);
            if let Value::Object(map) = &mut value {
                map.remove("claim_id");
            }
            claims.push(canonical_json(&value));
        }
        for (claim, content) in claim_list.iter().zip(&claims) {
            ids.insert(claim.claim_id.clone(), content.clone());
        }
        let mut views = serde_json::to_value(views)?;
        scrub(&mut views, &ids);
        let whole = serde_json::json!({
            "schema_version": schema_version,
            "policy_version": policy_version,
            "credits": credits,
            "claims": claims,
            "views": views,
        });
        Ok(sha256_hex(canonical_json(&whole).as_bytes()))
    }
}

/// Drop refresh times and measured windows; replace ids by their content.
fn scrub(value: &mut Value, ids: &BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for key in REFRESHED {
                map.remove(key);
            }
            if map.get("measured_by").is_some_and(|m| !m.is_null()) {
                for key in MEASURED_WINDOW {
                    map.remove(key);
                }
            }
            for item in map.values_mut() {
                scrub(item, ids);
            }
        }
        Value::Array(items) => {
            for item in items {
                scrub(item, ids);
            }
        }
        Value::String(text) => {
            if let Some(content) = ids.get(text.as_str()) {
                text.clone_from(content);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Credit, OutageItem, PublishedClaim, Views};
    use super::*;

    /// A publication airing one IODA drop measured by the poll at `poll`.
    fn airing(revision: u64, poll: i64, place: &str) -> Publication {
        let credit_id = format!("ioda@{poll}");
        let claim_id = format!("claim-{poll}");
        Publication {
            schema_version: 1,
            publication_id: format!("pub-{revision}"),
            revision,
            created_unix: poll + 5,
            valid_until_unix: poll + 1805,
            policy_version: "p1".into(),
            credits: vec![Credit {
                id: credit_id.clone(),
                source_id: "ioda".into(),
                display_name: "IODA".into(),
                spoken_name: "IODA".into(),
                evidence_unix: Some(poll),
                advisory_id: None,
                public_url: None,
                retrospective: false,
            }],
            claims: vec![PublishedClaim {
                claim_id,
                text: format!("IODA measures a connectivity drop in {place}."),
                kind: "external".into(),
                verification: "attributed".into(),
                credit_ids: vec![credit_id.clone()],
            }],
            views: Views {
                outages: vec![OutageItem {
                    event_id: format!("country:{place}"),
                    entity_type: "country".into(),
                    entity_code: place.into(),
                    entity_name: place.into(),
                    scope: None,
                    cause: None,
                    ongoing: true,
                    started_unix: None,
                    ended_unix: None,
                    credit_ids: vec![credit_id],
                    overflow_credit_ids: Vec::new(),
                    coverage: None,
                    units: None,
                    measured_by: Some("IODA".into()),
                    window_start_unix: Some(poll - 3600),
                    window_end_unix: Some(poll),
                    countries: Vec::new(),
                }],
                ..Views::default()
            },
        }
    }

    #[test]
    fn the_next_poll_over_the_same_drop_airs_nothing_new() {
        let first = airing(3377, 1_796_960_563, "TN").content_digest().unwrap();
        let next = airing(3378, 1_796_960_850, "TN").content_digest().unwrap();
        assert_eq!(first, next);
    }

    #[test]
    fn another_place_another_source_or_an_end_is_a_change() {
        let base = airing(1, 1_000_000, "TN");
        let digest = base.content_digest().unwrap();
        assert_ne!(airing(2, 1_000_300, "BW").content_digest().unwrap(), digest);

        let mut ended = base.clone();
        ended.views.outages[0].ongoing = false;
        assert_ne!(ended.content_digest().unwrap(), digest);

        let mut renamed = base.clone();
        renamed.credits[0].display_name = "Georgia Tech IODA".into();
        assert_ne!(renamed.content_digest().unwrap(), digest);

        // A reported (not measured) outage's window is not a poll's.
        let mut reported = base.clone();
        reported.views.outages[0].measured_by = None;
        let mut moved = reported.clone();
        moved.views.outages[0].window_end_unix = Some(1_000_300);
        assert_ne!(
            reported.content_digest().unwrap(),
            moved.content_digest().unwrap()
        );
    }
}
