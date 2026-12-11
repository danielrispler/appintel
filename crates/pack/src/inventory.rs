//! Inventory obligations (`verification.md` section 3.6): every item of a
//! base inventory has a property, with eligibility evaluated per item.

use appintel_model::{ClaimRef, CondResult, Coverage, ReqResult, Value, all_of, when};

/// A base inventory as its check enumerated it.
pub struct Inventory {
    /// The query that enumerated it, such as "datastores found".
    pub query: String,
    /// What was not examined: unparsed files, unsupported frameworks,
    /// unresolved dynamic constructs.
    pub not_examined: Vec<String>,
    /// The items known and not examined, by natural key, such as files not
    /// parsed or datastores whose contents were not read.
    pub not_examined_items: Vec<String>,
    /// Whether an empty inventory's absence is verified (section 2).
    pub absence_verified: bool,
}

impl Inventory {
    /// The inventory with the files no extractor parsed as not examined:
    /// they may hold items of any kind.
    pub fn with_unparsed(mut self, run: &appintel_store::Run) -> Self {
        let unparsed: std::collections::BTreeSet<&String> = (run.coverage.values())
            .flat_map(|coverage| coverage.units.get("parse_error"))
            .flatten()
            .collect();
        if !unparsed.is_empty() {
            let files = if unparsed.len() == 1 { "file" } else { "files" };
            (self.not_examined).push(format!("{} {files} not parsed", unparsed.len()));
            (self.not_examined_items).extend(unparsed.iter().map(|path| format!("file:{path}")));
        }
        self
    }
}

/// One item of the unfiltered base inventory, by its natural key.
pub struct Item {
    pub key: String,
    /// The claims that found the item (#180). Its eligibility and property
    /// cite the claims they were decided from.
    pub found: Vec<ClaimRef>,
    pub eligible: CondResult,
    pub property: ReqResult,
}

/// `all_of` over `when(eligible(i), P(i))` for every item found. An empty
/// inventory is a broad absence: needs review, unless the absence is
/// verified. Items all established as ineligible give not applicable over
/// the items found. The check's coverage is the inventory's: every item
/// found examined, eligible or not.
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
    let lists = |complete: bool, statement: String| Coverage {
        complete,
        statement,
        examined: keys.iter().map(|k| (*k).to_owned()).collect(),
        not_examined: inventory.not_examined_items.clone(),
    };
    if items.is_empty() {
        let complete = inventory.absence_verified;
        let value = if complete {
            Value::NotApplicable
        } else {
            Value::NeedsReview
        };
        return ReqResult::check(label, value, lists(complete, statement));
    }
    let per_item: Vec<ReqResult> = items
        .iter()
        .map(|item| when(&item.key, &item.eligible, &item.property).citing(item.found.clone()))
        .collect();
    let mut result = all_of(label, &per_item);
    result.coverage = lists(
        inventory.not_examined.is_empty() && result.coverage.complete,
        statement,
    );
    result
}
