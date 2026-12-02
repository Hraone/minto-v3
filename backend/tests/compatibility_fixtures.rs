use std::collections::HashSet;

use serde_json::Value;

fn validate_fixture_bundle(contents: &str, label: &str) {
    let bundle: Value = serde_json::from_str(contents).expect("fixture bundle must be valid JSON");
    assert_eq!(bundle["format_version"].as_u64(), Some(1), "{label}");
    assert_eq!(
        bundle["provenance"].as_str(),
        Some("source-derived-not-runtime-captured"),
        "{label}"
    );

    let cases = bundle["cases"]
        .as_array()
        .expect("fixture bundle must contain a cases array");
    assert!(!cases.is_empty(), "{label}");

    let mut ids = HashSet::new();
    for case in cases {
        let id = case["id"]
            .as_str()
            .expect("each fixture must have a string id");
        assert!(ids.insert(id), "duplicate fixture id in {label}: {id}");
        assert!(
            case.get("source_test").is_some() || case.get("source_route").is_some(),
            "each fixture must point to a V2 source or test: {id}"
        );
        assert!(
            case.get("input").is_some() || case.get("request").is_some(),
            "missing input: {id}"
        );
        assert!(
            case.get("expected").is_some(),
            "missing expected result: {id}"
        );
    }
}

#[test]
fn v2_http_contract_fixtures_are_well_formed() {
    validate_fixture_bundle(
        include_str!("../../tests/compatibility/v2_http_contracts.json"),
        "HTTP contracts",
    );
}

#[test]
fn v2_trip_accounting_fixtures_are_well_formed() {
    validate_fixture_bundle(
        include_str!("../../tests/compatibility/v2_trip_accounting.json"),
        "trip accounting",
    );
}
