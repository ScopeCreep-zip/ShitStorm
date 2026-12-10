//! A card without a CVSS score says why, and the CVEs whose record the
//! station has not got are asked for. CVE-2026-145693 aired as "CVSS N/A"
//! though Microsoft had scored it 9.3: the station held no CVE record.

#[expect(
    dead_code,
    reason = "these tests derive; the store and publication fixtures serve others"
)]
mod common;

use common::*;
use station_contracts::lookups::{CVE_LOOKUPS_PATH, CveLookups};
use station_contracts::observation::Payload;
use station_contracts::publication::{ScoreUnknown, VulnerabilityCard};
use station_newsroom::publish;
use station_newsroom::timeutil::{DAY, HOUR, MINUTE};

fn card<'a>(cards: &'a [VulnerabilityCard], cve: &str) -> &'a VulnerabilityCard {
    cards.iter().find(|c| c.cve_id == cve).unwrap()
}

#[test]
fn a_missing_score_is_typed_and_a_missing_record_is_asked_for() {
    let cfg = config(&["kev", "cve", "nvd"]);
    let t = now();
    let unscored = {
        let mut o = record("cve", "CVE-2026-0002", 0.0, t - HOUR);
        if let Payload::Vulnerability(v) = &mut o.payload {
            v.severity.clear();
        }
        seal(o)
    };
    let d = derive_from(
        &cfg,
        &[
            kev("CVE-2026-0001", t - 2 * DAY, t - MINUTE, None),
            kev("CVE-2026-0002", t - 2 * DAY, t - MINUTE, None),
            kev("CVE-2026-0003", t - 2 * DAY, t - MINUTE, None),
            kev("CVE-2026-0004", t - 2 * DAY, t - MINUTE, None),
            unscored,
            record("cve", "CVE-2026-0003", 9.3, t - HOUR),
            record("cve", "CVE-2026-0004", 9.3, t - HOUR),
            record("nvd", "CVE-2026-0004", 7.5, t - HOUR),
        ],
        t,
    );
    let cards = &d.views.vulnerabilities;
    let state = |cve| (card(cards, cve).cvss_score, card(cards, cve).cvss_unknown);
    assert_eq!(
        state("CVE-2026-0001"),
        (None, Some(ScoreUnknown::NotRetrieved))
    );
    assert_eq!(
        state("CVE-2026-0002"),
        (None, Some(ScoreUnknown::NotScored))
    );
    assert_eq!(state("CVE-2026-0003"), (Some(9.3), None));
    assert_eq!(state("CVE-2026-0004"), (None, Some(ScoreUnknown::Withheld)));

    let dir = std::env::temp_dir().join(format!("score-unknown-{}", std::process::id()));
    let publication = publish::build(&cfg, &d, 1, t).unwrap();
    publish::write_lookups(&dir, &publication).unwrap();
    let asked: CveLookups =
        serde_json::from_slice(&std::fs::read(dir.join(CVE_LOOKUPS_PATH)).unwrap()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(asked.cve_ids, ["CVE-2026-0001"]);
}
