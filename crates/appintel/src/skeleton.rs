//! The skeleton (#160, `business-context.md` section 2): what `analyze`
//! writes into the proposals file from what it found, and `context accept
//! <group>`, which copies one group of proposals into the declarations
//! file. A proposal is a declaration item with its evidence. Proposals are
//! never read by an evaluation; only the declarations file is.

use crate::context::{self, Context, SCHEMAS, Version, canonical, invalid, yaml_document};
use appintel_model::{EvidenceLocator, Origin};
use appintel_pack::{Catalogue, recipients, signals, third_party_key};
use appintel_store::{ClaimTarget, Run};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, fmt::Write as _, fs, io, path::Path};

/// The groups `analyze` writes. Each run replaces them; any other group of
/// the proposals file (an answer's stub, #162) is kept.
const OWNED: [&str; 6] = [
    "datastores",
    "endpoints",
    "recipients",
    "processing_activities",
    "erasure_triggers",
    "subject_identifiers",
];

/// Groups whose declaration is one object, not a list.
const SINGLE: [&str; 2] = ["system", "scope"];

/// Code locators kept as one proposal's evidence; others stay countable
/// from the code itself.
const MAX_CODE_EVIDENCE: usize = 5;

/// Field names that identify a data subject wherever they occur; `id`
/// counts only in a container carrying a personal-data signal.
const SUBJECT_NAMES: [&str; 5] = ["userid", "customerid", "accountid", "subjectid", "memberid"];

/// A proposal: the declaration item it would become and what it rests on.
struct Proposal {
    item: Value,
    evidence: Vec<Value>,
}

/// The evidence on the claims that name `key` as subject or target, leaving
/// out declarations (a proposal rests on what was found).
fn evidence_of(run: &Run, key: &str) -> Vec<Value> {
    let entity = ClaimTarget::Entity(key.to_owned());
    let mut seen = BTreeSet::new();
    let mut code = 0;
    let mut found = Vec::new();
    for claim in &run.claims {
        if claim.subject != key && claim.target != entity {
            continue;
        }
        for evidence in &claim.evidence {
            if evidence.origin == Origin::UserDeclaration {
                continue;
            }
            let value = json!({ "origin": evidence.origin, "locator": evidence.locator });
            if !seen.insert(value.to_string()) {
                continue;
            }
            if matches!(evidence.locator, EvidenceLocator::Code(_)) {
                code += 1;
                if code > MAX_CODE_EVIDENCE {
                    continue;
                }
            }
            found.push(value);
        }
    }
    found
}

/// A key as a declaration names it: without its kind and repository.
fn short(run: &Run, key: &str) -> String {
    let bare = key.split_once(':').map_or(key, |(_, rest)| rest);
    bare.replace(&format!("{}/", run.snapshot.repository), "")
}

/// A data field's container: the segment before its path.
fn container(key: &str) -> &str {
    let prefix = key.split_once("/$.").map_or(key, |(prefix, _)| prefix);
    prefix.rsplit('/').next().unwrap_or(prefix)
}

/// The container a subject identifier's field lies in: its path up to the
/// field (`prisma/Note` for `prisma/Note/$.userId`).
pub(crate) fn identifier_container(item: &Value) -> Option<&str> {
    let field = item["field"].as_str()?;
    Some(
        field
            .split_once("/$.")
            .map_or(field, |(container, _)| container),
    )
}

/// A data field's own name: the last segment of its path.
fn field_name(key: &str) -> &str {
    let path = key.rsplit('/').next().unwrap_or(key);
    path.rsplit('.').next().unwrap_or(path)
}

/// The entities of one kind, as proposals of `group`'s one-key item.
fn entities(run: &Run, kind: &str, field: &str) -> Vec<Proposal> {
    (run.entities.iter())
        .filter(|(_, found)| found.as_str() == kind)
        .map(|(key, _)| Proposal {
            item: json!({ field: short(run, key) }),
            evidence: evidence_of(run, key),
        })
        .collect()
}

/// Delete routes and actions on a model carrying a personal-data signal.
/// Candidates only: nothing uses one until the user declares it.
fn erasure_triggers(run: &Run, signalled: &BTreeSet<String>) -> Vec<Proposal> {
    let mut found = Vec::new();
    for handler in &run.claims {
        if !matches!(
            handler.predicate.as_str(),
            "route_handler" | "server_action"
        ) {
            continue;
        }
        let deletes: Vec<_> = (run.claims.iter())
            .filter(|claim| claim.subject == handler.subject && claim.predicate == "orm_site")
            .filter(|claim| {
                let ClaimTarget::Value(key) = &claim.target else {
                    return false;
                };
                let key: Value = serde_json::from_str(key).unwrap_or_default();
                key["op"] == "delete"
                    && key["model"]
                        .as_str()
                        .is_some_and(|model| signalled.contains(&model.to_lowercase()))
            })
            .collect();
        if deletes.is_empty() {
            continue;
        }
        let mut evidence = evidence_of(run, &handler.subject);
        for claim in deletes {
            for item in &claim.evidence {
                let value = json!({ "origin": item.origin, "locator": item.locator });
                if !evidence.contains(&value) {
                    evidence.push(value);
                }
            }
        }
        found.push(Proposal {
            item: json!({ "trigger": handler.subject }),
            evidence,
        });
    }
    found.sort_by_key(|proposal| proposal.item.to_string());
    found.dedup_by_key(|proposal| proposal.item.to_string());
    found
}

/// Data fields named like a subject's identifier.
fn subject_identifiers(run: &Run, signalled: &BTreeSet<String>) -> Vec<Proposal> {
    (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "data_field")
        .filter(|(key, _)| {
            let name = field_name(key).replace('_', "").to_lowercase();
            SUBJECT_NAMES.contains(&name.as_str())
                || (name == "id" && signalled.contains(&container(key).to_lowercase()))
        })
        .map(|(key, _)| Proposal {
            item: json!({ "field": short(run, key) }),
            evidence: evidence_of(run, key),
        })
        .collect()
}

/// The proposals for a run, by group, leaving out what the declarations
/// already hold.
fn propose(run: &Run, catalogue: &Catalogue, declared: &Version) -> Map<String, Value> {
    let held = |group: &str| -> Vec<&Value> {
        (declared.items.iter())
            .filter(|item| item.group == group)
            .map(|item| &item.item)
            .collect()
    };
    let signalled: BTreeSet<String> = signals(run)
        .iter()
        .map(|claim| container(&claim.subject).to_lowercase())
        .collect();

    // Recipients: organisations the code found, and every recipient (found
    // or declared) in the default activity with its role empty.
    let declared_names: Vec<String> = held("recipients")
        .iter()
        .filter_map(|item| item["organisation"].as_str().map(third_party_key))
        .collect();
    let mut found = Vec::new();
    let mut listed: Vec<(String, String)> = (held("recipients").iter())
        .filter_map(|item| item["organisation"].as_str())
        .map(|name| (third_party_key(name), name.to_owned()))
        .collect();
    let mut activity_evidence = Vec::new();
    for recipient in &recipients(run, catalogue).items {
        let Some(name) = &recipient.organisation else {
            continue;
        };
        if !recipient.in_code {
            continue;
        }
        let evidence = evidence_of(run, &recipient.key);
        for value in &evidence {
            if !activity_evidence.contains(value) {
                activity_evidence.push(value.clone());
            }
        }
        listed.push((third_party_key(name), name.clone()));
        if declared_names.contains(&third_party_key(name)) {
            continue;
        }
        let mut item = json!({ "organisation": name });
        if !recipient.hosts.is_empty() {
            item["hosts"] = json!(recipient.hosts);
        }
        found.push(Proposal { item, evidence });
    }
    listed.sort();
    listed.dedup_by(|a, b| a.0 == b.0);
    let activities = if held("processing_activities").is_empty() {
        vec![Proposal {
            item: json!({
                "name": "default",
                "recipients": listed
                    .iter()
                    .map(|(_, name)| json!({ "recipient": name, "role": null }))
                    .collect::<Vec<_>>(),
            }),
            evidence: activity_evidence,
        }]
    } else {
        Vec::new()
    };

    let mut groups = Map::new();
    for (group, proposals) in [
        ("datastores", entities(run, "datastore", "datastore")),
        ("endpoints", entities(run, "endpoint", "endpoint")),
        ("recipients", found),
        ("processing_activities", activities),
        ("erasure_triggers", erasure_triggers(run, &signalled)),
        ("subject_identifiers", subject_identifiers(run, &signalled)),
    ] {
        let held = held(group);
        let entries: Vec<Value> = proposals
            .into_iter()
            .filter_map(|mut proposal| {
                appintel_redact::redactor().redact_json(&mut proposal.item);
                if held.contains(&&proposal.item) {
                    return None;
                }
                let mut entry = json!({ "proposed": proposal.item, "evidence": proposal.evidence });
                appintel_redact::redactor().redact_json(&mut entry);
                Some(entry)
            })
            .collect();
        if !entries.is_empty() {
            groups.insert(group.to_owned(), Value::Array(entries));
        }
    }
    groups
}

/// Write the skeleton into the proposals file, replacing the groups
/// `analyze` owns. The declarations file is never touched, so a re-run
/// keeps the user's edits to it. A proposal the user made by answering a
/// question stays in its group until the declarations hold it; when the
/// skeleton proposes the same item, its entry carries the answer. A subject
/// identifier answered or declared for a container replaces the skeleton's
/// other candidates for it.
pub(crate) fn write(context: &Context, run: &Run, catalogue: &Catalogue) -> io::Result<()> {
    let declared = context.proposed();
    let mut groups = proposal_groups(&context.files.proposals)?;
    let mut answered: Vec<(&str, Vec<Value>)> = Vec::new();
    for group in OWNED {
        let Some(Value::Array(entries)) = groups.remove(group) else {
            continue;
        };
        let kept = (entries.into_iter())
            .filter(|entry| entry.get("answers").is_some())
            .filter(|entry| {
                !(declared.items.iter())
                    .any(|item| item.group == group && item.item == entry["proposed"])
            })
            .collect();
        answered.push((group, kept));
    }
    groups.extend(propose(run, catalogue, &declared));
    for (group, kept) in answered {
        for entry in kept {
            let entries = groups
                .entry(group)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .expect("a proposals group is a list");
            match entries
                .iter_mut()
                .find(|e| e["proposed"] == entry["proposed"])
            {
                Some(same) => same["answers"] = entry["answers"].clone(),
                None => entries.push(entry),
            }
        }
    }
    if let Some(Value::Array(entries)) = groups.get_mut("subject_identifiers") {
        let settled: BTreeSet<String> = (entries.iter())
            .filter(|entry| entry.get("answers").is_some())
            .map(|entry| &entry["proposed"])
            .chain(
                (declared.items.iter())
                    .filter(|item| item.group == "subject_identifiers")
                    .map(|item| &item.item),
            )
            .filter_map(identifier_container)
            .map(str::to_owned)
            .collect();
        entries.retain(|entry| {
            entry.get("answers").is_some()
                || identifier_container(&entry["proposed"])
                    .is_none_or(|container| !settled.contains(container))
        });
        if entries.is_empty() {
            groups.remove("subject_identifiers");
        }
    }
    store(&context.files.proposals, groups)
}

/// The proposals file's groups; none when it does not exist yet.
pub(crate) fn proposal_groups(path: &Path) -> io::Result<Map<String, Value>> {
    Ok(
        match context::load(path, SCHEMAS.proposals, "proposals file")? {
            Some(Value::Object(groups)) => groups,
            _ => Map::new(),
        },
    )
}

/// Write `groups` as the proposals file, after validating them.
pub(crate) fn store(path: &Path, groups: Map<String, Value>) -> io::Result<()> {
    let value = Value::Object(groups);
    SCHEMAS
        .schemas
        .validate(&value, SCHEMAS.proposals)
        .map_err(|e| invalid(format!("proposals file: {e:#}")))?;
    let mut text = String::from(
        "# Written by `appintel analyze` and `appintel questions answer`. Proposals are not declarations and count for nothing.\n\
         # `appintel context accept <group>` copies a group into the declarations file.\n",
    );
    if value.as_object().is_some_and(Map::is_empty) {
        text.push_str("{}\n");
    } else {
        emit(&value, 0, &mut text);
    }
    fs::write(path, text)
}

/// `value` as block YAML. Strings are JSON strings, which YAML reads as
/// double-quoted ones; keys are the schemas' own identifiers.
fn emit(value: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, value) in map {
                let _ = write!(out, "{pad}{key}:");
                match value {
                    block if is_block(block) => {
                        out.push('\n');
                        emit(block, indent + 2, out);
                    }
                    scalar => {
                        let _ = writeln!(out, " {}", flow(scalar));
                    }
                }
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for item in items {
                match item {
                    block if is_block(block) => {
                        let mut nested = String::new();
                        emit(block, indent + 2, &mut nested);
                        let _ = write!(out, "{pad}- {}", &nested[indent + 2..]);
                    }
                    scalar => {
                        let _ = writeln!(out, "{pad}- {}", flow(scalar));
                    }
                }
            }
        }
        scalar => {
            let _ = writeln!(out, "{pad}{}", flow(scalar));
        }
    }
}

/// A non-empty object or array, which block style spreads over lines.
fn is_block(value: &Value) -> bool {
    match value {
        Value::Object(map) => !map.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => false,
    }
}

fn flow(value: &Value) -> String {
    value.to_string()
}

/// The result of `context accept`.
pub(crate) struct Accepted {
    pub added: usize,
    pub proposed: usize,
}

/// Copy the proposals of `group` into the declarations file: the items it
/// does not hold already, as new entries at the end of the group (or the
/// group, at the end of the file; a single-object group is only ever
/// added). Everything else in the file is kept as written, comments
/// included. A group the file does not write as a block list is refused,
/// never rewritten. Nothing is approved.
pub(crate) fn accept(context: &Context, group: &str) -> io::Result<Accepted> {
    let proposals = context::load(
        &context.files.proposals,
        SCHEMAS.proposals,
        "proposals file",
    )?;
    let proposed: Vec<Value> = (proposals.as_ref())
        .and_then(|groups| groups.get(group))
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .map(|entry| entry["proposed"].clone())
                .collect()
        })
        .unwrap_or_default();
    if proposed.is_empty() {
        return Err(invalid(format!("no proposals for group {group}")));
    }
    let path = &context.files.declarations;
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let declared = match yaml_document(&text).map_err(invalid)? {
        Value::Object(groups) => groups,
        _ => return Err(invalid("declarations file: not a mapping".into())),
    };
    let held: Vec<Value> = match declared.get(group) {
        Some(Value::Array(items)) => items.clone(),
        Some(single) => vec![single.clone()],
        None => Vec::new(),
    };
    let held_text: Vec<String> = held.iter().map(canonical).collect();
    let mut added: Vec<Value> = Vec::new();
    for item in &proposed {
        if !held_text.contains(&canonical(item)) && !added.contains(item) {
            added.push(item.clone());
        }
    }
    // A single-object group takes one item, and never replaces a declared one.
    if SINGLE.contains(&group) {
        added.truncate(usize::from(held.is_empty()));
    }
    if added.is_empty() {
        return Ok(Accepted {
            added: 0,
            proposed: proposed.len(),
        });
    }

    let mut merged = declared.clone();
    if SINGLE.contains(&group) {
        merged.insert(group.to_owned(), added[0].clone());
    } else {
        let mut items = held;
        items.extend(added.iter().cloned());
        merged.insert(group.to_owned(), Value::Array(items));
    }
    let merged = Value::Object(merged);
    SCHEMAS
        .schemas
        .validate(&merged, SCHEMAS.declarations)
        .map_err(|e| invalid(format!("declarations file after accepting {group}: {e:#}")))?;
    let added_value = if SINGLE.contains(&group) {
        added[0].clone()
    } else {
        Value::Array(added.clone())
    };
    let edited = insert(&text, group, &added_value, declared.contains_key(group))
        .filter(|edited| yaml_document(edited).ok().as_ref() == Some(&merged))
        .ok_or_else(|| {
            invalid(format!(
                "the declarations file writes {group} in a layout `context accept` cannot \
                 extend without rewriting the file and losing its comments; add these items \
                 to {group} by hand:\n{}",
                serde_json::to_string_pretty(&added_value).expect("JSON serialises")
            ))
        })?;
    fs::write(path, edited)?;
    Ok(Accepted {
        added: added.len(),
        proposed: proposed.len(),
    })
}

/// `text` with `added` (a list group's new items, or a single-object
/// group's object) added to `group`, keeping everything else as it is;
/// `None` when the group is not a block list this can extend.
fn insert(text: &str, group: &str, added: &Value, present: bool) -> Option<String> {
    if !present {
        let mut out = text.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        let _ = writeln!(out, "{group}:");
        emit(added, 2, &mut out);
        return Some(out);
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|line| *line == format!("{group}:"))?;
    let mut last = None;
    let mut indent = None;
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        let trimmed = line.trim_start();
        let top = !line.starts_with(' ') && !trimmed.starts_with("- ") && *line != "-";
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            if top {
                break;
            }
            last = Some(index);
            if indent.is_none() && trimmed.starts_with('-') {
                indent = Some(line.len() - trimmed.len());
            }
        } else if top && !trimmed.is_empty() {
            // A comment at the left edge belongs to what follows.
            break;
        }
    }
    let (last, indent) = (last?, indent?);
    let mut block = String::new();
    emit(added, indent, &mut block);
    let mut out: Vec<&str> = lines[..=last].to_vec();
    out.extend(block.lines());
    out.extend(&lines[last + 1..]);
    Some(out.join("\n") + "\n")
}
