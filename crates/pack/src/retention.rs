//! Requirement 3, technical row (`gdpr-pack.md` section 4.2): a retention
//! mechanism per datastore holding personal data. A mechanism is a TTL or
//! expiry setting on a key-value datastore, or a scheduled job whose handler
//! reaches a delete on a model. A mechanism may live outside the analysed
//! repositories, so none found is needs review, never violated.

use crate::decisions::Decisions;
use crate::declarations::refs;
use crate::personal_data::{DECLARED, SIGNAL, holds_personal_data};
use crate::resolution::{Reader, question};
use crate::{Inventory, Item, inventory_obligation};
use appintel_model::{Coverage, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, QuestionKind};
use std::collections::{BTreeMap, BTreeSet};

const LABEL: &str = "retention_mechanism";
const DATABASES: [&str; 2] = ["relational", "document"];

/// The JSON object a claim carries as its value.
fn object(target: &ClaimTarget) -> Option<serde_json::Value> {
    match target {
        ClaimTarget::Value(text) => serde_json::from_str(text).ok(),
        ClaimTarget::Entity(_) => None,
    }
}

/// What the claims say about functions: the calls between them, the route
/// handlers of each endpoint, and the models each deletes from.
struct Graph<'r> {
    calls: BTreeMap<&'r str, BTreeSet<&'r str>>,
    endpoints: Vec<(&'r str, &'r str)>,
    deletes: BTreeMap<&'r str, BTreeSet<String>>,
}

impl<'r> Graph<'r> {
    fn new(reader: &Reader<'r>) -> Self {
        let mut graph = Graph {
            calls: BTreeMap::new(),
            endpoints: Vec::new(),
            deletes: BTreeMap::new(),
        };
        for claim in reader.claims(&["call_edge", "implements_endpoint", "orm_site"]) {
            let subject = claim.subject.as_str();
            match (claim.predicate.as_str(), &claim.target) {
                ("call_edge", ClaimTarget::Entity(target)) if target.starts_with("function:") => {
                    graph.calls.entry(subject).or_default().insert(target);
                }
                ("implements_endpoint", ClaimTarget::Entity(endpoint)) => {
                    graph.endpoints.push((endpoint, subject));
                }
                ("orm_site", target) => {
                    let Some(site) = object(target) else { continue };
                    if site["op"] == "delete"
                        && let Some(model) = site["model"].as_str()
                    {
                        (graph.deletes.entry(subject).or_default()).insert(model.to_owned());
                    }
                }
                _ => {}
            }
        }
        graph
    }

    /// The models deleted from by `start` or any function it calls.
    fn reaches_delete(&self, start: &str) -> BTreeSet<&str> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut models = BTreeSet::new();
        let mut pending = vec![start];
        while let Some(function) = pending.pop() {
            if !seen.insert(function) {
                continue;
            }
            if let Some(found) = self.deletes.get(function) {
                models.extend(found.iter().map(String::as_str));
            }
            if let Some(callees) = self.calls.get(function) {
                pending.extend(callees);
            }
        }
        models
    }

    /// The route handlers of the endpoints serving `path`, any method.
    fn handlers_of(&self, path: &str) -> Vec<&'r str> {
        let path = path
            .split(['?', '#'])
            .next()
            .unwrap_or(path)
            .trim_matches('/');
        (self.endpoints.iter())
            .filter(|(endpoint, _)| {
                (endpoint.rsplit_once("/http/"))
                    .and_then(|(_, route)| route.split_once('/'))
                    .is_some_and(|(_, rest)| rest.trim_matches('/') == path)
            })
            .map(|(_, handler)| *handler)
            .collect()
    }
}

/// The models with a data field that has a personal-data signal or a
/// declared category: a field key ends in `<Model>/$.<path>`.
fn personal_models(reader: &Reader) -> BTreeSet<String> {
    (reader.claims(&[SIGNAL, DECLARED]).into_iter())
        .filter_map(|claim| {
            let (model, _) = claim
                .subject
                .strip_prefix("data_field:")?
                .rsplit_once("/$.")?;
            model.rsplit('/').next().map(str::to_owned)
        })
        .collect()
}

/// The scheduled jobs whose handler reaches a delete on a model, each with
/// its claim, and the others, each described for the statement.
fn schedules<'r>(reader: &Reader<'r>) -> (Vec<(String, &'r Claim)>, Vec<String>) {
    let graph = Graph::new(reader);
    let personal_models = personal_models(reader);
    let (mut deleting, mut other) = (Vec::new(), Vec::new());
    for claim in reader.claims(&["schedule"]) {
        let Some(schedule) = object(&claim.target) else {
            continue;
        };
        let text = |name: &str| schedule[name].as_str().unwrap_or("unresolved");
        let (expression, target) = (text("expression"), text("target"));
        let at = claim
            .subject
            .strip_prefix("file:")
            .unwrap_or(&claim.subject);
        let handlers: Vec<String> = match target.strip_prefix("repo:") {
            Some(handler) => vec![format!("function:{handler}")],
            None if target.starts_with('/') => (graph.handlers_of(target).into_iter())
                .map(str::to_owned)
                .collect(),
            None => Vec::new(),
        };
        let models: BTreeSet<&str> = handlers
            .iter()
            .flat_map(|handler| graph.reaches_delete(handler))
            .collect();
        let label = format!("schedule `{expression}` at {at} running {target}");
        let (personal, other_models): (Vec<&str>, Vec<&str>) = models
            .into_iter()
            .partition(|model| personal_models.contains(*model));
        if !personal.is_empty() {
            deleting.push((
                format!("{label} reaches a delete on {}", personal.join(", ")),
                claim,
            ));
        } else if other_models.is_empty() {
            other.push(label);
        } else {
            other.push(format!(
                "{label} (no personal data in {})",
                other_models.join(", ")
            ));
        }
    }
    (deleting, other)
}

/// The expiry settings found, each described for the statement, with its
/// claim.
fn expiries<'r>(reader: &Reader<'r>) -> Vec<(String, &'r Claim)> {
    (reader.claims(&["expiry_setting"]).into_iter())
        .filter_map(|claim| {
            let setting = object(&claim.target)?;
            let at = claim
                .subject
                .strip_prefix("file:")
                .unwrap_or(&claim.subject);
            Some((
                format!(
                    "{} {} with expiry {}s at {at}",
                    setting["package"].as_str()?,
                    setting["operation"].as_str()?,
                    setting["seconds"].as_str()?
                ),
                claim,
            ))
        })
        .collect()
}

pub(crate) fn retention_mechanism(reader: &Reader, decisions: &Decisions) -> ReqResult {
    let datastores: Vec<&String> = (reader.run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key)
        .collect();
    let typed = reader.claims(&["datastore_type"]);
    let types: BTreeMap<&str, &str> = (typed.iter())
        .filter_map(|claim| match &claim.target {
            ClaimTarget::Value(kind) => Some((claim.subject.as_str(), kind.as_str())),
            ClaimTarget::Entity(_) => None,
        })
        .collect();
    let kind_of = |key: &str| types.get(key).copied().unwrap_or("unknown");
    let none = Vec::new();
    let expiries = expiries(reader);
    let (deleting, other_schedules) = schedules(reader);
    // A model is not linked to a datastore, so a deleting schedule is
    // credited to the one database found, never to one of several.
    let databases = (datastores.iter())
        .filter(|key| DATABASES.contains(&kind_of(key)))
        .count();

    let items: Vec<Item> = datastores
        .iter()
        .map(|key| {
            let kind = kind_of(key);
            let found = match kind {
                "key_value" => &expiries,
                kind if DATABASES.contains(&kind) && databases == 1 => &deleting,
                _ => &none,
            };
            let property = if found.is_empty() {
                reader.ask(question(
                    LABEL,
                    key,
                    QuestionKind::DocumentationGap,
                    AnswerSchema::YesNoWithReference,
                    &format!(
                        "no retention mechanism found for {key}: is there a TTL, lifecycle \
                         rule or scheduled deletion outside the analysed code?"
                    ),
                ));
                let why = match kind {
                    kind if DATABASES.contains(&kind) && databases > 1 => {
                        "several databases found and no delete is linked to one"
                    }
                    "key_value" | "relational" | "document" => "none found in the code",
                    _ => "no mechanism is read for this kind of datastore",
                };
                ReqResult::check(
                    key,
                    Value::NeedsReview,
                    Coverage::complete(&format!(
                        "no retention mechanism: {why}; question: is there one outside the \
                         analysed code?"
                    )),
                )
            } else {
                ReqResult::check(
                    key,
                    Value::Satisfied,
                    Coverage::complete(&format!(
                        "retention mechanism: {}",
                        found
                            .iter()
                            .map(|(m, _)| m.as_str())
                            .collect::<Vec<_>>()
                            .join("; ")
                    )),
                )
            };
            // The datastore's kind, which chose where to look, and what was found.
            let kind_claims = typed.iter().copied().filter(|claim| claim.subject == **key);
            let property = property.citing(refs(kind_claims.chain(found.iter().map(|(_, c)| *c))));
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
    if !other_schedules.is_empty() {
        result.coverage.statement.push_str(&format!(
            "; schedules not counted (no delete on a model with personal data reached): {}",
            other_schedules.join(", ")
        ));
    }
    result
}
