//! Inventory obligations (`verification.md` section 3.6): every item of a
//! base inventory has a property, with eligibility evaluated per item.

use appintel_model::{CondResult, Coverage, ReqResult, Value, all_of, when};

/// A base inventory as its check enumerated it.
pub struct Inventory {
    /// The query that enumerated it, such as "datastores found".
    pub query: String,
    /// What was not examined: unparsed files, unsupported frameworks,
    /// unresolved dynamic constructs.
    pub not_examined: Vec<String>,
    /// Whether an empty inventory's absence is verified (section 2).
    pub absence_verified: bool,
}

/// One item of the unfiltered base inventory, by its natural key.
pub struct Item {
    pub key: String,
    pub eligible: CondResult,
    pub property: ReqResult,
}

/// `all_of` over `when(eligible(i), P(i))` for every item found. An empty
/// inventory is a broad absence: needs review, unless the absence is
/// verified. Items all established as ineligible give not applicable over
/// the items found. The check's coverage is the inventory's.
pub fn inventory_obligation(label: &str, inventory: &Inventory, items: &[Item]) -> ReqResult {
    let keys: Vec<&str> = items.iter().map(|item| item.key.as_str()).collect();
    let mut statement = format!("{}: {} items", inventory.query, items.len());
    if !keys.is_empty() {
        statement.push_str(&format!(" ({})", keys.join(", ")));
    }
    if !inventory.not_examined.is_empty() {
        statement.push_str(&format!(
            "; not examined: {}",
            inventory.not_examined.join(", ")
        ));
    }
    if items.is_empty() {
        let (value, coverage) = if inventory.absence_verified {
            (Value::NotApplicable, Coverage::complete(&statement))
        } else {
            (Value::NeedsReview, Coverage::incomplete(&statement))
        };
        return ReqResult::check(label, value, coverage);
    }
    let per_item: Vec<ReqResult> = items
        .iter()
        .map(|item| when(&item.key, &item.eligible, &item.property))
        .collect();
    let mut result = all_of(label, &per_item);
    result.coverage = Coverage {
        complete: inventory.not_examined.is_empty() && result.coverage.complete,
        statement,
    };
    result
}
