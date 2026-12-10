//! Attribution when the publication's credit table is not supplied.

pub mod common;

use common::*;
use station_contracts::publication::*;
use station_contracts::scene::*;
use station_narration::compile_speech;

#[test]
fn without_the_credit_table_only_unambiguous_pages_are_attributed_per_item() {
    let e = env();
    let go = |scenes: Vec<Scene>| {
        captions(&compile_speech(
            &plan(scenes),
            &e.station,
            &e.catalog,
            &e.lexicon,
            &e.tb,
            &mut TestBand,
        ))
    };
    let story = || PageBody::News {
        items: vec![news("Vendor ships fix", &["CVE-2026-0001"], &["x"])],
    };
    // One credited source on the page: attributed to it.
    assert_eq!(
        go(vec![scene("news", 0, 60, story(), &["wire"])])[1],
        "Example Wire reports on CVE-2026-0001."
    );
    // Two sources: the compiler cannot tell whose report it is.
    assert_eq!(
        go(vec![scene("news", 0, 60, story(), &["wire", "daily"])]),
        ["And now, the cybersecurity news desk."]
    );
    // Station assessments fall back to the station-only form.
    let rows = vec![row(
        Scope::Enterprise,
        CurrentCondition::SevereObserved,
        ThreatOutlook::Watch,
        &["a", "b"],
    )];
    let page = PageBody::Conditions { rows };
    assert_eq!(
        go(vec![scene("conditions", 0, 60, page, &["kev", "wire"])])[1..],
        [
            "PacketWeather assesses that severe disruption has been documented for enterprise organizations.",
            "A threat watch is in effect for enterprise organizations.",
        ]
    );
    // A card's fields have different sources: without the table none is
    // said, even when the page names a single source.
    let cards = PageBody::Vulnerabilities {
        cards: vec![card("CVE-2026-12345")],
    };
    assert_eq!(
        go(vec![scene("vulnerabilities", 0, 60, cards, &["kev"])]),
        ["Here is the vulnerability board."]
    );
    // Mismatched display/spoken credit lists are not trusted.
    let mut s = scene("news", 0, 60, story(), &["wire"]);
    s.pages[0].spoken_credits.clear();
    assert_eq!(go(vec![s]), ["And now, the cybersecurity news desk."]);
}
