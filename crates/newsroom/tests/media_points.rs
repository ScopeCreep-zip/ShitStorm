//! A media query's provider bins are published as the design's `points[]`
//! beside the window's sum, so a page can compare the window's parts; a
//! bin the provider did not report is absent, never a zero.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::observation::*;
use station_contracts::publication::MediaPoint;
use station_newsroom::timeutil::{HOUR, MINUTE, format_rfc3339};

fn bin(matched: u64, total: u64, end: i64, received: i64) -> Observation {
    obs(
        "gdelt",
        &format!("cyber:{end}"),
        received,
        Payload::Media(Media {
            query_id: "cyber".into(),
            start: format_rfc3339(end - HOUR),
            end: format_rfc3339(end),
            matched,
            total,
            index: "gdelt-doc-2.0".into(),
        }),
    )
}

#[test]
fn each_reported_bin_is_a_point_and_a_missing_bin_is_no_point() {
    let cfg = config(&["gdelt"]);
    let t = now();
    // Three hours of bins with the middle one unreported.
    let d = derive_from(
        &cfg,
        &[
            bin(16, 4_000, t - 3 * HOUR, t - 10 * MINUTE),
            bin(32, 4_031, t - HOUR, t - 10 * MINUTE),
        ],
        t,
    );
    let [item] = d.views.media.as_slice() else {
        panic!("{:?}", d.views.media)
    };
    assert_eq!((item.matched, item.total), (48, 8_031));
    assert_eq!(
        item.points,
        [
            MediaPoint {
                start_unix: t - 4 * HOUR,
                end_unix: t - 3 * HOUR,
                matched: 16,
                total: 4_000,
            },
            MediaPoint {
                start_unix: t - 2 * HOUR,
                end_unix: t - HOUR,
                matched: 32,
                total: 4_031,
            },
        ]
    );
    assert_eq!(
        (item.window_start_unix, item.window_end_unix),
        (t - 4 * HOUR, t - HOUR)
    );
}
