//! IODA's entity query for the countries a network is related to
//! (`ioda_entities`), from live responses of 2026-12-11 for the four
//! networks the radar listed without a place that day, and for an AS
//! number IODA does not know.

pub mod common;

use common::{RETRIEVED_AT, fixture, receipt_for};
use station_contracts::lookups::NetworkCountries;
use station_parsers::{Limits, Output, ParseError};

fn answer(body: &[u8]) -> Result<NetworkCountries, ParseError> {
    let receipt = receipt_for("ioda_asn", "ioda_entities", "connectivity impact", body);
    let mut out = station_parsers::parse_outputs(body, &receipt, &Limits::default())?;
    assert_eq!(out.len(), 1, "one line per answer");
    match out.remove(0) {
        Output::NetworkCountries(line) => Ok(line),
        _ => panic!("kind"),
    }
}

fn codes(line: &NetworkCountries) -> Vec<&str> {
    line.countries.iter().map(|c| c.code.as_str()).collect()
}

#[test]
fn each_network_is_related_to_the_countries_iodas_answer_names() {
    let tunisie_telecom = answer(&fixture("ioda_entities/asn327934.json")).unwrap();
    assert_eq!(tunisie_telecom.asn, "327934");
    assert_eq!(tunisie_telecom.source_id, "ioda_asn");
    assert_eq!(tunisie_telecom.received_at, RETRIEVED_AT);
    assert_eq!(codes(&tunisie_telecom), ["TN"]);
    assert_eq!(tunisie_telecom.countries[0].name, "Tunisia");
    assert_eq!(
        codes(&answer(&fixture("ioda_entities/asn26548.json")).unwrap()),
        ["US"]
    );
    assert_eq!(
        codes(&answer(&fixture("ioda_entities/asn4773.json")).unwrap()),
        ["SG"]
    );
    // ASDETUK: ten countries, in code order so the same answer is the
    // same line whatever order IODA lists them in.
    assert_eq!(
        codes(&answer(&fixture("ioda_entities/asn61317.json")).unwrap()),
        ["BE", "BR", "DE", "ES", "FR", "GB", "IT", "UA", "US", "ZA"]
    );
}

#[test]
fn a_network_ioda_relates_to_no_country_is_answered_with_none() {
    let unknown = answer(&fixture("ioda_entities/asn4200000000.json")).unwrap();
    assert_eq!(unknown.asn, "4200000000");
    assert_eq!(unknown.countries.len(), 0);
}

#[test]
fn anything_but_a_well_formed_country_answer_is_refused() {
    let body = String::from_utf8(fixture("ioda_entities/asn327934.json")).unwrap();
    for (from, to) in [
        (
            r#""relatedTo":"asn\/327934""#,
            r#""relatedTo":"country\/TN""#,
        ),
        (
            r#""relatedTo":"asn\/327934""#,
            r#""relatedTo":"asn\/0327934""#,
        ),
        (r#""entityType":"country""#, r#""entityType":"asn""#),
        (r#""code":"TN""#, r#""code":"tn""#),
        (
            r#""type":"country","subnames""#,
            r#""type":"region","subnames""#,
        ),
        (r#""error":null"#, r#""error":"bad""#),
        (r#""name":"Tunisia""#, r#""name":"  ""#),
    ] {
        assert!(body.contains(from), "{from}");
        let changed = body.replace(from, to);
        assert!(answer(changed.as_bytes()).is_err(), "{to}");
    }
}
