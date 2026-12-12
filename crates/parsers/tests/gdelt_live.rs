//! The live GDELT DOC 2.0 answer to the registry's fixed query, captured
//! 2026-12-10T15:25Z: a 24-hour span at the stated 15-minute resolution
//! returned two bins nine hours apart. The adapter used to refuse it as
//! unevenly spaced, so the media page never aired.

pub mod common;

use common::{code, fixture, receipt_for};
use station_contracts::observation::Payload;
use station_parsers::{Limits, parse_bytes};

fn parse(body: &[u8], retrieved_at: &str) -> Result<Vec<(String, u64, u64)>, String> {
    let mut receipt = receipt_for("gdelt", "gdelt", "media attention", body);
    receipt.retrieved_at = retrieved_at.into();
    let out = parse_bytes(body, &receipt, &Limits::default()).map_err(|e| e.code.to_string())?;
    Ok(out
        .iter()
        .map(|o| match &o.payload {
            Payload::Media(m) => (format!("{}..{}", m.start, m.end), m.matched, m.total),
            _ => panic!("kind"),
        })
        .collect())
}

#[test]
fn a_sparse_live_timeline_gives_one_interval_per_stated_bin() {
    let body = fixture("gdelt_live_sparse.json");
    assert_eq!(
        parse(&body, "2026-12-10T15:25:00Z").unwrap(),
        [
            (
                "2026-12-09T23:45:00Z..2026-12-10T00:00:00Z".to_string(),
                20,
                3052
            ),
            (
                "2026-12-10T15:00:00Z..2026-12-10T15:15:00Z".to_string(),
                28,
                4979
            ),
        ]
    );
    // The bin still open at retrieval is withheld; the missing bins between
    // are unreported, not zero.
    assert_eq!(parse(&body, "2026-12-10T15:10:00Z").unwrap().len(), 1);
}

#[test]
fn a_stated_resolution_still_rejects_bins_off_its_grid() {
    let text = String::from_utf8(fixture("gdelt_live_sparse.json")).unwrap();
    let off = text.replace("20261210T150000Z", "20261210T150500Z");
    assert_eq!(
        parse(off.as_bytes(), "2026-12-10T16:00:00Z").unwrap_err(),
        "malformed"
    );
    let unknown = text.replace("\"15m\"", "\"15s\"");
    assert_eq!(
        parse(unknown.as_bytes(), "2026-12-10T16:00:00Z").unwrap_err(),
        "invalid_field"
    );
    // One bin is enough when the width is stated, and not when it is not.
    let one = r#"{"query_details":{"date_resolution":"15m"},"timeline":[{"data":[{"date":"20261210T150000Z","value":1,"norm":9}]}]}"#;
    assert_eq!(
        parse(one.as_bytes(), "2026-12-10T16:00:00Z").unwrap().len(),
        1
    );
    let bare = one.replace(r#""query_details":{"date_resolution":"15m"},"#, "");
    let receipt = receipt_for("gdelt", "gdelt", "", bare.as_bytes());
    assert_eq!(
        code(parse_bytes(bare.as_bytes(), &receipt, &Limits::default())),
        "malformed"
    );
}
