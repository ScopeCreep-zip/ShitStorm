//! One CVE record fetched by id from the CVE Services API (`cve_record`):
//! the score a card showed as "N/A" because the hourly delta never carried
//! the CVE.

pub mod common;

use common::{code, fixture, run};
use station_contracts::observation::Payload;

#[test]
fn a_record_fetched_by_id_carries_its_cna_score() {
    // cveawg.mitre.org/api/cve/CVE-2026-145693 as served on 2026-12-10.
    let out = run(
        "cve_record",
        "vulnerability identity",
        &fixture("CVE-2026-145693.cveawg.json"),
    )
    .unwrap();
    let [o] = out.as_slice() else {
        panic!("{out:?}")
    };
    assert_eq!(o.record_id, "CVE-2026-145693");
    let Payload::Vulnerability(v) = &o.payload else {
        panic!("{:?}", o.payload)
    };
    let [s] = v.severity.as_slice() else {
        panic!("{:?}", v.severity)
    };
    assert_eq!((s.system.as_str(), s.score), ("CVSS 3.1", 9.3));
    assert_eq!(
        s.vector.as_deref(),
        Some("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:H/I:H/A:N/E:F/RL:O/RC:C")
    );
}

#[test]
fn a_body_without_a_valid_cve_id_is_rejected() {
    for body in [
        br#"{"dataType":"CVE_RECORD","cveMetadata":{"cveId":"../x","state":"PUBLISHED"}}"#
            .as_slice(),
        br#"{"dataType":"CVE_RECORD","cveMetadata":{"state":"PUBLISHED"}}"#.as_slice(),
        br#"{"error":"CVE_RECORD_DNE","message":"The cve record does not exist."}"#.as_slice(),
    ] {
        let result = run("cve_record", "vulnerability identity", body);
        assert_eq!(
            code(result),
            "malformed",
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}
