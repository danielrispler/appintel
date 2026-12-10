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
    assert_eq!(
        us.reference.as_deref(),
        Some("Implementing Decision (EU) 2023/1795")
    );
    assert!(
        us.scope
            .as_deref()
            .unwrap()
            .contains("Data Privacy Framework")
    );
    assert!(us.source_url.contains("32023D1795"));
}

#[test]
fn a_decision_without_a_certification_condition_does_not_require_one() {
    let table = Adequacy::embedded();
    assert!(!table.decision("Japan").unwrap().requires_certification);
    assert!(
        table
            .decision("Canada")
            .unwrap()
            .scope
            .as_deref()
            .unwrap()
            .contains("Personal Information Protection and Electronic Documents Act")
    );
}

#[test]
fn every_decision_has_a_reference_a_date_and_a_scope_from_its_text() {
    for decision in &Adequacy::embedded().decisions {
        assert!(decision.reference.is_some(), "{}", decision.territory);
        assert!(decision.adopted.is_some(), "{}", decision.territory);
        assert!(decision.scope.is_some(), "{}", decision.territory);
    }
}

#[test]
fn the_uk_decisions_carry_the_renewal_and_its_expiry() {
    let table = Adequacy::embedded();
    for name in [
        "United Kingdom (GDPR)",
        "United Kingdom (Law Enforcement Directive)",
    ] {
        let uk = table.decision(name).unwrap();
        assert_eq!(uk.adopted, Some(date("2021-06-28")));
        assert_eq!(uk.renewed, Some(date("2025-12-19")));
        assert_eq!(uk.expires, Some(date("2031-12-27")));
    }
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
