//! Declaration leaves and documentation checks (`verification.md` section
//! 3.4, `gdpr-pack.md` section 4.2). They read declaration claims: claims at
//! supported or better with user-declaration evidence, which the caller
//! adds for the business-context version the basis evaluates. Before the
//! first approval that version is empty.

use crate::decisions::Decisions;
use crate::personal_data::{DECLARED, SIGNAL, holds_personal_data};
use crate::resolution::{Reader, question};
use crate::{Inventory, Item, inventory_obligation};
use appintel_model::{ClaimRef, Cond, CondResult, Coverage, Origin, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, QuestionKind};
use std::collections::BTreeSet;

/// The system's natural key, the subject of system-wide declarations.
pub(crate) fn system(reader: &Reader) -> String {
    format!("system:{}", reader.run.snapshot.repository)
}

/// The declared values of `predicate`, with their subjects.
pub(crate) fn declared<'r>(
    reader: &Reader<'r>,
    predicate: &str,
) -> impl Iterator<Item = (&'r str, &'r str)> {
    declared_claims(reader, predicate).map(|(subject, value, _)| (subject, value))
}

/// The declared values of `predicate`, with their subjects and the claims
/// that state them, for a result to cite.
pub(crate) fn declared_claims<'r>(
    reader: &Reader<'r>,
    predicate: &str,
) -> impl Iterator<Item = (&'r str, &'r str, &'r Claim)> {
    reader
        .claims(&[predicate])
        .into_iter()
        .filter(|claim| {
            (claim.evidence.iter()).any(|evidence| evidence.origin == Origin::UserDeclaration)
        })
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Value(value) => Some((claim.subject.as_str(), value.as_str(), claim)),
            ClaimTarget::Entity(_) => None,
        })
}

/// The references of `claims`, for a result to cite.
pub(crate) fn refs<'c>(claims: impl IntoIterator<Item = &'c Claim>) -> Vec<ClaimRef> {
    claims.into_iter().map(Claim::reference).collect()
}

/// `scope_declared`: whether the declarations state that the GDPR applies
/// (Arts. 2 and 3). It asks for a declared value, so nothing declared is
/// unknown, with a question; two different statements are unknown too.
pub(crate) fn scope_declared(label: &str, reader: &Reader) -> CondResult {
    let values: BTreeSet<&str> = declared(reader, "gdpr:scope").map(|(_, v)| v).collect();
    let (value, statement) = match values.iter().copied().collect::<Vec<_>>().as_slice() {
        ["applies"] => (Cond::True, "GDPR scope declared: applies".to_owned()),
        ["does not apply"] => (
            Cond::False,
            "GDPR scope declared: does not apply".to_owned(),
        ),
        [] => {
            reader.ask(question(
                "gdpr:scope",
                &system(reader),
                QuestionKind::MissingDeclaration,
                AnswerSchema::YesNoWithReference,
                "no GDPR scope declared: does the GDPR apply to this system (Arts. 2 and 3)?",
            ));
            (
                Cond::Unknown,
                "no GDPR scope declared; question: does the GDPR apply to this system (Arts. 2 and 3)?"
                    .to_owned(),
            )
        }
        _ => (
            Cond::Unknown,
            "GDPR scope declared both as applying and as not applying; question: which holds?"
                .to_owned(),
        ),
    };
    CondResult::new(label, value, Coverage::complete(&statement))
}

/// The provision of an `exception_recorded("x")` leaf name.
pub(crate) fn exception_provision(name: &str) -> Option<&str> {
    let argument = name
        .strip_prefix("exception_recorded(")?
        .strip_suffix(')')?;
    Some(argument.trim_matches('"'))
}

/// `exception_recorded(x)`: whether the declarations record the exception.
/// It asks whether something is recorded, so no such item is false.
pub(crate) fn exception_recorded(label: &str, provision: &str, reader: &Reader) -> CondResult {
    let recorded: BTreeSet<&str> = declared(reader, "gdpr:exception_recorded")
        .map(|(_, v)| v)
        .collect();
    let listed = match recorded.is_empty() {
        true => "none".to_owned(),
        false => recorded.iter().copied().collect::<Vec<_>>().join(", "),
    };
    CondResult::new(
        label,
        if recorded.contains(provision) {
            Cond::True
        } else {
            Cond::False
        },
        Coverage::complete(&format!("exceptions recorded: {listed}")),
    )
}

/// Requirement 6, documentation row: a privacy notice is recorded in the
/// declarations. Never violated; otherwise unknown, with a question.
pub(crate) fn privacy_notice_supplied(reader: &Reader) -> ReqResult {
    const LABEL: &str = "privacy_notice_supplied";
    let notices: BTreeSet<&str> = declared(reader, "gdpr:privacy_notice")
        .map(|(_, sha256)| sha256.get(..12).unwrap_or(sha256))
        .collect();
    if notices.is_empty() {
        reader.ask(question(
            "gdpr:privacy_notice",
            &system(reader),
            QuestionKind::DocumentationGap,
            AnswerSchema::YesNoWithReference,
            "no privacy notice recorded: is there one, and where?",
        ));
        return ReqResult::check(
            LABEL,
            Value::Unknown,
            Coverage::complete(
                "no privacy notice recorded; question: supply the privacy notice in the declarations file",
            ),
        );
    }
    let listed: Vec<&str> = notices.into_iter().collect();
    ReqResult::check(
        LABEL,
        Value::Satisfied,
        Coverage::complete(&format!(
            "privacy notice recorded: document sha256 {}",
            listed.join(", ")
        )),
    )
}

/// Requirement 3, documentation row: a declared retention period per
/// datastore found, with the technical row's eligibility (holds personal
/// data). Never violated; otherwise unknown, with a question.
pub(crate) fn retention_period_declared(reader: &Reader, decisions: &Decisions) -> ReqResult {
    const LABEL: &str = "retention_period_declared";
    let run = reader.run;
    let period_claims: Vec<(&str, &str, &Claim)> =
        declared_claims(reader, "gdpr:retention_period").collect();
    let periods: Vec<(&str, &str)> = period_claims.iter().map(|(s, p, _)| (*s, *p)).collect();
    // The categories the repository's data holds, declared or by name signal.
    let held: BTreeSet<&str> = (reader.claims(&[DECLARED, SIGNAL]).into_iter())
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Value(category) => Some(category.as_str()),
            ClaimTarget::Entity(_) => None,
        })
        .collect();
    // A period declared for a category covers it and the categories below it.
    let by_category: Vec<(String, &Claim)> = (period_claims.iter())
        .filter_map(|(subject, period, claim)| {
            let category = subject.strip_prefix("data_category:")?;
            let below = format!("{category}.");
            (held.iter())
                .any(|held| *held == category || held.starts_with(&below))
                .then(|| (format!("{period} for category {category}"), *claim))
        })
        .collect();
    let datastores: Vec<&String> = (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key)
        .collect();
    let items: Vec<Item> = datastores
        .iter()
        .map(|key| {
            let mut found: Vec<(String, &Claim)> = (period_claims.iter())
                .filter(|(subject, _, _)| subject == key)
                .map(|(_, period, claim)| ((*period).to_owned(), *claim))
                .collect();
            if found.is_empty() {
                found = by_category.clone();
            }
            let declared: Vec<String> = found.iter().map(|(period, _)| period.clone()).collect();
            let property = match declared.as_slice() {
                [] => {
                    reader.ask(question(
                        "gdpr:retention_period",
                        key,
                        QuestionKind::DocumentationGap,
                        AnswerSchema::Period,
                        &format!("no retention period declared for {key}: how long is it kept?"),
                    ));
                    ReqResult::check(
                        key,
                        Value::Unknown,
                        Coverage::complete(
                            "no retention period declared; question: how long is it kept?",
                        ),
                    )
                }
                periods => ReqResult::check(
                    key,
                    Value::Satisfied,
                    Coverage::complete(&format!(
                        "retention period declared: {}",
                        periods.join(", ")
                    )),
                )
                .citing(refs(found.iter().map(|(_, claim)| *claim))),
            };
            Item {
                key: (*key).clone(),
                found: refs(reader.naming(key)),
                eligible: holds_personal_data(reader, decisions, key),
                property,
            }
        })
        .collect();
    let mut result = inventory_obligation(
        LABEL,
        &Inventory {
            query: "datastores found".into(),
            not_examined: vec![],
            not_examined_items: vec![],
            absence_verified: false,
        }
        .with_unparsed(reader.run),
        &items,
    );
    let unmatched: Vec<String> = (periods.iter())
        .filter(|(subject, _)| {
            !subject.starts_with("data_category:") && !datastores.iter().any(|key| key == subject)
        })
        .map(|(subject, period)| format!("{subject} ({period})"))
        .collect();
    if !unmatched.is_empty() {
        result.coverage.statement.push_str(&format!(
            "; declared periods matching no datastore found: {}",
            unmatched.join(", ")
        ));
    }
    result
}
