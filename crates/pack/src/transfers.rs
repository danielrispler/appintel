//! Requirement 13, international transfers (`gdpr-pack.md` sections 4.1 and
//! 4.2). The technical row establishes each recipient's transfer status: its
//! location (the #151 leaf), then, outside the EEA, the adequacy table
//! evaluated against the recipient's facts. It is never violated: a
//! transfer is not a technical failure. The documentation row asks for a
//! recorded Art. 46 or 47 safeguard or Art. 49(1) derogation for every
//! recipient outside the EEA that adequacy does not cover. A declared "no
//! transfers" is not read: a declaration settles declaration predicates
//! only (`verification.md` section 3.3).

use crate::declarations::{declared_claims, refs};
use crate::resolution::{Reader, question};
use crate::{
    Adequacy, Catalogue, Inputs, Inventory, Item, Recipient, inventory_obligation, location,
    needs_review_when_stale, recipients, third_party_key,
};
use appintel_model::{Cond, CondResult, Coverage, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, QuestionKind, Risk, Run};
use std::collections::BTreeSet;

/// The EEA's countries by ISO 3166-1 alpha-2 code and English short name:
/// the 27 Member States, Iceland, Liechtenstein and Norway.
const EEA: [(&str, &str); 30] = [
    ("AT", "Austria"),
    ("BE", "Belgium"),
    ("BG", "Bulgaria"),
    ("HR", "Croatia"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DK", "Denmark"),
    ("EE", "Estonia"),
    ("FI", "Finland"),
    ("FR", "France"),
    ("DE", "Germany"),
    ("GR", "Greece"),
    ("HU", "Hungary"),
    ("IE", "Ireland"),
    ("IT", "Italy"),
    ("LV", "Latvia"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("MT", "Malta"),
    ("NL", "Netherlands"),
    ("PL", "Poland"),
    ("PT", "Portugal"),
    ("RO", "Romania"),
    ("SK", "Slovakia"),
    ("SI", "Slovenia"),
    ("ES", "Spain"),
    ("SE", "Sweden"),
    ("IS", "Iceland"),
    ("LI", "Liechtenstein"),
    ("NO", "Norway"),
];

/// Cloud regions and region groups known to lie in the EEA. Any other `eu-`
/// region is not assumed to: `eu-west-2` is London and `eu-central-2` is
/// Zurich.
const EEA_REGIONS: [&str; 8] = [
    "eu",
    "eea",
    "eu-central-1",
    "eu-west-1",
    "eu-west-3",
    "eu-north-1",
    "eu-south-1",
    "eu-south-2",
];

/// Countries with an adequacy decision, by code, with the territory's name
/// in the adequacy table.
const TERRITORIES: [(&str, &str); 16] = [
    ("AD", "Andorra"),
    ("AR", "Argentina"),
    ("BR", "Brazil"),
    ("CA", "Canada"),
    ("CH", "Switzerland"),
    ("FO", "Faroe Islands"),
    ("GB", "United Kingdom (GDPR)"),
    ("GG", "Guernsey"),
    ("IL", "Israel"),
    ("IM", "Isle of Man"),
    ("JE", "Jersey"),
    ("JP", "Japan"),
    ("KR", "Republic of Korea"),
    ("NZ", "New Zealand"),
    ("US", "United States"),
    ("UY", "Uruguay"),
];

/// Region prefixes of countries outside the EEA that no code names.
const OUTSIDE_PREFIXES: [&str; 6] = ["ap-", "sa-", "me-", "af-", "il-", "mx-"];

/// What one location string says. The one classifier of locations, used by
/// requirements 6 and 13 alike.
pub(crate) enum Place {
    Eea,
    /// A country outside the EEA, by code.
    Country(String),
    /// Outside the EEA, in a country the string does not name.
    OutsideUnnamed,
    /// Not recognised: neither inside nor outside is established.
    Unrecognised,
}

/// Classify a location: an ISO code, `EU` or `EEA`, a country or territory
/// name, or a cloud region.
pub(crate) fn place(text: &str) -> Place {
    let text = text.trim();
    let lower = text.to_lowercase();
    if EEA_REGIONS.contains(&lower.as_str())
        || EEA.iter().any(|(_, name)| name.eq_ignore_ascii_case(text))
    {
        return Place::Eea;
    }
    let country = |code: &str| {
        if EEA.iter().any(|(known, _)| *known == code) {
            Place::Eea
        } else {
            Place::Country(code.to_owned())
        }
    };
    if text.len() == 2 && text.chars().all(|c| c.is_ascii_alphabetic()) {
        return country(&text.to_uppercase());
    }
    if lower == "uk" {
        return country("GB");
    }
    if let Some((code, _)) = TERRITORIES.iter().find(|(_, name)| {
        let name = name.to_lowercase();
        name == lower || name.starts_with(&format!("{lower} ("))
    }) {
        return country(code);
    }
    match lower.as_str() {
        "eu-west-2" => return country("GB"),
        "eu-central-2" => return country("CH"),
        _ => {}
    }
    if lower.starts_with("us-") {
        return country("US");
    }
    if lower.starts_with("ca-") {
        return country("CA");
    }
    if OUTSIDE_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return Place::OutsideUnnamed;
    }
    Place::Unrecognised
}

/// A recipient's transfer status, ordered by how much it asks of the
/// documentation row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    InEea,
    /// Outside the EEA and covered by an adequacy decision whose
    /// conditions hold.
    Covered,
    /// The location or an adequacy-relevant fact is not established.
    Unknown,
    /// Outside the EEA and not covered by adequacy.
    NotCovered,
}

/// One recipient's established transfer facts.
struct Transfer {
    status: Status,
    outside: bool,
    statement: String,
}

fn transfer(
    recipient: &Recipient,
    catalogue: &Catalogue,
    adequacy: &Adequacy,
    condition_met: Option<bool>,
) -> Transfer {
    let location = location(recipient, catalogue);
    let Some(resolved) = &location.resolved else {
        return Transfer {
            status: Status::Unknown,
            outside: false,
            statement: location.statement,
        };
    };
    let name = recipient.name();
    let mut status = Status::InEea;
    let mut outside = false;
    let mut parts = Vec::new();
    for text in resolved {
        let (part, found) = match place(text) {
            Place::Eea => (format!("{text}: in the EEA"), Status::InEea),
            Place::Country(code) => {
                outside = true;
                let territory = TERRITORIES
                    .iter()
                    .find(|(known, _)| *known == code)
                    .map(|(_, territory)| *territory);
                match territory.and_then(|territory| adequacy.decision(territory)) {
                    None => (
                        format!("{text}: outside the EEA, no adequacy decision for {code}"),
                        Status::NotCovered,
                    ),
                    Some(decision) => {
                        let reference = decision.reference.as_deref().unwrap_or("its decision");
                        match &decision.recipient_condition {
                            None => (
                                format!(
                                    "{text}: outside the EEA, covered by {reference} (the decision names no condition on the recipient)"
                                ),
                                Status::Covered,
                            ),
                            Some(condition) if condition_met == Some(true) => (
                                format!(
                                    "{text}: outside the EEA, covered by {reference}; declared: {condition}"
                                ),
                                Status::Covered,
                            ),
                            Some(condition) if condition_met == Some(false) => (
                                format!(
                                    "{text}: outside the EEA; {reference} covers it only where {condition}; declared not to hold"
                                ),
                                Status::NotCovered,
                            ),
                            Some(condition) => (
                                format!(
                                    "{text}: outside the EEA; {reference} covers it only where {condition}, which no fact declared establishes; question: does that hold for {name}?"
                                ),
                                Status::Unknown,
                            ),
                        }
                    }
                }
            }
            Place::OutsideUnnamed => {
                outside = true;
                (
                    format!(
                        "{text}: outside the EEA in a country the region does not name; question: in which country does {name} process data?"
                    ),
                    Status::Unknown,
                )
            }
            Place::Unrecognised => (
                format!(
                    "{text}: not recognised as inside or outside the EEA; question: where is that?"
                ),
                Status::Unknown,
            ),
        };
        status = status.max(found);
        parts.push(part);
    }
    Transfer {
        status,
        outside,
        statement: format!("{name}: {}", parts.join("; ")),
    }
}

/// The keys a declaration may use for a recipient: its own, its catalogue
/// organisation's and the entry's aliases.
fn names(recipient: &Recipient, catalogue: &Catalogue) -> Vec<String> {
    let mut keys = vec![recipient.key.clone()];
    if let Some(entry) = (recipient.entry.as_ref()).and_then(|l| catalogue.read_back(l).ok()) {
        keys.push(third_party_key(&entry.organisation));
        keys.extend(entry.aliases.iter().map(|alias| third_party_key(alias)));
    }
    keys
}

/// The recipients found, their transfers, and the entries they rest on.
struct Found<'r> {
    /// Each recipient, its transfer, and the declared adequacy facts the
    /// transfer was decided with.
    items: Vec<(Recipient, Transfer, Vec<&'r Claim>)>,
    not_examined: Vec<String>,
    not_examined_items: Vec<String>,
    notes: Vec<String>,
    entries: Vec<String>,
}

fn found<'r>(run: &Run, catalogue: &Catalogue, stated: &Reader<'r>) -> Found<'r> {
    let facts: Vec<(&str, &str, &Claim)> =
        declared_claims(stated, "gdpr:adequacy_condition_met").collect();
    let inventory = recipients(run, catalogue);
    let adequacy = Adequacy::embedded();
    let mut entries: Vec<String> = Vec::new();
    let items = inventory
        .items
        .into_iter()
        .map(|recipient| {
            let keys = names(&recipient, catalogue);
            let matched: Vec<&(&str, &str, &Claim)> = (keys.iter())
                .flat_map(|key| facts.iter().filter(move |(s, _, _)| s == key))
                .collect();
            let met = (matched.iter())
                .map(|(_, value, _)| *value == "true")
                .reduce(|a, b| a && b);
            let cited = matched.iter().map(|(_, _, claim)| *claim).collect();
            let transfer = transfer(&recipient, catalogue, adequacy, met);
            if let Some(locator) = &recipient.entry
                && !entries.contains(&locator.entry_id)
            {
                entries.push(locator.entry_id.clone());
            }
            (recipient, transfer, cited)
        })
        .collect();
    Found {
        items,
        not_examined: inventory.not_examined,
        not_examined_items: inventory.not_examined_items,
        notes: inventory.notes,
        entries,
    }
}

fn inventory(found: &Found<'_>) -> Inventory {
    Inventory {
        query: "recipients found".into(),
        not_examined: found.not_examined.clone(),
        not_examined_items: found.not_examined_items.clone(),
        absence_verified: false,
    }
}

/// Every recipient found is eligible for the technical row, and for the
/// documentation row's inventory.
fn found_leaf() -> CondResult {
    CondResult::new(
        "recipient found",
        Cond::True,
        Coverage::complete("a recipient found is eligible"),
    )
}

fn with_notes(mut result: ReqResult, found: &Found<'_>) -> ReqResult {
    for note in &found.notes {
        result.coverage.statement.push_str(&format!("; {note}"));
    }
    result
}

/// The technical row: every recipient's transfer status is established.
pub(crate) fn transfer_status_established(
    reader: &Reader,
    stated: &Reader,
    inputs: &Inputs,
) -> ReqResult {
    const LABEL: &str = "transfer_status_established";
    let found = found(reader.run, inputs.catalogue, stated);
    for (recipient, transfer, _) in &found.items {
        if transfer.status == Status::Unknown {
            let mut asked = question(
                "gdpr:recipient_location",
                &recipient.key,
                QuestionKind::UnknownLeaf,
                AnswerSchema::EntityReference {
                    kind: "location".into(),
                },
                &transfer.statement,
            );
            asked.ordering.risk.insert(Risk::Transfers);
            reader.ask(asked);
        }
    }
    let items: Vec<Item> = found
        .items
        .iter()
        .map(|(recipient, transfer, facts)| Item {
            key: recipient.key.clone(),
            found: recipient.claims.clone(),
            eligible: found_leaf(),
            // Its location rests on the claims that found it.
            property: ReqResult::check(
                &recipient.key,
                if transfer.status == Status::Unknown {
                    Value::Unknown
                } else {
                    Value::Satisfied
                },
                Coverage::complete(&transfer.statement),
            )
            .citing(
                recipient
                    .claims
                    .iter()
                    .cloned()
                    .chain(refs(facts.iter().copied())),
            ),
        })
        .collect();
    let mut result = inventory_obligation(LABEL, &inventory(&found), &items);
    if !found.items.is_empty() {
        let count = |keep: &dyn Fn(&Transfer) -> bool| {
            found.items.iter().filter(|(_, t, _)| keep(t)).count()
        };
        result.coverage.statement.push_str(&format!(
            "; {} outside the EEA; {} covered by adequacy; {} not established",
            count(&|t| t.outside),
            count(&|t| t.status == Status::Covered),
            count(&|t| t.status == Status::Unknown),
        ));
    }
    let entries: Vec<&str> = found.entries.iter().map(String::as_str).collect();
    needs_review_when_stale(with_notes(result, &found), &entries, inputs.stale_entries)
}

/// What a declared mechanism is called in a coverage statement.
fn mechanism_name(value: &str) -> &str {
    match value {
        "art46_safeguard" => "Art. 46 safeguard",
        "art47_bcr" => "Art. 47 binding corporate rules",
        "art49_1_derogation" => "Art. 49(1) derogation",
        other => other,
    }
}

/// The documentation row: every recipient outside the EEA and not covered
/// by adequacy has a recorded safeguard or derogation. Eligibility comes
/// from the technical row's facts; an item of unknown eligibility is
/// unknown unless a basis is recorded anyway. Never violated.
pub(crate) fn transfer_basis_recorded(reader: &Reader, inputs: &Inputs) -> ReqResult {
    const LABEL: &str = "transfer_basis_recorded";
    let catalogue = inputs.catalogue;
    let found = found(reader.run, catalogue, reader);
    let recorded: Vec<(&str, &str, &Claim)> =
        declared_claims(reader, "gdpr:transfer_mechanism").collect();
    let mut matched: BTreeSet<&str> = BTreeSet::new();
    let items: Vec<Item> = found
        .items
        .iter()
        .map(|(recipient, transfer, facts)| {
            let keys = names(recipient, catalogue);
            let stating: Vec<&(&str, &str, &Claim)> = (recorded.iter())
                .filter(|(subject, _, _)| keys.iter().any(|key| key == subject))
                .inspect(|(subject, _, _)| {
                    matched.insert(subject);
                })
                .collect();
            let bases: Vec<&str> = (stating.iter())
                .map(|(_, mechanism, _)| mechanism_name(mechanism))
                .collect();
            let property = if bases.is_empty() && matches!(transfer.status, Status::InEea | Status::Covered) {
                ReqResult::check(
                    &recipient.key,
                    Value::NotApplicable,
                    Coverage::complete(&format!(
                        "no basis needed for {}: inside the EEA or covered by adequacy",
                        recipient.name()
                    )),
                )
            } else if bases.is_empty() {
                let mut asked = question(
                    "gdpr:transfer_mechanism",
                    &recipient.key,
                    QuestionKind::DocumentationGap,
                    AnswerSchema::Enum {
                        options: ["art46_safeguard", "art47_bcr", "art49_1_derogation"]
                            .map(String::from)
                            .to_vec(),
                    },
                    &format!(
                        "no Art. 46 or 47 safeguard or Art. 49(1) derogation recorded for {}: which basis covers transfers to it?",
                        recipient.name()
                    ),
                );
                asked.ordering.risk.insert(Risk::Transfers);
                reader.ask(asked);
                ReqResult::check(
                    &recipient.key,
                    Value::Unknown,
                    Coverage::complete(&format!(
                        "no Art. 46 or 47 safeguard or Art. 49(1) derogation recorded for {}; question: which basis covers transfers to it?",
                        recipient.name()
                    )),
                )
            } else {
                ReqResult::check(
                    &recipient.key,
                    Value::Satisfied,
                    Coverage::complete(&format!("recorded: {}", bases.join(", "))),
                )
            };
            let eligible = match transfer.status {
                Status::NotCovered => (Cond::True, "outside the EEA and not covered by adequacy"),
                Status::Unknown => (
                    Cond::Unknown,
                    "whether it is outside the EEA and not covered by adequacy is not established",
                ),
                Status::InEea | Status::Covered => {
                    (Cond::False, "inside the EEA or covered by adequacy")
                }
            };
            Item {
                key: recipient.key.clone(),
                found: recipient.claims.clone(),
                // The technical row's transfer status, decided from these.
                eligible: CondResult::new(
                    "outside the EEA and not covered by adequacy",
                    eligible.0,
                    Coverage::complete(&format!("{}: {}", recipient.name(), eligible.1)),
                )
                .citing(recipient.claims.iter().cloned().chain(refs(facts.iter().copied()))),
                property: property.citing(refs(stating.iter().map(|(_, _, claim)| *claim))),
            }
        })
        .collect();
    let mut result = inventory_obligation(LABEL, &inventory(&found), &items);
    if !found.items.is_empty() {
        let eligible = found
            .items
            .iter()
            .filter(|(_, t, _)| t.status == Status::NotCovered)
            .count();
        let unknown = found
            .items
            .iter()
            .filter(|(_, t, _)| t.status == Status::Unknown)
            .count();
        result.coverage.statement.push_str(&format!(
            "; {} outside the EEA and not covered by adequacy; {} of unknown eligibility",
            eligible, unknown
        ));
    }
    let unmatched: Vec<&str> = recorded
        .iter()
        .map(|(subject, _, _)| *subject)
        .filter(|subject| !matched.contains(subject))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !unmatched.is_empty() {
        result.coverage.statement.push_str(&format!(
            "; declared bases matching no recipient found: {}",
            unmatched.join(", ")
        ));
    }
    let entries: Vec<&str> = found.entries.iter().map(String::as_str).collect();
    needs_review_when_stale(with_notes(result, &found), &entries, inputs.stale_entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_classified_conservatively() {
        assert!(matches!(place("EU"), Place::Eea));
        assert!(matches!(place("de"), Place::Eea));
        assert!(matches!(place("eu-west-1"), Place::Eea));
        assert!(matches!(place("US"), Place::Country(c) if c == "US"));
        assert!(matches!(place("United States"), Place::Country(c) if c == "US"));
        assert!(matches!(place("us-east-1"), Place::Country(c) if c == "US"));
        // London and Zurich are not in the EEA, whatever the prefix says.
        assert!(matches!(place("eu-west-2"), Place::Country(c) if c == "GB"));
        assert!(matches!(place("eu-central-2"), Place::Country(c) if c == "CH"));
        assert!(matches!(place("ap-northeast-1"), Place::OutsideUnnamed));
        assert!(matches!(place("somewhere"), Place::Unrecognised));
    }

    #[test]
    fn every_territory_code_names_a_decision_in_the_table() {
        for (_, territory) in TERRITORIES {
            assert!(
                Adequacy::embedded().decision(territory).is_some(),
                "{territory}"
            );
        }
    }
}
