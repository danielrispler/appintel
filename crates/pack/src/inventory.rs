//! Inventory obligations (`verification.md` section 3.6): every item of a
//! base inventory has a property, with eligibility evaluated per item.

use appintel_model::{
    ClaimRef, CondResult, Coverage, Gap, GapReason, ReqResult, Value, all_of, when,
};

/// A base inventory as its check enumerated it.
pub struct Inventory {
    /// The query that enumerated it, such as "datastores found".
    pub query: String,
    /// What was not examined, as prose: unparsed files, unsupported
    /// frameworks, unresolved dynamic constructs.
    pub not_examined: Vec<String>,
    /// The same, structured: each reason with the items known and not
    /// examined for it, by natural key, such as files not parsed or
    /// datastores whose contents were not read.
    pub gaps: Vec<Gap>,
    /// Whether an empty inventory's absence is verified (section 2).
    pub absence_verified: bool,
}

impl Inventory {
    /// The inventory with the files no extractor parsed as not examined:
    /// they may hold items of any kind.
    pub fn with_unparsed(mut self, run: &appintel_store::Run) -> Self {
        if let Some((prose, gap)) = unparsed(run) {
            self.not_examined.push(prose);
            self.gaps.push(gap);
        }
        self
    }
}

/// The files no extractor parsed, as prose and as a gap, if any.
pub(crate) fn unparsed(run: &appintel_store::Run) -> Option<(String, Gap)> {
    let unparsed: std::collections::BTreeSet<&String> = (run.coverage.values())
        .flat_map(|coverage| coverage.units.get("parse_error"))
        .flatten()
        .collect();
    (!unparsed.is_empty()).then(|| {
        (
            format!("{} not parsed", crate::plural(unparsed.len(), "file")),
            Gap {
                reason: GapReason::FileNotParsed,
                items: unparsed.iter().map(|path| format!("file:{path}")).collect(),
            },
        )
    })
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
    let lists = |complete: bool, statement: String| {
        let mut coverage = Coverage {
            complete,
            statement,
            examined: keys.iter().map(|k| (*k).to_owned()).collect(),
            ..Coverage::default()
        };
        for gap in &inventory.gaps {
            coverage = coverage.with_gap(gap.reason, gap.items.iter().cloned());
        }
        coverage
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
