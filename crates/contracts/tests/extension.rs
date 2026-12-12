use station_contracts::extension::{WEAKNESSES_MAX, collect_cwes, is_cwe_id, weaknesses_valid};

#[test]
fn only_well_formed_cwe_ids_are_collected_in_order_once() {
    assert!(is_cwe_id("CWE-79") && is_cwe_id("CWE-1321"));
    for bad in [
        "CWE-",
        "CWE-079",
        "cwe-79",
        "NVD-CWE-Other",
        "CWE-12345678",
        "CWE-7a",
    ] {
        assert!(!is_cwe_id(bad), "{bad}");
    }
    assert_eq!(
        collect_cwes([" CWE-787", "NVD-CWE-noinfo", "CWE-79", "CWE-787"]),
        ["CWE-787", "CWE-79"]
    );
    let many: Vec<String> = (1..=40).map(|n| format!("CWE-{n}")).collect();
    assert_eq!(
        collect_cwes(many.iter().map(String::as_str)).len(),
        WEAKNESSES_MAX
    );
}

#[test]
fn a_weaknesses_list_is_non_empty_distinct_and_bounded() {
    let list = |l: &[&str]| l.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    assert!(weaknesses_valid(&list(&["CWE-79", "CWE-89"])));
    assert!(!weaknesses_valid(&[]));
    assert!(!weaknesses_valid(&list(&["CWE-79", "CWE-79"])));
    assert!(!weaknesses_valid(&list(&["XSS"])));
    let many: Vec<String> = (1..=33).map(|n| format!("CWE-{n}")).collect();
    assert!(!weaknesses_valid(&many));
}
