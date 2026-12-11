//! The inventory-obligation rule (`verification.md` section 3.6).

use appintel_model::{Cond, CondResult, Coverage, Gap, GapReason, ReqResult, Value};
use appintel_pack::{Inventory, Item, inventory_obligation};

fn inventory(absence_verified: bool) -> Inventory {
    Inventory {
        query: "datastores found".into(),
        not_examined: vec![
            "2 files not parsed".into(),
            "encryption configuration".into(),
        ],
        gaps: gaps(),
        absence_verified,
    }
}

fn gaps() -> Vec<Gap> {
    vec![
        Gap {
            reason: GapReason::FileNotParsed,
            items: vec!["file:src/a.ts".into(), "file:src/b.ts".into()],
        },
        Gap {
            reason: GapReason::EncryptionConfiguration,
            items: vec![],
        },
    ]
}

fn item(key: &str, eligible: Cond, property: Value) -> Item {
    Item {
        found: vec![],
        key: key.into(),
        eligible: CondResult::new(
            "holds personal data",
            eligible,
            Coverage::complete("by name signal"),
        ),
        property: ReqResult::check("encrypted", property, Coverage::complete("configured")),
    }
}

#[test]
fn an_empty_inventory_is_needs_review_with_its_query_and_gap() {
    let result = inventory_obligation("encryption at rest", &inventory(false), &[]);
    assert_eq!(result.value, Value::NeedsReview);
    assert!(!result.coverage.complete);
    assert!(
        result
            .coverage
            .statement
            .contains("datastores found: 0 items")
            && result.coverage.statement.contains("2 files not parsed"),
        "{}",
        result.coverage.statement
    );
}

/// Spec #170 story 26: the check lists every item found, eligible or not,
/// the items known and not examined, and why, beside its flag and prose.
#[test]
fn the_coverage_lists_every_item_found_and_every_item_not_examined() {
    let items = [
        item("datastore:a", Cond::False, Value::Violated),
        item("datastore:b", Cond::True, Value::Satisfied),
    ];
    let result = inventory_obligation("encryption at rest", &inventory(false), &items);
    assert_eq!(result.coverage.examined, ["datastore:a", "datastore:b"]);
    assert_eq!(
        result.coverage.not_examined,
        ["file:src/a.ts", "file:src/b.ts"]
    );

    assert_eq!(result.coverage.gaps, gaps());

    let empty = inventory_obligation("encryption at rest", &inventory(false), &[]);
    assert!(empty.coverage.examined.is_empty());
    assert_eq!(
        empty.coverage.not_examined,
        ["file:src/a.ts", "file:src/b.ts"]
    );
    assert_eq!(empty.coverage.gaps, gaps());
}

#[test]
fn an_empty_inventory_whose_absence_is_verified_is_not_applicable() {
    let result = inventory_obligation("encryption at rest", &inventory(true), &[]);
    assert_eq!(result.value, Value::NotApplicable);
}

#[test]
fn an_all_ineligible_inventory_is_not_applicable_over_the_items_found() {
    let items = [
        item("datastore:a", Cond::False, Value::Violated),
        item("datastore:b", Cond::False, Value::NeedsReview),
    ];
    let result = inventory_obligation("encryption at rest", &inventory(false), &items);
    assert_eq!(result.value, Value::NotApplicable);
    assert_eq!(result.decided_by, vec![0, 1]);
    assert_eq!(result.children.len(), 2);
    assert!(
        result
            .coverage
            .statement
            .contains("datastores found: 2 items (datastore:a, datastore:b)"),
        "{}",
        result.coverage.statement
    );
}

#[test]
fn an_item_of_unknown_eligibility_is_kept_and_is_unknown_unless_its_property_holds() {
    let items = [
        item("datastore:a", Cond::Unknown, Value::Satisfied),
        item("datastore:b", Cond::True, Value::Satisfied),
    ];
    let result = inventory_obligation("encryption at rest", &inventory(false), &items);
    assert_eq!(result.value, Value::Satisfied);

    let items = [
        item("datastore:a", Cond::Unknown, Value::NeedsReview),
        item("datastore:b", Cond::False, Value::Violated),
    ];
    let result = inventory_obligation("encryption at rest", &inventory(false), &items);
    assert_eq!(result.value, Value::Unknown);
    assert_eq!(result.children[0].label, "datastore:a");
    assert_eq!(result.decided_by, vec![0]);
}

#[test]
fn an_established_failure_on_an_eligible_item_is_violated() {
    let items = [
        item("datastore:a", Cond::True, Value::Violated),
        item("datastore:b", Cond::True, Value::Satisfied),
    ];
    let result = inventory_obligation("encryption at rest", &inventory(false), &items);
    assert_eq!(result.value, Value::Violated);
    assert_eq!(result.decided_by, vec![0]);
}
