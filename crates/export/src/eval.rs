//! The conformance export, `appintel-eval/1` (decision 0016, spec #170):
//! configuration D's evaluation document, mapped from what the store holds.
//! Its meaning is `docs/evaluation/appintel-eval-1/semantics.md`.
//!
//! Each section is one function, so the tickets that fill what the store
//! does not hold yet extend one section each. Nothing is read from
//! statement text. Locators carry repository-relative paths and hashes only
//! (decision 0006), and every string of the document passes the redactor.

use appintel_model::{ClaimRef, EvidenceLocator};
use appintel_store::{
    Claim, ClaimTarget, Evaluation, OpenQuestion, ResultChild, ResultObject, Run,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

pub const FORMAT: &str = "appintel-eval/1";
/// The schema version the document is written against.
pub const VERSION: &str = "1.2.0";

/// The schema's entity kinds that a native key names with the same prefix.
const KINDS: [&str; 24] = [
    "system",
    "repository",
    "service",
    "endpoint",
    "datastore",
    "message_topic",
    "external_host",
    "infrastructure_resource",
    "environment",
    "deployed_instance",
    "file",
    "function",
    "symbol",
    "data_field",
    "data_category",
    "data_subject",
    "purpose",
    "business_process",
    "actor",
    "third_party",
    "jurisdiction",
    "flow",
    "external_symbol",
    "sink_site",
];

/// Every claim the document cites, with its document-local id: the run's
/// claims, then the evaluation's declarations, then the claims it derived
/// (`personal_data_signal`, `gdpr:erasure_reach`), each list in its stored
/// order, skipping the claims the document cannot hold: one with no
/// evidence, or whose subject or object names no entity of the schema.
struct Claims<'a> {
    list: Vec<(String, &'a Claim)>,
    /// Each claim's position in `list`, by the identity results cite it by.
    by_ref: BTreeMap<ClaimRef, Vec<usize>>,
}

impl<'a> Claims<'a> {
    fn new(run: &'a Run, evaluation: &'a Evaluation) -> Self {
        let all = (run.claims.iter())
            .chain(&evaluation.declarations)
            .chain(&evaluation.derived);
        // The schema requires evidence, so a claim with none (an erasure
        // reach on no call path: unreachable or not found) has no id.
        let repository = &run.snapshot.repository;
        let holdable = |claim: &&Claim| {
            !claim.evidence.is_empty()
                && entity(&claim.subject, repository).is_some()
                && match &claim.target {
                    ClaimTarget::Entity(target) => entity(target, repository).is_some(),
                    ClaimTarget::Value(_) => true,
                }
        };
        let list: Vec<(String, &Claim)> = all
            .filter(holdable)
            .enumerate()
            .map(|(i, claim)| (format!("c{i}"), claim))
            .collect();
        let mut by_ref: BTreeMap<ClaimRef, Vec<usize>> = BTreeMap::new();
        for (at, (_, claim)) in list.iter().enumerate() {
            by_ref.entry(claim.reference()).or_default().push(at);
        }
        Claims { list, by_ref }
    }

    fn iter(&self) -> impl Iterator<Item = (&str, &'a Claim)> {
        self.list.iter().map(|(id, claim)| (id.as_str(), *claim))
    }

    /// The ids of the claims a result and every result below it cite
    /// (#180), in document order. A cited claim with no id is left out.
    fn cited(&self, own: &[ClaimRef], children: &[ResultChild]) -> Vec<&str> {
        let mut at: BTreeSet<usize> = BTreeSet::new();
        let mut pending: Vec<(&[ClaimRef], &[ResultChild])> = vec![(own, children)];
        while let Some((own, children)) = pending.pop() {
            at.extend(
                own.iter()
                    .filter_map(|r| self.by_ref.get(r))
                    .flatten()
                    .copied(),
            );
            pending.extend(children.iter().map(|c| (&c.claims[..], &c.children[..])));
        }
        at.into_iter().map(|i| self.list[i].0.as_str()).collect()
    }
}

/// Write the evaluation document for `run` and the results on its basis.
pub fn export(run: &Run, evaluation: &Evaluation, output: &mut dyn Write) -> io::Result<()> {
    let mut document = document(run, evaluation);
    appintel_redact::redactor().redact_json(&mut document);
    serde_json::to_writer_pretty(&mut *output, &document)?;
    writeln!(output)
}

fn document(run: &Run, evaluation: &Evaluation) -> Value {
    let repository = &run.snapshot.repository;
    let claims = Claims::new(run, evaluation);
    let mut subject = json!({"name": repository, "revision": run.snapshot.revision});
    if let Some(profile) = &evaluation.basis.approved_context_hash {
        subject["profile"] = profile.as_str().into();
    }
    let endpoints = endpoints(repository, &claims);
    let mut document = json!({
        "format": FORMAT,
        "version": VERSION,
        "configuration": "D",
        "subject": subject,
        "architecture": architecture(run, &claims),
        "inventory": inventory(repository, &claims),
        "flows": flows(run, &claims, &endpoints),
        "claims": claims_section(repository, &claims),
        "requirements": requirements(repository, evaluation, &claims),
        "questions": questions(repository, run, evaluation),
    });
    rename_flows(&mut document, &endpoints);
    document
}

/// Semantics §7: a trigger is `endpoint:<name>` when the operation is
/// known. The stored flow key (decision 0005) anchors at the entry
/// function, so each `entry:<function>` whose function implements exactly
/// one endpoint maps to that endpoint's anchor.
fn endpoints(repository: &str, claims: &Claims) -> BTreeMap<String, String> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, claim) in claims.iter() {
        let ("implements_endpoint", ClaimTarget::Entity(target)) =
            (claim.predicate.as_str(), &claim.target)
        else {
            continue;
        };
        let name = |key: &str| Some(entity(key, repository)?["name"].as_str()?.to_owned());
        if let (Some(function), Some(endpoint)) = (name(&claim.subject), name(target)) {
            (found.entry(format!("entry:{function}")).or_default())
                .insert(format!("endpoint:{endpoint}"));
        }
    }
    (found.into_iter())
        .filter(|(_, endpoints)| endpoints.len() == 1)
        .filter_map(|(entry, endpoints)| Some((entry, endpoints.into_iter().next()?)))
        .collect()
}

/// A flow's entity name with its trigger, and a source that is the
/// trigger's input, anchored at the endpoint when one is known.
fn flow_name(name: &str, endpoints: &BTreeMap<String, String>) -> String {
    let mut anchors: Vec<String> = name.splitn(3, '|').map(str::to_owned).collect();
    if let Some(endpoint) = endpoints.get(&anchors[0]) {
        if anchors.get(1) == Some(&format!("{}/input$", anchors[0])) {
            anchors[1] = format!("{endpoint}/input$");
        }
        anchors[0] = endpoint.clone();
    }
    anchors.join("|")
}

/// Every flow entity reference in the document named by [`flow_name`].
fn rename_flows(value: &mut Value, endpoints: &BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            if map.get("kind").and_then(Value::as_str) == Some("flow")
                && let Some(Value::String(name)) = map.get_mut("name")
            {
                *name = flow_name(name, endpoints);
            }
            map.values_mut().for_each(|v| rename_flows(v, endpoints));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| rename_flows(v, endpoints)),
        _ => {}
    }
}

/// A native key as an entity reference: the kind and the natural key with
/// the `<kind>:` prefix and every repository segment removed (semantics
/// §§4, 14). None for a key of a kind the schema has no name for.
fn entity(key: &str, repository: &str) -> Option<Value> {
    let (kind, name) = match key.split_once(':')? {
        // A holder is the entity that holds the data.
        ("holder", held) => return entity(held, repository),
        // Model §4: a container is its data field at the root path `$`.
        ("data_container", container) => ("data_field", format!("{container}/$")),
        ("pkg", _) => ("package", key.to_owned()),
        ("external", name) => ("external_symbol", name.to_owned()),
        ("sink", name) => ("sink_site", name.to_owned()),
        ("gdpr", rest) => (
            "gdpr:processing_activity",
            rest.strip_prefix("processing_activity:")?.to_owned(),
        ),
        (kind, name) if KINDS.contains(&kind) => (kind, name.to_owned()),
        _ => return None,
    };
    let name = if name == repository {
        name
    } else {
        name.replace(&format!("{repository}/"), "")
    };
    (!name.is_empty()).then(|| json!({"kind": kind, "name": name}))
}

fn evidence(evidence: &appintel_store::Evidence) -> Value {
    let locator = match &evidence.locator {
        EvidenceLocator::Code(l) => json!({
            "kind": "code",
            "path": l.path,
            "start_line": l.sl,
            "end_line": l.el,
            "start_column": l.sc,
            "end_column": l.ec,
            "start_byte": l.start_byte,
            "end_byte": l.end_byte,
            "content_sha256": l.content_sha256,
        }),
        EvidenceLocator::Declaration(l) => json!({
            "kind": "declaration",
            "item_sha256": l.item_hash,
            "context_version": l.context_version,
        }),
        EvidenceLocator::Document(l) => json!({
            "kind": "document",
            "document_sha256": l.document_sha256,
            "start_byte": l.start_byte,
            "end_byte": l.end_byte,
            "quote_sha256": l.quote_sha256,
        }),
        EvidenceLocator::Catalogue(l) => json!({
            "kind": "catalogue",
            "entry_id": l.entry_id,
            "catalogue_sha256": l.catalogue_sha256,
        }),
    };
    // The stored roles other than `opposes` (declaration, document, a flow's
    // source and sink) support.
    let role = if evidence.role == "opposes" {
        "opposes"
    } else {
        "supports"
    };
    json!({"origin": evidence.origin, "role": role, "locator": locator})
}

/// Each entity of the run that some claim locates, and each relation a run
/// claim states between two entities.
fn architecture(run: &Run, claims: &Claims) -> Value {
    let repository = &run.snapshot.repository;
    let located = |key: &str| -> Vec<Value> {
        let about = |claim: &&Claim| claim.subject == key;
        let names = |claim: &&Claim| matches!(&claim.target, ClaimTarget::Entity(t) if t == key);
        let cited: Vec<&Claim> = claims.iter().map(|(_, c)| c).filter(about).collect();
        let cited = if cited.is_empty() {
            claims.iter().map(|(_, c)| c).filter(names).collect()
        } else {
            cited
        };
        let mut found: Vec<Value> = Vec::new();
        for item in cited.iter().flat_map(|claim| &claim.evidence) {
            let item = evidence(item);
            if !found.contains(&item) {
                found.push(item);
            }
        }
        found
    };
    // An entity no claim locates (a flow candidate no engine confirmed) has
    // no evidence to cite, and the schema requires some.
    let entities: Vec<Value> = (run.entities.keys())
        .filter_map(|key| {
            let mut entity = entity(key, repository)?;
            let evidence = located(key);
            if evidence.is_empty() {
                return None;
            }
            entity["evidence"] = evidence.into();
            entity["store_id"] = key.as_str().into();
            Some(entity)
        })
        .collect();
    let relations: Vec<Value> = (claims.iter())
        .filter(|(_, claim)| claim.scope == "code")
        .filter_map(|(id, claim)| {
            let ClaimTarget::Entity(target) = &claim.target else {
                return None;
            };
            Some(json!({
                "subject": entity(&claim.subject, repository)?,
                "relation": claim.predicate,
                "object": entity(target, repository)?,
                "claims": [id],
            }))
        })
        .collect();
    json!({"entities": entities, "relations": relations})
}

/// One entry per data field with a declared or name-signalled data
/// category.
fn inventory(repository: &str, claims: &Claims) -> Value {
    let mut fields: Vec<(Value, Vec<Value>)> = Vec::new();
    for (id, claim) in claims.iter() {
        let category_claim = ["gdpr:data_category", "personal_data_signal"];
        let (true, ClaimTarget::Value(category)) = (
            category_claim.contains(&claim.predicate.as_str()),
            &claim.target,
        ) else {
            continue;
        };
        let Some(field) = entity(&claim.subject, repository).filter(|e| e["kind"] == "data_field")
        else {
            continue;
        };
        let categories = match fields.iter_mut().find(|(f, _)| *f == field) {
            Some((_, categories)) => categories,
            None => {
                fields.push((field, Vec::new()));
                &mut fields.last_mut().unwrap().1
            }
        };
        // A category both declared and signalled is one entry citing both.
        match categories
            .iter_mut()
            .find(|c| c["category"] == category.as_str())
        {
            Some(known) => known["claims"].as_array_mut().unwrap().push(id.into()),
            None => categories.push(json!({"category": category, "claims": [id]})),
        }
    }
    // shortcut: no stored claim places a field (ORM sites name a model, outbound calls and
    // flows no field), so every placement is reported not examined; fill a list when one does.
    (fields.into_iter())
        .map(|(field, categories)| {
            json!({
                "field": field["name"],
                "categories": categories,
                "collected": [],
                "stored": [],
                "logged": [],
                "sent": [],
                "not_examined": ["collected", "stored", "logged", "sent"],
            })
        })
        .collect()
}

/// Each flow an engine confirmed (a `data_reaches` claim). A candidate it
/// did not confirm is an open question, with no evidence at its ends.
fn flows(run: &Run, claims: &Claims, endpoints: &BTreeMap<String, String>) -> Value {
    let repository = &run.snapshot.repository;
    (claims.iter())
        .filter(|(_, claim)| claim.predicate == "data_reaches")
        .filter_map(|(_, claim)| {
            let name = entity(&claim.subject, repository)?;
            let name = flow_name(name["name"].as_str()?, endpoints);
            let mut anchors = name.splitn(3, '|');
            let (trigger, source, sink) = (anchors.next()?, anchors.next()?, anchors.next()?);
            let steps: Vec<Value> = claim.evidence.iter().map(evidence).collect();
            let end = |role: &str| -> Vec<Value> {
                (claim.evidence.iter())
                    .filter(|item| item.role == role)
                    .map(evidence)
                    .collect()
            };
            // A run stored before the roles (#182) has only "supports": its
            // trace steps are in order, source first, sink last.
            let (mut first, mut last) = (end("source"), end("sink"));
            if first.is_empty() {
                first.push(steps.first()?.clone());
            }
            if last.is_empty() {
                last.push(steps.last()?.clone());
            }
            Some(json!({
                "trigger": trigger,
                "source": {"anchor": source, "evidence": first},
                "sink": {"anchor": sink, "evidence": last},
                "steps": steps,
                // shortcut: a flow's source is its trigger's input, never a field, so no stored
                // claim categorises it; report the categories not examined until one does.
                "data_categories": [],
                "not_examined": ["data_categories"],
                "store_id": claim.subject,
            }))
        })
        .collect()
}

/// Every claim with an id; `Claims::new` kept only those whose subject and
/// object map, so none is dropped here and every cited id is listed.
fn claims_section(repository: &str, claims: &Claims) -> Value {
    (claims.iter())
        .map(|(id, claim)| {
            let mut out = json!({
                "id": id,
                "type": claim.predicate,
                "subject": entity(&claim.subject, repository),
                "scope": claim.scope,
                "standing": claim.standing,
                "evidence": claim.evidence.iter().map(evidence).collect::<Vec<_>>(),
            });
            match &claim.target {
                ClaimTarget::Entity(target) => out["object"] = entity(target, repository).into(),
                ClaimTarget::Value(value) => out["value"] = value.as_str().into(),
            }
            out
        })
        .collect()
}

/// A result's coverage. An item whose key names no entity of the schema is
/// left out of its list.
fn coverage(repository: &str, coverage: &appintel_store::ResultCoverage) -> Value {
    let entities = |keys: &[String]| -> Vec<Value> {
        keys.iter().filter_map(|k| entity(k, repository)).collect()
    };
    let gaps: Vec<Value> = (coverage.gaps.iter())
        .map(|gap| json!({"reason": gap.reason, "entities": entities(&gap.items)}))
        .collect();
    json!({
        "complete": coverage.complete,
        "examined": entities(&coverage.examined),
        "not_examined": entities(&coverage.not_examined),
        "gaps": gaps,
        "statement": coverage.statement,
    })
}

fn requirements(repository: &str, evaluation: &Evaluation, claims: &Claims) -> Value {
    (evaluation.requirements.iter())
        .map(|result| {
            let facets: serde_json::Map<String, Value> = (result.facets.iter())
                .map(|(name, facet)| (name.clone(), self::facet(repository, facet, claims)))
                .collect();
            json!({
                "requirement": result.requirement,
                "applicability": applicability(repository, &result.applicability, claims),
                "facets": facets,
            })
        })
        .collect()
}

fn applicability(repository: &str, result: &ResultObject, claims: &Claims) -> Value {
    let (exceptions, conditions): (Vec<Value>, Vec<Value>) = (result.children.iter())
        .map(|child| {
            json!({
                "condition": child.label,
                "value": child.value,
                "claims": claims.cited(&child.claims, &child.children),
            })
        })
        .partition(|c| {
            c["condition"]
                .as_str()
                .is_some_and(|l| l.starts_with("exception_"))
        });
    json!({
        "value": result.value,
        "coverage": coverage(repository, &result.coverage),
        "conditions": conditions,
        "exceptions": exceptions,
    })
}

/// A facet is either `all_of` over its checks, or one check. A check's
/// children are its items, each with its own value. A check and an item
/// cite the claims they and every result below them rest on.
fn facet(repository: &str, facet: &ResultObject, claims: &Claims) -> Value {
    let items = |children: &[ResultChild]| -> Vec<Value> {
        (children.iter())
            .filter_map(|item| {
                Some(json!({
                    "entity": entity(&item.label, repository)?,
                    "value": item.value,
                    "claims": claims.cited(&item.claims, &item.children),
                    "statement": item.coverage.statement,
                }))
            })
            .collect()
    };
    let checks: Vec<Value> = if facet.label == "all_of" {
        (facet.children.iter())
            .map(|check| {
                json!({
                    "check": check.label,
                    "value": check.value,
                    "coverage": coverage(repository, &check.coverage),
                    "items": items(&check.children),
                    "claims": claims.cited(&check.claims, &check.children),
                })
            })
            .collect()
    } else {
        vec![json!({
            "check": facet.label,
            "value": facet.value,
            "coverage": coverage(repository, &facet.coverage),
            "items": items(&facet.children),
            "claims": claims.cited(&facet.claims, &facet.children),
        })]
    };
    json!({"value": facet.value, "coverage": coverage(repository, &facet.coverage), "checks": checks})
}

fn questions(repository: &str, run: &Run, evaluation: &Evaluation) -> Value {
    let question = |q: &OpenQuestion| {
        Some(json!({
            "kind": q.kind,
            "claim_type": q.claim_type,
            "subject": entity(&q.subject, repository)?,
            "scope": q.scope,
            "requirements": q.ordering.dependent_requirements,
            "statement": q.reason,
        }))
    };
    (run.questions.iter().chain(&evaluation.questions))
        .filter_map(question)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::KINDS;
    use std::collections::BTreeSet;

    /// `KINDS` and the two kinds `entity` names from other prefixes are the
    /// schema's entity kinds, no more and no fewer.
    #[test]
    fn the_entity_kinds_are_the_schemas() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/evaluation/appintel-eval-1/schema.json"
        );
        let schema: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let schema: BTreeSet<&str> = (schema["$defs"]["entity_kind"]["enum"].as_array())
            .unwrap()
            .iter()
            .map(|kind| kind.as_str().unwrap())
            .collect();
        let mapped: BTreeSet<&str> = (KINDS.iter().copied())
            .chain(["package", "gdpr:processing_activity"])
            .collect();
        assert_eq!(mapped, schema);
    }

    /// Every gap reason the pack gives is one the schema defines, and the
    /// schema defines no other.
    #[test]
    fn the_gap_reasons_are_the_schemas() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/evaluation/appintel-eval-1/schema.json"
        );
        let schema: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let schema = schema["$defs"]["gap_reason"]["enum"].clone();
        let given = serde_json::to_value(appintel_model::GapReason::ALL).unwrap();
        assert_eq!(given, schema);
    }
}
