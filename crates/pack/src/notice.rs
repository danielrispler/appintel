//! Requirement 6's technical rows (`gdpr-pack.md` sections 4.1 and 4.2): every
//! recipient found is named in the privacy notice, and every recipient
//! outside the EEA has its transfer stated there. The notice claims come from
//! M4's AI extraction with a quote; until a person confirms one, nothing in M3
//! states a recipient, so each item is unknown with a question. Never violated:
//! a missing mention is a documentation gap, and the analysis cannot establish
//! that the notice omits a recipient.

use crate::resolution::{Reader, question};
use crate::{
    Inputs, Inventory, Item, Location, RecipientInventory, inventory_obligation, location,
    needs_review_when_stale, recipients,
};
use appintel_model::{Cond, CondResult, Coverage, ReqResult, Value};
use appintel_store::{AnswerSchema, ClaimTarget, QuestionKind, Risk};
use std::collections::BTreeMap;

/// The claim that the notice names a recipient, by its subject.
const NAMES: &str = "gdpr:notice_names_recipient";
/// The claim that the notice states an intended transfer, by its subject.
const STATES: &str = "gdpr:notice_states_transfer";

/// The EEA (the member states, Iceland, Liechtenstein and Norway), as the
/// catalogue and the region literals spell it. A location not listed here is
/// taken as outside the EEA, which only leaves the item unknown: a transfer
/// is never violated automatically.
const EEA: &[&str] = &[
    "EU",
    "EEA",
    "AT",
    "BE",
    "BG",
    "HR",
    "CY",
    "CZ",
    "DK",
    "EE",
    "FI",
    "FR",
    "DE",
    "GR",
    "HU",
    "IE",
    "IT",
    "LV",
    "LT",
    "LU",
    "MT",
    "NL",
    "PL",
    "PT",
    "RO",
    "SK",
    "SI",
    "ES",
    "SE",
    "IS",
    "LI",
    "NO",
    "Austria",
    "Belgium",
    "Bulgaria",
    "Croatia",
    "Cyprus",
    "Czechia",
    "Denmark",
    "Estonia",
    "Finland",
    "France",
    "Germany",
    "Greece",
    "Hungary",
    "Ireland",
    "Italy",
    "Latvia",
    "Lithuania",
    "Luxembourg",
    "Malta",
    "Netherlands",
    "Poland",
    "Portugal",
    "Romania",
    "Slovakia",
    "Slovenia",
    "Spain",
    "Sweden",
    "Iceland",
    "Liechtenstein",
    "Norway",
    "eu-central-1",
    "eu-west-1",
    "eu-west-3",
    "eu-north-1",
    "eu-south-1",
    "eu-south-2",
];

fn in_eea(place: &str) -> bool {
    EEA.iter()
        .any(|known| known.eq_ignore_ascii_case(place.trim()))
}

/// The values that the reader may use for `predicate`, by subject. A subject
/// with a claim of another target shape is present with no values.
fn stated_values<'a>(reader: &Reader<'a>, predicate: &str) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut values: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for claim in reader.claims(&[predicate]) {
        let entry = values.entry(claim.subject.as_str()).or_default();
        if let ClaimTarget::Value(value) = &claim.target {
            entry.push(value.as_str());
        }
    }
    values
}

/// `recipients_stated_in_notice`: every recipient found is named in the
/// notice, by a claim at supported or better. A notice that names only the
/// recipient's catalogue category is needs review (`gdpr-pack.md` section
/// 4.2): whether the category suffices is a judgement.
pub(crate) fn recipients_stated_in_notice(reader: &Reader, inputs: &Inputs) -> ReqResult {
    const LABEL: &str = "recipients_stated_in_notice";
    let inventory = recipients(inputs.run, inputs.catalogue);
    let named = stated_values(reader, NAMES);
    let items: Vec<Item> = inventory
        .items
        .iter()
        .map(|recipient| {
            let name = recipient.name();
            let values: &[&str] = named.get(recipient.key.as_str()).map_or(&[], Vec::as_slice);
            let categories: Vec<&str> = (recipient.entry.as_ref())
                .and_then(|locator| inputs.catalogue.read_back(locator).ok())
                .map(|entry| entry.recipient_categories.iter().map(String::as_str).collect())
                .unwrap_or_default();
            let is_category = |value: &str| categories.iter().any(|c| c.eq_ignore_ascii_case(value));
            let by_category: Vec<&str> = values.iter().copied().filter(|v| is_category(v)).collect();
            let by_name = values.iter().any(|value| !is_category(value));
            if !by_name {
                reader.ask(question(
                    NAMES,
                    &recipient.key,
                    QuestionKind::DocumentationGap,
                    AnswerSchema::YesNoWithReference,
                    &format!("is {name} named in the privacy notice?"),
                ));
            }
            let property = match (by_name, by_category.is_empty()) {
                (true, _) => ReqResult::check(
                    &recipient.key,
                    Value::Satisfied,
                    Coverage::complete(&format!("{name} is named in the privacy notice")),
                ),
                (false, false) => ReqResult::check(
                    &recipient.key,
                    Value::NeedsReview,
                    Coverage::incomplete(&format!(
                        "{name} is named in the privacy notice only by its category ({}); needs review: whether the category suffices is a judgement",
                        by_category.join(", ")
                    )),
                ),
                (false, true) => ReqResult::check(
                    &recipient.key,
                    Value::Unknown,
                    Coverage::incomplete(&format!(
                        "{name} is not named in the privacy notice; question: does the notice name {name}?"
                    )),
                ),
            };
            Item {
                key: recipient.key.clone(),
                eligible: CondResult::new(
                    "recipient found",
                    Cond::True,
                    Coverage::complete("found in code or declarations"),
                ),
                property,
            }
        })
        .collect();
    let entries: Vec<String> = (inventory.items.iter())
        .filter_map(|recipient| recipient.entry.as_ref())
        .map(|locator| locator.entry_id.clone())
        .collect();
    finish(LABEL, &inventory, &items, &entries, inputs)
}

/// `transfers_stated_in_notice`: every recipient outside the EEA has its
/// transfer stated in the notice. Eligibility follows the recipient's
/// location: unresolved is unknown, inside the EEA is not applicable.
pub(crate) fn transfers_stated_in_notice(reader: &Reader, inputs: &Inputs) -> ReqResult {
    const LABEL: &str = "transfers_stated_in_notice";
    let inventory = recipients(inputs.run, inputs.catalogue);
    let stated = stated_values(reader, STATES);
    let mut entries: Vec<String> = Vec::new();
    let items: Vec<Item> = inventory
        .items
        .iter()
        .map(|recipient| {
            let found = location(recipient, inputs.catalogue);
            entries.extend(found.entry_id.clone());
            let name = recipient.name();
            let eligible = outside_eea(&found);
            if !stated.contains_key(recipient.key.as_str()) && eligible.value != Cond::False {
                let mut asked = question(
                    STATES,
                    &recipient.key,
                    QuestionKind::DocumentationGap,
                    AnswerSchema::YesNoWithReference,
                    &format!("does the notice state the transfer of {name} outside the EEA?"),
                );
                asked.ordering.risk.insert(Risk::Transfers);
                reader.ask(asked);
            }
            let property = match stated.contains_key(recipient.key.as_str()) {
                true => ReqResult::check(
                    &recipient.key,
                    Value::Satisfied,
                    Coverage::complete(&format!("the notice states the transfer of {name}")),
                ),
                false => ReqResult::check(
                    &recipient.key,
                    Value::Unknown,
                    Coverage::incomplete(&format!(
                        "the notice does not state a transfer of {name} outside the EEA; question: does the notice state it?"
                    )),
                ),
            };
            Item {
                key: recipient.key.clone(),
                eligible,
                property,
            }
        })
        .collect();
    finish(LABEL, &inventory, &items, &entries, inputs)
}

/// Whether a recipient's location is outside the EEA, as a condition.
fn outside_eea(found: &Location) -> CondResult {
    const LABEL: &str = "outside the EEA";
    match &found.resolved {
        None => CondResult::new(LABEL, Cond::Unknown, Coverage::incomplete(&found.statement)),
        Some(places) => {
            let outside = places.iter().any(|place| !in_eea(place));
            let value = match outside {
                true => Cond::True,
                false => Cond::False,
            };
            CondResult::new(LABEL, value, Coverage::complete(&found.statement))
        }
    }
}

/// The inventory's result, with what the inventory noted, and the stale
/// catalogue entries its items rest on.
fn finish(
    label: &str,
    inventory: &RecipientInventory,
    items: &[Item],
    entries: &[String],
    inputs: &Inputs,
) -> ReqResult {
    let base = Inventory {
        query: "recipients found".into(),
        not_examined: inventory.not_examined.clone(),
        absence_verified: false,
    };
    let mut result = inventory_obligation(label, &base, items);
    for note in &inventory.notes {
        result.coverage.statement.push_str("; ");
        result.coverage.statement.push_str(note);
    }
    let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
    needs_review_when_stale(result, &entries, inputs.stale_entries)
}
