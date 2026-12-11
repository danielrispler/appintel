//! The questions command (#162, `business-context.md` section 4): the open
//! questions in order, and typed answers written into the proposals file.
//!
//! An answer is a stub there and nothing more: it enters the declarations
//! file through `context accept` and counts for official results only once
//! that version is approved.

use crate::context::{SCHEMAS, invalid};
use crate::evaluation::Evaluated;
use crate::skeleton;
use appintel_store::{AnswerSchema, OpenQuestion, QuestionKind, Risk, Run};
use serde_json::{Value, json};
use std::{cmp::Reverse, collections::BTreeMap, io, path::Path};

/// The number of questions listed in full unless `--top` says otherwise.
pub(crate) const DEFAULT_TOP: usize = 10;

/// Where a question stands in the declarations path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    Open,
    /// A stub in the proposals file answers it, in this group.
    Answered(String),
    /// The declarations file answers it; official results keep asking until
    /// that version is approved.
    ClosesOnApproval,
}

pub(crate) struct Listed {
    pub question: OpenQuestion,
    pub state: State,
}

/// The latest run's questions with the current basis's, one per id, in
/// business-context order: risk, development impact, blocked decisions,
/// dependent requirements.
pub(crate) fn collect(
    run: &Run,
    evaluated: &Evaluated,
    proposals: &Path,
) -> io::Result<Vec<Listed>> {
    let mut answered = BTreeMap::new();
    for (group, entries) in skeleton::proposal_groups(proposals)? {
        for entry in entries.as_array().into_iter().flatten() {
            if let Some(id) = entry["answers"].as_str() {
                answered.insert(id.to_owned(), group.clone());
            }
        }
    }
    let mut all: BTreeMap<String, OpenQuestion> = BTreeMap::new();
    for question in run
        .questions
        .iter()
        .chain(&evaluated.official.questions)
        .cloned()
    {
        all.insert(question.id(), question);
    }
    let impact: Vec<String> = evaluated
        .impact
        .questions
        .iter()
        .map(OpenQuestion::id)
        .collect();
    let mut listed: Vec<Listed> = all
        .into_iter()
        .map(|(id, question)| {
            let in_evaluation = evaluated.official.questions.iter().any(|q| q.id() == id);
            let state = if in_evaluation && !impact.contains(&id) {
                State::ClosesOnApproval
            } else if let Some(group) = answered.get(&id) {
                State::Answered(group.clone())
            } else {
                State::Open
            };
            Listed { question, state }
        })
        .collect();
    listed.sort_by_key(|l| {
        let o = &l.question.ordering;
        (
            o.risk.is_empty(),
            Reverse(o.risk.len()),
            Reverse(o.development_impact),
            Reverse(o.blocked_decisions),
            Reverse(o.dependent_requirements.len()),
            l.question.id(),
        )
    });
    Ok(listed)
}

/// A snake_case enum's serialized name.
fn name(value: Result<Value, serde_json::Error>) -> String {
    value
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// What a typed answer looks like, for the list.
pub(crate) fn hint(schema: &AnswerSchema) -> String {
    match schema {
        AnswerSchema::Enum { options } => format!("one of {}", options.join(", ")),
        AnswerSchema::EntityReference { kind } => format!("the key of a {kind}"),
        AnswerSchema::Period => "an ISO 8601 duration such as P30D".into(),
        AnswerSchema::YesNoWithReference => "yes:<reference> or no:<reference>".into(),
    }
}

pub(crate) fn state_text(state: &State) -> String {
    match state {
        State::Open => "open".into(),
        State::Answered(group) => format!(
            "answered as a proposal; `appintel context accept {group}` copies it into the declarations file"
        ),
        State::ClosesOnApproval => {
            "answered in the declarations file; closes once that version is approved".into()
        }
    }
}

pub(crate) fn kind_text(kind: QuestionKind) -> String {
    name(serde_json::to_value(kind))
}

pub(crate) fn risk_text(question: &OpenQuestion) -> String {
    let risks: Vec<String> = (question.ordering.risk.iter())
        .map(|risk: &Risk| name(serde_json::to_value(risk)))
        .collect();
    if risks.is_empty() {
        "none".into()
    } else {
        risks.join(", ")
    }
}

/// CLI text: redacted, control characters removed.
fn shown(value: &str) -> String {
    crate::report::terminal(&appintel_redact::redactor().redact(value).text)
}

/// Print the list: `top` in full, the rest as ids.
pub(crate) fn print(listed: &[Listed], top: usize, output: &mut dyn io::Write) -> io::Result<()> {
    if listed.is_empty() {
        return writeln!(output, "No open questions.");
    }
    writeln!(
        output,
        "{} questions, by risk, development impact, blocked decisions and dependent requirements; the first {} in full.",
        listed.len(),
        top.min(listed.len())
    )?;
    for (index, l) in listed.iter().take(top).enumerate() {
        let q = &l.question;
        let requirements: Vec<&str> = q
            .ordering
            .dependent_requirements
            .iter()
            .map(String::as_str)
            .collect();
        writeln!(output, "{}. {}", index + 1, shown(&q.id()))?;
        writeln!(
            output,
            "   kind: {}; risk: {}; requirements: {}",
            kind_text(q.kind),
            risk_text(q),
            if requirements.is_empty() {
                "none".to_owned()
            } else {
                shown(&requirements.join(", "))
            }
        )?;
        writeln!(output, "   why: {}", shown(&q.reason))?;
        writeln!(output, "   answer: {}", shown(&hint(&q.answer)))?;
        writeln!(output, "   status: {}", shown(&state_text(&l.state)))?;
    }
    if listed.len() > top {
        writeln!(output, "Further questions ({}):", listed.len() - top)?;
        for l in &listed[top..] {
            writeln!(output, "- {}", shown(&l.question.id()))?;
        }
    }
    Ok(())
}

/// A value that passed its question's schema.
enum Answer {
    Choice(String),
    Period(String),
    Yes(String),
    No(String),
    /// The natural key of the entity, or the text when the run holds no
    /// entity of the kind.
    Entity(String),
}

/// An ISO 8601 duration as the declarations schema takes it.
fn is_period(value: &str) -> bool {
    let Some(mut rest) = value.strip_prefix('P') else {
        return false;
    };
    let mut parts = 0;
    for unit in ['Y', 'M', 'W', 'D'] {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with(unit) {
            rest = &rest[digits + 1..];
            parts += 1;
        }
    }
    parts > 0 && rest.is_empty()
}

fn validate(question: &OpenQuestion, run: &Run, value: &str) -> Result<Answer, String> {
    match &question.answer {
        AnswerSchema::Enum { options } => match options.iter().find(|o| o.as_str() == value) {
            Some(option) => Ok(Answer::Choice(option.clone())),
            None => Err(format!("not one of {}", options.join(", "))),
        },
        AnswerSchema::Period => match is_period(value) {
            true => Ok(Answer::Period(value.to_owned())),
            false => Err("not an ISO 8601 duration such as P30D or P1Y6M".into()),
        },
        AnswerSchema::YesNoWithReference => {
            let (verdict, reference) = value.split_once(':').unwrap_or((value, ""));
            let reference = reference.trim();
            if reference.is_empty() {
                return Err("expected yes:<reference> or no:<reference>, with a reference".into());
            }
            match verdict.trim().to_ascii_lowercase().as_str() {
                "yes" => Ok(Answer::Yes(reference.to_owned())),
                "no" => Ok(Answer::No(reference.to_owned())),
                _ => Err("expected yes:<reference> or no:<reference>".into()),
            }
        }
        AnswerSchema::EntityReference { kind } => {
            let repository = format!("{}/", run.snapshot.repository);
            let of_kind: Vec<&String> = run
                .entities
                .iter()
                .filter(|(_, k)| *k == kind)
                .map(|(key, _)| key)
                .collect();
            if of_kind.is_empty() {
                // The run holds no entities of this kind (a location, say),
                // so the value can only be checked for being plain text.
                return match value.trim() {
                    v if !v.is_empty() && v.len() <= 200 && !v.chars().any(char::is_control) => {
                        Ok(Answer::Entity(v.to_owned()))
                    }
                    _ => Err(format!("not a {kind}")),
                };
            }
            let matches = |key: &&&String| {
                let bare = key.split_once(':').map_or(key.as_str(), |(_, rest)| rest);
                key.as_str() == value || bare == value || bare.replace(&repository, "") == value
            };
            match of_kind.iter().find(matches) {
                Some(key) => Ok(Answer::Entity((*key).clone())),
                None => Err(format!("no {kind} in the analysed run has that key")),
            }
        }
    }
}

/// The data field `field` names, as the declarations file writes it: one of
/// the run's data fields when it found any, else the text as given.
fn data_field(run: &Run, field: &str) -> Result<String, String> {
    let prefix = format!("data_field:{}/", run.snapshot.repository);
    let fields: Vec<&str> = (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "data_field")
        .filter_map(|(key, _)| key.strip_prefix(&prefix))
        .collect();
    if fields.is_empty() {
        return Ok(field.to_owned());
    }
    let bare = field.strip_prefix(&prefix).unwrap_or(field);
    match fields.into_iter().find(|path| *path == bare) {
        Some(path) => Ok(path.to_owned()),
        None => Err(format!("no data field in the analysed run is {field}")),
    }
}

/// The declaration item an answer would become, and its group.
fn stub(
    question: &OpenQuestion,
    run: &Run,
    answer: &Answer,
) -> Result<(&'static str, Value), String> {
    let subject = question.subject.as_str();
    match (question.claim_type.as_str(), answer) {
        ("gdpr:subject_identifier", Answer::Entity(field)) => {
            // The field must be one of the container the question names.
            let container = subject.strip_prefix("data_container:").unwrap_or(subject);
            let prefix = format!("data_field:{}/", run.snapshot.repository);
            match field.strip_prefix(&prefix) {
                Some(path) if path.starts_with(&format!("{container}/")) => {
                    Ok(("subject_identifiers", json!({ "field": path })))
                }
                _ => Err(format!("not a data field of {container}")),
            }
        }
        ("gdpr:data_category", Answer::Yes(category)) if subject.starts_with("datastore:") => Ok((
            "data_categories",
            json!({ "datastore": subject, "category": category }),
        )),
        // The system has no category of its own: a data category is declared
        // on a data field or a datastore, and any approved one settles it.
        // So the answer names a data field and its category.
        ("gdpr:data_category", Answer::Yes(reference)) => {
            let usage = "for the system, answer yes:<data field>=<category>: a data category \
                         is declared on a data field or a datastore, not on the system";
            let Some((field, category)) = reference.split_once('=') else {
                return Err(usage.into());
            };
            let (field, category) = (field.trim(), category.trim());
            if field.is_empty() || category.is_empty() {
                return Err(usage.into());
            }
            Ok((
                "data_categories",
                json!({ "field": data_field(run, field)?, "category": category }),
            ))
        }
        ("gdpr:data_category", Answer::No(_)) => Err(
            "no declaration records that it holds no personal data; verify it by hand with a \
             manual verification decision record"
                .into(),
        ),
        ("gdpr:scope", Answer::Yes(note) | Answer::No(note)) => Ok((
            "scope",
            json!({ "applies": matches!(answer, Answer::Yes(_)), "note": note }),
        )),
        ("gdpr:privacy_notice", Answer::Yes(path)) => {
            Ok(("documents", json!({ "kind": "privacy_notice", "path": path })))
        }
        ("gdpr:privacy_notice", Answer::No(_)) => Err(
            "no declaration records that there is no privacy notice; leave it open or supply the notice"
                .into(),
        ),
        ("gdpr:retention_period", Answer::Period(period)) => Ok((
            "retention",
            match subject.strip_prefix("data_category:") {
                Some(category) => json!({ "category": category, "period": period }),
                None => json!({ "datastore": subject, "period": period }),
            },
        )),
        ("gdpr:transfer_mechanism", Answer::Choice(mechanism)) => Ok((
            "transfers",
            json!({
                "recipient": subject.strip_prefix("third_party:").unwrap_or(subject),
                "mechanism": mechanism,
            }),
        )),
        (claim_type, _) => Err(format!(
            "no declaration records an answer to {claim_type} yet"
        )),
    }
}

/// Validate `value` against the question `id` and write its stub into the
/// proposals file. Returns the group the stub went into.
pub(crate) fn answer(
    listed: &[Listed],
    run: &Run,
    proposals: &Path,
    id: &str,
    value: &str,
) -> io::Result<String> {
    let Some(found) = listed.iter().find(|l| l.question.id() == id) else {
        return Err(invalid(format!(
            "no open question {}; `appintel questions` lists them",
            shown(id)
        )));
    };
    let question = &found.question;
    let refuse = |why: String| {
        invalid(format!(
            "{} is not a valid answer to {} ({}): {}",
            shown(&format!("{value:?}")),
            shown(id),
            shown(&hint(&question.answer)),
            shown(&why)
        ))
    };
    let answer = validate(question, run, value).map_err(refuse)?;
    let (group, mut item) = stub(question, run, &answer).map_err(refuse)?;
    appintel_redact::redactor().redact_json(&mut item);
    // The stub must be a declaration the file would take.
    let check = match group {
        "scope" => json!({ group: item }),
        _ => json!({ group: [item] }),
    };
    SCHEMAS
        .schemas
        .validate(&check, SCHEMAS.declarations)
        .map_err(|e| refuse(format!("{e:#}")))?;
    let mut groups = skeleton::proposal_groups(proposals)?;
    for entries in groups.values_mut() {
        if let Value::Array(entries) = entries {
            entries.retain(|entry| entry["answers"] != id);
        }
    }
    // The field that identifies the subject in a container replaces the
    // other candidates for it.
    if group == "subject_identifiers"
        && let Some(Value::Array(entries)) = groups.get_mut(group)
    {
        let container = skeleton::identifier_container(&item);
        entries.retain(|entry| skeleton::identifier_container(&entry["proposed"]) != container);
    }
    groups.retain(|_, entries| entries.as_array().is_none_or(|e| !e.is_empty()));
    groups
        .entry(group)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("a proposals group is a list")
        .push(json!({ "proposed": item, "evidence": [], "answers": id }));
    skeleton::store(proposals, groups)?;
    Ok(group.to_owned())
}
