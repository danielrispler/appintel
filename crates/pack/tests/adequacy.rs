//! The dated adequacy table (`gdpr-pack.md` section 4.1): each Commission
//! decision with its reference, date and the conditions on its scope.

use appintel_pack::{Adequacy, Date};

fn date(text: &str) -> Date {
    text.parse().unwrap()
}

#[test]
fn the_embedded_table_cites_the_us_decision_with_its_certification_condition() {
    let table = Adequacy::embedded();
    let us = table.decision("United States").unwrap();
    assert_eq!(us.adopted, Some(date("2023-07-10")));
    assert!(us.requires_certification);
    assert_eq!(us.reference.as_deref(), Some("dec_impl/2023/1795"));
    assert!(
        us.scope
            .as_deref()
            .unwrap()
            .contains("Data Privacy Framework")
    );
    assert!(us.source_url.starts_with("https://commission.europa.eu/"));
}

#[test]
fn a_decision_without_a_certification_condition_does_not_require_one() {
    let table = Adequacy::embedded();
    assert!(!table.decision("Japan").unwrap().requires_certification);
    assert_eq!(
        table.decision("Canada").unwrap().scope.as_deref(),
        Some("commercial organisations")
    );
}

#[test]
fn a_territory_not_on_the_list_has_no_decision() {
    assert!(Adequacy::embedded().decision("India").is_none());
}

#[test]
fn every_decision_names_its_source_and_when_it_was_read() {
    let table = Adequacy::embedded();
    assert_eq!(table.retrieved, date("2026-12-11"));
    assert!(table.decisions.len() >= 16);
    for decision in &table.decisions {
        assert!(
            decision.source_url.starts_with("https://"),
            "{}",
            decision.territory
        );
    }
}

#[test]
fn unknown_fields_are_refused() {
    let text = r#"{"retrieved":"2026-12-11","decisions":[{"territory":"X","requires_certification":false,"source_url":"https://x","extra":1}]}"#;
    assert!(Adequacy::parse(text.as_bytes()).is_err());
}
