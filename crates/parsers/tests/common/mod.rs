use std::path::PathBuf;

use station_contracts::observation::Observation;
use station_parsers::{Limits, ParseError, Receipt, canonical};

pub const RETRIEVED_AT: &str = "2026-12-09T18:00:00Z";

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn fixture_text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

pub fn receipt_for(source_id: &str, adapter: &str, role: &str, body: &[u8]) -> Receipt {
    Receipt {
        receipt_version: 1,
        source_id: source_id.into(),
        adapter: adapter.into(),
        role: role.into(),
        receipt_id: format!("{source_id}-20261209T180000Z-0123456789abcdef"),
        url: "https://source.example/feed".into(),
        retrieved_at: RETRIEVED_AT.into(),
        http_status: 200,
        content_type: None,
        sha256: canonical::sha256_hex(body),
        bytes: body.len() as u64,
    }
}

pub fn run(adapter: &str, role: &str, body: &[u8]) -> Result<Vec<Observation>, ParseError> {
    run_with(adapter, role, body, &Limits::default())
}

pub fn run_with(
    adapter: &str,
    role: &str,
    body: &[u8],
    limits: &Limits,
) -> Result<Vec<Observation>, ParseError> {
    let receipt = receipt_for("src", adapter, role, body);
    let out = station_parsers::parse_bytes(body, &receipt, limits)?;
    for o in &out {
        check_envelope(o);
    }
    Ok(out)
}

/// Invariants every emitted observation must satisfy.
pub fn check_envelope(o: &Observation) {
    assert_eq!(o.schema_version, 2);
    assert_eq!(o.source_id, "src");
    assert_eq!(o.received_at, RETRIEVED_AT);
    assert!(
        !o.record_id.is_empty() && o.record_id.len() <= 256,
        "record id bound"
    );
    assert!(o.revision.len() <= 128, "revision bound");
    station_contracts::observation::validate(o).unwrap();
    assert_eq!(o.digest, canonical::content_digest(o).unwrap());
    assert_eq!(o.digest.len(), 64);
    let json = serde_json::to_string(o).unwrap();
    assert!(!json.contains('\n'), "one line per observation");
    assert!(!json.contains("\\u0000"), "no NUL");
    for bad in [
        '\u{202e}', '\u{202d}', '\u{2066}', '\u{2067}', '\u{200f}', '\u{7}', '\u{1b}',
    ] {
        assert!(!json.contains(bad), "unsafe character survived");
    }
    for bad in ["\\u001b", "\\u0007", "\\n", "\\r", "\\t"] {
        assert!(!json.contains(bad), "control character survived as {bad}");
    }
    // Round-trips through the frozen contract type.
    let back: Observation = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, o);
}

pub fn code(result: Result<Vec<Observation>, ParseError>) -> &'static str {
    result.expect_err("expected a rejection").code
}
