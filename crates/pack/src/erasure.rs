//! Requirement 9's technical and documentation rows (`gdpr-pack.md` section
//! 4.2): erasure reaches each data container and each processor holding the
//! subject's data, and every holder has an erasure route.
//!
//! The erasure trigger and each container's subject identifier are declared
//! (glossary); undeclared, the technical rows are unknown with a question. A
//! deletion counts for a container only when it selects by the subject
//! identifier, on the container or on a container whose deletion cascades to
//! it, and when it is reachable from the trigger. The application computes
//! reachability over resolved call edges and appends it as [`REACH`] claims,
//! because the pack reads claims only.

use crate::decisions::Decisions;
use crate::declarations::{declared, declared_claims, refs, system};
use crate::personal_data::{DECLARED, SIGNAL};
use crate::resolution::{Reader, Resolution, question};
use crate::{
    Inputs, Inventory, Item, Recipient, inventory_obligation, recipients, third_party_key,
};
use appintel_model::{Cond, CondResult, Coverage, Gap, GapReason, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, QuestionKind, Run};
use serde_json::Value as Json;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// A declared erasure trigger, on the system: `function:<path>#<symbol>`.
pub const TRIGGER: &str = "gdpr:erasure_trigger";
/// A declared subject identifier, on the system: a `data_field:` key.
pub const IDENTIFIER: &str = "gdpr:subject_identifier";
/// A recorded erasure process: the subject is `holder:<name>`.
pub const PROCESS: &str = "gdpr:erasure_process";
/// A recipient's role in a processing activity: `<third party key>=<role>`.
pub const ROLE: &str = "gdpr:recipient_role";
/// Whether a recipient stores the subject's personal data, as declared.
pub const STORES: &str = "gdpr:stores_personal_data";
/// Derived by the application: whether the function a delete or update site
/// lies in is reachable from a declared trigger, as `<verdict>|<trigger>`.
pub const REACH: &str = "gdpr:erasure_reach";

/// Whether a function is reachable from a trigger over resolved calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Reachable,
    /// No path, and no unresolved call in the functions searched.
    Unreachable,
    /// No path found, but unresolved calls may hide one.
    Undecided,
    /// The trigger names no function found in the code.
    NotFound,
}

impl Reach {
    fn as_str(self) -> &'static str {
        match self {
            Reach::Reachable => "reachable",
            Reach::Unreachable => "unreachable",
            Reach::Undecided => "undecided",
            Reach::NotFound => "not_found",
        }
    }

    fn parse(text: &str) -> Option<Reach> {
        [
            Reach::Reachable,
            Reach::Unreachable,
            Reach::Undecided,
            Reach::NotFound,
        ]
        .into_iter()
        .find(|reach| reach.as_str() == text)
    }
}

/// The target of a [`REACH`] claim.
pub fn reach_value(reach: Reach, trigger: &str) -> String {
    format!("{}|{trigger}", reach.as_str())
}

/// The triggers declared in `run`'s claims, as `<path>#<symbol>`, read as
/// the erasure checks read them.
pub fn erasure_triggers(run: &Run) -> BTreeSet<String> {
    let resolution = Resolution::new(run);
    let reader = Reader::technical(run, &resolution);
    declared(&reader, TRIGGER)
        .map(|(_, value)| trigger_symbol(value).to_owned())
        .collect()
}

fn trigger_symbol(declared: &str) -> &str {
    declared.strip_prefix("function:").unwrap_or(declared)
}

/// A delete, update or raw site, or another write that may delete related
/// records, as the extractor recorded it.
struct Op<'a> {
    /// The subject of the claim: `function:<path>#<symbol>`, or a module.
    scope: &'a str,
    orm: String,
    model: String,
    kind: String,
    /// The fields the where clause names; `None` when not static.
    where_fields: Option<Vec<String>>,
    /// Whether its payload may delete records of a related model.
    may_delete_related: bool,
    at: String,
    claim: &'a Claim,
}

fn operations<'a>(reader: &Reader<'a>) -> Vec<Op<'a>> {
    let mut ops = Vec::new();
    for claim in reader.claims(&["orm_site"]) {
        let ClaimTarget::Value(text) = &claim.target else {
            continue;
        };
        let Ok(Json::Object(key)) = serde_json::from_str::<Json>(text) else {
            continue;
        };
        let field = |name: &str| key.get(name).and_then(Json::as_str).unwrap_or_default();
        let kind = field("op");
        let may_delete_related = key.get("may_delete_related") == Some(&Json::Bool(true));
        if !matches!(kind, "delete" | "update" | "raw" | "unresolved") && !may_delete_related {
            continue;
        }
        let at = (claim.evidence.iter())
            .find_map(|evidence| evidence.locator.as_code())
            .map(|code| format!("{}:{}", code.path, code.sl))
            .unwrap_or_default();
        ops.push(Op {
            scope: claim.subject.as_str(),
            orm: field("orm").to_owned(),
            model: field("model").to_owned(),
            kind: kind.to_owned(),
            where_fields: key.get("where_fields").and_then(Json::as_array).map(|a| {
                a.iter()
                    .filter_map(|f| f.as_str().map(str::to_owned))
                    .collect()
            }),
            may_delete_related,
            at,
            claim,
        });
    }
    ops
}

/// The functions that hold a delete, update or raw site, as `<path>#<symbol>`,
/// read as the erasure checks read them.
pub fn deleting_functions(run: &Run) -> BTreeSet<String> {
    let resolution = Resolution::new(run);
    let reader = Reader::technical(run, &resolution);
    (operations(&reader).into_iter())
        .filter_map(|op| op.scope.strip_prefix("function:").map(str::to_owned))
        .collect()
}

/// A container of data fields: a Prisma model or a Drizzle table.
struct Container {
    orm: String,
    name: String,
    /// Its data field entities.
    fields: Vec<String>,
}

impl Container {
    fn key(&self) -> String {
        format!("data_container:{}/{}", self.orm, self.name)
    }
}

fn containers(run: &Run) -> Vec<Container> {
    let prefix = format!("data_field:{}/", run.snapshot.repository);
    let mut found: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (key, kind) in &run.entities {
        if kind != "data_field" {
            continue;
        }
        let Some((container, _)) = (key.strip_prefix(&prefix)).and_then(|k| k.split_once("/$"))
        else {
            continue;
        };
        let Some((orm, name)) = container.split_once('/') else {
            continue;
        };
        found
            .entry((orm.to_owned(), name.to_owned()))
            .or_default()
            .push(key.clone());
    }
    found
        .into_iter()
        .map(|((orm, name), fields)| Container { orm, name, fields })
        .collect()
}

/// The schema's cascades: for each container, the containers whose deletion
/// deletes its rows, and whether some cascade names a container not in sight.
struct Cascades<'a> {
    parents: BTreeMap<(String, String), BTreeSet<String>>,
    /// The claims stating each container's cascades.
    claims: BTreeMap<(String, String), Vec<&'a Claim>>,
}

impl<'a> Cascades<'a> {
    fn read(reader: &Reader<'a>) -> Cascades<'a> {
        let mut parents: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        let mut claims: BTreeMap<(String, String), Vec<&Claim>> = BTreeMap::new();
        for claim in reader.claims(&["cascade_relation"]) {
            let ClaimTarget::Value(text) = &claim.target else {
                continue;
            };
            let Ok(key) = serde_json::from_str::<Json>(text) else {
                continue;
            };
            let field = |name: &str| key[name].as_str().unwrap_or_default().to_owned();
            parents
                .entry((field("orm"), field("container")))
                .or_default()
                .insert(field("references"));
            (claims
                .entry((field("orm"), field("container")))
                .or_default())
            .push(claim);
        }
        Cascades { parents, claims }
    }

    /// The claims stating the cascades of `container` and its ancestors.
    fn stating(&self, container: &Container, ancestors: &BTreeSet<String>) -> Vec<&'a Claim> {
        (std::iter::once(&container.name).chain(ancestors))
            .filter_map(|name| self.claims.get(&(container.orm.clone(), name.clone())))
            .flatten()
            .copied()
            .collect()
    }

    /// The containers whose deletion reaches `container`, through any chain
    /// of cascades, and whether a chain ends at a container not in sight.
    fn ancestors(&self, container: &Container) -> (BTreeSet<String>, bool) {
        let mut seen = BTreeSet::new();
        let mut open = false;
        let mut pending = vec![container.name.clone()];
        while let Some(name) = pending.pop() {
            for parent in (self.parents.get(&(container.orm.clone(), name)))
                .into_iter()
                .flatten()
            {
                if parent == "unresolved" {
                    open = true;
                } else if parent != &container.name && seen.insert(parent.clone()) {
                    pending.push(parent.clone());
                }
            }
        }
        (seen, open)
    }
}

/// How one operation bears on a container's erasure.
enum Bearing {
    /// A deletion selecting by the subject identifier.
    Targets,
    /// A resolved operation that does not select by it.
    Other,
    /// Some part of it is not resolved: why.
    Unresolved(String),
}

/// What a read of the claims gives every item.
struct Facts<'a> {
    ops: Vec<Op<'a>>,
    cascades: Cascades<'a>,
    /// The triggers declared.
    triggers: Vec<&'a str>,
    trigger_claims: Vec<&'a Claim>,
    repository: &'a str,
    /// Declared subject identifiers, as data field keys, with their claims.
    identifiers: Vec<(&'a str, &'a Claim)>,
    /// A function's reach from each trigger, with its claim.
    reach: BTreeMap<&'a str, Vec<(&'a str, Reach, &'a Claim)>>,
}

impl<'a> Facts<'a> {
    fn read(reader: &Reader<'a>) -> Facts<'a> {
        let mut reach: BTreeMap<&str, Vec<(&str, Reach, &Claim)>> = BTreeMap::new();
        for claim in reader.claims(&[REACH]) {
            let ClaimTarget::Value(value) = &claim.target else {
                continue;
            };
            if let Some((verdict, trigger)) = value.split_once('|')
                && let Some(verdict) = Reach::parse(verdict)
                && let Some(function) = claim.subject.strip_prefix("function:")
            {
                reach
                    .entry(function)
                    .or_default()
                    .push((trigger, verdict, claim));
            }
        }
        let triggers: Vec<(&str, &str, &Claim)> = declared_claims(reader, TRIGGER).collect();
        Facts {
            ops: operations(reader),
            cascades: Cascades::read(reader),
            triggers: (triggers.iter())
                .map(|(_, value, _)| trigger_symbol(value))
                .collect(),
            trigger_claims: triggers.iter().map(|(_, _, claim)| *claim).collect(),
            repository: reader.run.snapshot.repository.as_str(),
            identifiers: declared_claims(reader, IDENTIFIER)
                .map(|(_, field, claim)| (field, claim))
                .collect(),
            reach,
        }
    }

    /// The fields declared to identify the subject in the container, as
    /// paths, in order. More than one leaves it undecided which a deletion is
    /// judged by.
    fn identifiers(&self, orm: &str, name: &str) -> BTreeSet<&'a str> {
        let prefix = format!("data_field:{}/{orm}/{name}/", self.repository);
        (self.identifiers.iter())
            .filter_map(|(key, _)| key.strip_prefix(prefix.as_str()))
            .collect()
    }

    /// The claims declaring the container's subject identifiers.
    fn identifier_claims(&self, orm: &str, name: &str) -> Vec<&'a Claim> {
        let prefix = format!("data_field:{}/{orm}/{name}/", self.repository);
        (self.identifiers.iter())
            .filter(|(key, _)| key.starts_with(prefix.as_str()))
            .map(|(_, claim)| *claim)
            .collect()
    }

    /// The reach claims of an operation's function.
    fn reach_claims(&self, scope: &str) -> Vec<&'a Claim> {
        (scope.strip_prefix("function:"))
            .and_then(|function| self.reach.get(function))
            .map_or(Vec::new(), |verdicts| {
                verdicts.iter().map(|(_, _, c)| *c).collect()
            })
    }

    /// Whether the function of an operation is reachable from a trigger, and
    /// the trigger it is reachable from.
    fn reach(&self, scope: &str) -> (Reach, Option<&'a str>) {
        let Some(function) = scope.strip_prefix("function:") else {
            // Module-level code is not called from a trigger.
            return (Reach::Undecided, None);
        };
        let verdicts = self.reach.get(function).map_or(&[][..], Vec::as_slice);
        let mut worst = Reach::Unreachable;
        for trigger in &self.triggers {
            let found = (verdicts.iter())
                .find(|(t, _, _)| t == trigger)
                .map_or(Reach::Undecided, |(_, reach, _)| *reach);
            match found {
                Reach::Reachable => return (Reach::Reachable, Some(*trigger)),
                Reach::Unreachable => {}
                _ => worst = Reach::Undecided,
            }
        }
        (worst, None)
    }
}

/// The item of one container for the datastore row, and the questions it
/// asks.
///
/// `may_hold` is whether its eligibility is not false: with no trigger
/// declared, such a container still asks for its subject identifier, so
/// both inputs the row needs are asked for at once.
fn container_property(
    reader: &Reader,
    evidence: &Facts,
    container: &Container,
    may_hold: bool,
    extraction_complete: bool,
) -> ReqResult {
    let label = container.key();
    // What the value was decided from: the triggers, and each operation
    // that bears on the container with its identifiers, reach and cascades.
    let cited: RefCell<Vec<&Claim>> = RefCell::default();
    let check = |value, statement: String| {
        ReqResult::check(&label, value, Coverage::complete(&statement))
            .citing(refs(cited.borrow().iter().copied()))
    };
    let ask_identifier = |name: &str| {
        reader.ask(question(
            IDENTIFIER,
            &format!("data_container:{}/{name}", container.orm),
            QuestionKind::MissingDeclaration,
            AnswerSchema::EntityReference {
                kind: "data_field".into(),
            },
            &format!("which field identifies the data subject in {name}? Declare it as a subject identifier"),
        ));
    };
    if evidence.triggers.is_empty() {
        let mut statement =
            "no erasure trigger declared; question: which function receives an erasure request?"
                .to_owned();
        if may_hold
            && evidence
                .identifiers(&container.orm, &container.name)
                .is_empty()
        {
            ask_identifier(&container.name);
            statement.push_str(&format!(
                "; no subject identifier declared for {}; question: which field identifies the data subject?",
                container.name
            ));
        }
        return check(Value::Unknown, statement);
    }
    cited.borrow_mut().extend(&evidence.trigger_claims);
    let (ancestors, open_cascade) = evidence.cascades.ancestors(container);
    let mut targets_unreached: Vec<String> = Vec::new();
    let mut unresolved: Vec<String> = Vec::new();
    let mut others = 0usize;
    let mut missing: BTreeSet<&str> = BTreeSet::new();
    let mut reached_by: Option<String> = None;
    for op in &evidence.ops {
        let same_orm = op.orm == container.orm || op.orm == "unresolved";
        let on_container = op.model == container.name && same_orm;
        let on_ancestor = ancestors.contains(&op.model) && same_orm;
        let anywhere = op.model == "unresolved" && same_orm;
        let shown = format!("{} on {} at {}", op.kind, op.model, op.at);
        let nested = op.may_delete_related && same_orm;
        if anywhere || on_container || on_ancestor || nested {
            let mut cited = cited.borrow_mut();
            cited.push(op.claim);
            cited.extend(evidence.reach_claims(op.scope));
            cited.extend(evidence.identifier_claims(&container.orm, &op.model));
            if on_ancestor {
                cited.extend(evidence.cascades.stating(container, &ancestors));
            }
        }
        if anywhere {
            unresolved.push(format!("{shown}: its table is not resolved"));
            continue;
        }
        if nested {
            unresolved.push(format!("{shown}: it may delete related records"));
        }
        if op.kind == "upsert" {
            continue;
        }
        // An update never cascades to other containers.
        let counts =
            (on_container) || (on_ancestor && matches!(op.kind.as_str(), "delete" | "raw"));
        if !counts {
            continue;
        }
        let bearing = match (op.kind.as_str(), &op.where_fields) {
            ("raw" | "unresolved", _) => {
                Bearing::Unresolved(format!("{shown}: not a call the extractor could read"))
            }
            (_, None) => Bearing::Unresolved(format!("{shown}: its where clause is not static")),
            (kind, Some(fields)) => {
                let identifiers = evidence.identifiers(&container.orm, &op.model);
                let several = identifiers.len() > 1;
                match identifiers.first().copied() {
                    _ if several => Bearing::Unresolved(format!(
                        "{shown}: several subject identifiers declared for {}: {}; which one identifies the subject is not decided",
                        op.model,
                        identifiers
                            .iter()
                            .map(|path| path.trim_start_matches("$."))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                    None => {
                        missing.insert(op.model.as_str());
                        Bearing::Unresolved(format!(
                            "{shown}: no subject identifier declared for {}",
                            op.model
                        ))
                    }
                    Some(id) if fields.iter().any(|f| f == id) => {
                        if kind == "delete" {
                            Bearing::Targets
                        } else {
                            Bearing::Unresolved(format!(
                                "{shown}: an update by the subject identifier may or may not anonymise"
                            ))
                        }
                    }
                    Some(_) => Bearing::Other,
                }
            }
        };
        match bearing {
            // It may not be a database call at all, so it shows nothing.
            Bearing::Targets | Bearing::Other if op.orm == "unresolved" => {
                unresolved.push(format!("{shown}: unresolved ORM"));
            }
            Bearing::Other => others += 1,
            Bearing::Unresolved(why) => unresolved.push(why),
            Bearing::Targets => {
                let via = if on_container {
                    shown.clone()
                } else {
                    format!("{shown}, cascading to {}", container.name)
                };
                match evidence.reach(op.scope) {
                    (Reach::Reachable, trigger) => {
                        reached_by.get_or_insert_with(|| {
                            format!("{via} in {}, reachable from {}", op.scope, trigger.unwrap_or_default())
                        });
                    }
                    (Reach::Unreachable, _) => {
                        targets_unreached.push(format!("{via} in {}: not reachable from the trigger", op.scope))
                    }
                    _ => targets_unreached.push(format!(
                        "{via} in {}: reachability from the trigger is undecided (unresolved calls)",
                        op.scope
                    )),
                }
            }
        }
    }
    if open_cascade {
        unresolved.push("a cascade to a model that is not resolved".into());
    }
    for name in &missing {
        ask_identifier(name);
    }
    let (value, mut statement) = if let Some(reached) = reached_by {
        (Value::Satisfied, format!("erasure reaches it: {reached}"))
    } else if !targets_unreached.is_empty() {
        (
            Value::NeedsReview,
            format!(
                "a deletion that targets the subject exists but is not shown to be reachable from the erasure trigger (it may be a manual process): {}",
                targets_unreached.join("; ")
            ),
        )
    } else if !missing.is_empty() {
        (
            Value::Unknown,
            format!(
                "no subject identifier declared for {}; question: which field identifies the data subject?",
                missing.iter().copied().collect::<Vec<_>>().join(", ")
            ),
        )
    } else if !extraction_complete {
        (
            Value::NeedsReview,
            "incomplete extraction could hide a deletion".into(),
        )
    } else if !unresolved.is_empty() {
        (
            Value::NeedsReview,
            "no deletion found that targets the subject, but some operations are unresolved".into(),
        )
    } else {
        (
            Value::Violated,
            format!(
                "every operation on it is resolved and none deletes the subject's records ({others} other delete or update operations)"
            ),
        )
    };
    if !unresolved.is_empty() {
        statement.push_str(&format!(
            ". Unresolved operations: {}",
            unresolved.join("; ")
        ));
    }
    let mut result = check(value, statement);
    result.coverage.complete = extraction_complete && unresolved.is_empty();
    result
}

/// The eligibility of a container: it holds personal data, by a declared
/// category or a name signal on one of its fields that no approved manual
/// verification sets aside. Otherwise unknown, with a question.
fn container_eligible(reader: &Reader, decisions: &Decisions, container: &Container) -> CondResult {
    const LABEL: &str = "holds personal data";
    let is_field = |subject: &str| container.fields.iter().any(|f| f == subject);
    let set_aside = |subject: &str| {
        (decisions.verifications.iter()).any(|v| {
            v.claim_type == SIGNAL
                && v.subject == subject
                && v.established
                    .trim()
                    .eq_ignore_ascii_case("holds no personal data")
        })
    };
    let short = |subject: &str| subject.rsplit('/').next().unwrap_or(subject).to_owned();
    let declared: Vec<&Claim> = declared_claims(reader, DECLARED)
        .filter(|(subject, _, _)| is_field(subject))
        .map(|(_, _, claim)| claim)
        .collect();
    if !declared.is_empty() {
        let fields: Vec<String> = declared.iter().map(|c| short(&c.subject)).collect();
        return CondResult::new(
            LABEL,
            Cond::True,
            Coverage::complete(&format!("declared data categories: {}", fields.join(", "))),
        )
        .citing(refs(declared));
    }
    let signals: Vec<&Claim> = (reader.claims(&[SIGNAL]).into_iter())
        .filter(|claim| is_field(&claim.subject) && !set_aside(&claim.subject))
        .collect();
    if !signals.is_empty() {
        let fields: Vec<String> = signals.iter().map(|c| short(&c.subject)).collect();
        return CondResult::new(
            LABEL,
            Cond::True,
            Coverage::complete(&format!(
                "by name signal, at most medium confidence: {}",
                fields.join(", ")
            )),
        )
        .citing(refs(signals));
    }
    reader.ask(question(
        DECLARED,
        &container.key(),
        QuestionKind::MissingDeclaration,
        AnswerSchema::YesNoWithReference,
        &format!(
            "does {} hold personal data? Declare a category for one of its fields",
            container.key()
        ),
    ));
    CondResult::new(
        LABEL,
        Cond::Unknown,
        Coverage::incomplete(
            "no data category declared and no name signal among its fields; question: does it hold personal data?",
        ),
    )
}

fn ask_for_trigger(reader: &Reader) {
    reader.ask(question(
        TRIGGER,
        &system(reader),
        QuestionKind::MissingDeclaration,
        AnswerSchema::EntityReference {
            kind: "function".into(),
        },
        "no erasure trigger declared: which function receives a data subject's erasure request?",
    ));
}

/// The base inventory of the datastore row.
fn container_inventory(run: &Run) -> Inventory {
    let datastores: Vec<String> = (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key.clone())
        .collect();
    Inventory {
        query: "data containers found".into(),
        not_examined: match datastores.len() {
            0 => vec![],
            n => vec![format!(
                "{n} datastores found are not linked to data containers, so their contents are not examined"
            )],
        },
        gaps: match datastores.is_empty() {
            true => vec![],
            false => vec![Gap {
                reason: GapReason::DatastoreNotLinked,
                items: datastores,
            }],
        },
        absence_verified: false,
    }
}

fn container_items(reader: &Reader, decisions: &Decisions) -> (Inventory, Vec<Item>) {
    let mut inventory = container_inventory(reader.run);
    let unparsed = crate::inventory::unparsed(reader.run);
    // Files the trusted scope leaves out, and code the extractor does not read
    // (a `pages` directory).
    let excluded: BTreeSet<&str> = [
        ("scope", "not_examined"),
        ("appintel-extractor-ts", "excluded"),
    ]
    .into_iter()
    .filter_map(|(part, units)| reader.run.coverage.get(part)?.units.get(units))
    .flatten()
    .map(String::as_str)
    .collect();
    // Before this version a missing ORM site left no evidence in the stored run.
    const FIRST_COMPLETE: u32 = 25;
    let legacy = reader
        .run
        .analyser_fingerprint
        .split_whitespace()
        .any(|input| {
            input
                .strip_prefix("appintel-extractor-ts/0.1.")
                .and_then(|v| v.split('/').next())
                .and_then(|patch| patch.parse::<u32>().ok())
                .is_some_and(|patch| patch < FIRST_COMPLETE)
        });
    let extraction_complete = unparsed.is_none() && excluded.is_empty() && !legacy;
    if legacy {
        inventory.not_examined.push(format!(
            "an extractor before 0.1.{FIRST_COMPLETE} could omit operations; analyse the repository again"
        ));
    }
    if !excluded.is_empty() {
        inventory.not_examined.push(format!(
            "excluded by the trusted scope or the extractor: {}",
            excluded.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Some((statement, gap)) = unparsed {
        inventory.not_examined.push(statement);
        inventory.gaps.push(gap);
    }
    let evidence = Facts::read(reader);
    if evidence.triggers.is_empty() {
        ask_for_trigger(reader);
    }
    let items = containers(reader.run)
        .iter()
        .map(|container| {
            let eligible = container_eligible(reader, decisions, container);
            let may_hold = eligible.value != Cond::False;
            // The claims that found its fields.
            let found = (container.fields.iter())
                .flat_map(|field| reader.naming(field))
                .filter(|claim| claim.predicate == "data_field");
            Item {
                key: container.key(),
                found: refs(found),
                eligible,
                property: container_property(
                    reader,
                    &evidence,
                    container,
                    may_hold,
                    extraction_complete,
                ),
            }
        })
        .collect();
    (inventory, items)
}

/// `erasure_reaches_datastores`.
pub(crate) fn reaches_datastores(reader: &Reader, inputs: &Inputs) -> ReqResult {
    let (mut inventory, items) = container_items(reader, inputs.decisions);
    inventory.query =
        "data containers found in the analysed repository (external erasure is outside coverage)"
            .into();
    for item in &items {
        if !item.property.coverage.complete {
            inventory.not_examined.push(format!(
                "{}: {}",
                item.key, item.property.coverage.statement
            ));
        }
    }
    inventory_obligation("erasure_reaches_datastores", &inventory, &items)
}

/// Whether a recipient acts as a processor that stores the subject's data,
/// as declared. Nothing else gives either fact in M3.
fn processor_eligible(reader: &Reader, key: &str) -> CondResult {
    const LABEL: &str = "processor storing the subject's data";
    let mut cited: Vec<&Claim> = Vec::new();
    let mut roles: Vec<&str> = Vec::new();
    for (_, value, claim) in declared_claims(reader, ROLE) {
        if let Some((party, role)) = value.split_once('=')
            && party == key
        {
            roles.push(role);
            cited.push(claim);
        }
    }
    let mut stores: Vec<&str> = Vec::new();
    for (subject, value, claim) in declared_claims(reader, STORES) {
        if subject == key {
            stores.push(value);
            cited.push(claim);
        }
    }
    let role = match roles.as_slice() {
        [] => Cond::Unknown,
        roles if roles.contains(&"processor") => Cond::True,
        _ => Cond::False,
    };
    let stored = match stores.as_slice() {
        [] => Cond::Unknown,
        stores if stores.contains(&"true") => Cond::True,
        _ => Cond::False,
    };
    if role != Cond::False && roles.is_empty() {
        reader.ask(question(
            ROLE,
            key,
            QuestionKind::MissingDeclaration,
            AnswerSchema::Enum {
                options: vec![
                    "processor".into(),
                    "controller".into(),
                    "joint_controller".into(),
                ],
            },
            &format!(
                "is {key} a processor, a controller or a joint controller of the data it receives?"
            ),
        ));
    }
    if role != Cond::False && stored != Cond::False && stores.is_empty() {
        reader.ask(question(
            STORES,
            key,
            QuestionKind::MissingDeclaration,
            AnswerSchema::YesNoWithReference,
            &format!("does {key} store the data subject's personal data?"),
        ));
    }
    let statement = format!(
        "role: {}; stores the subject's data: {}",
        if roles.is_empty() {
            "not declared".into()
        } else {
            roles.join(", ")
        },
        if stores.is_empty() {
            "not declared".into()
        } else {
            stores.join(", ")
        },
    );
    CondResult::new(LABEL, role.and(stored), Coverage::complete(&statement)).citing(refs(cited))
}

/// The processor row's item: no extractor fact carries the subject's
/// identifier into a deletion call at a provider, so nothing satisfies it and
/// erasure at a processor can happen outside code: needs review, or unknown
/// while no trigger is declared.
fn processor_property(reader: &Reader, recipient: &Recipient) -> ReqResult {
    let triggers: Vec<&Claim> = declared_claims(reader, TRIGGER)
        .map(|(_, _, c)| c)
        .collect();
    if triggers.is_empty() {
        return ReqResult::check(
            &recipient.key,
            Value::Unknown,
            Coverage::complete(
                "no erasure trigger declared; question: which function receives an erasure request?",
            ),
        );
    }
    ReqResult::check(
        &recipient.key,
        Value::NeedsReview,
        Coverage::complete(
            "no deletion call at the provider that carries the subject's identifier is found; erasure at a processor can happen outside code",
        ),
    )
    .citing(refs(triggers))
}

fn processor_items(reader: &Reader, inputs: &Inputs) -> (Inventory, Vec<(Recipient, Item)>) {
    let inventory = recipients(inputs.run, inputs.catalogue);
    if declared(reader, TRIGGER).next().is_none() {
        ask_for_trigger(reader);
    }
    let items = (inventory.items.iter().cloned())
        .map(|recipient| {
            let item = Item {
                key: recipient.key.clone(),
                found: recipient.claims.clone(),
                eligible: processor_eligible(reader, &recipient.key),
                property: processor_property(reader, &recipient),
            };
            (recipient, item)
        })
        .collect();
    (
        Inventory {
            query: "recipients found".into(),
            not_examined: inventory.not_examined,
            gaps: inventory.gaps,
            absence_verified: false,
        },
        items,
    )
}

/// `erasure_reaches_processors`. Never violated.
pub(crate) fn reaches_processors(reader: &Reader, inputs: &Inputs) -> ReqResult {
    let (inventory, items) = processor_items(reader, inputs);
    let items: Vec<Item> = items.into_iter().map(|(_, item)| item).collect();
    inventory_obligation("erasure_reaches_processors", &inventory, &items)
}

/// The recorded erasure process that names the holder, if any.
fn process_for<'p, 'r>(
    processes: &'p [(&'r str, &'r str, &'r Claim)],
    names: &[String],
) -> Option<&'p (&'r str, &'r str, &'r Claim)> {
    processes
        .iter()
        .find(|(holder, _, _)| names.iter().any(|name| name.eq_ignore_ascii_case(holder)))
}

/// `erasure_route_for_every_holder`: the holders of both technical rows,
/// each with its technical item satisfied or a recorded erasure process.
/// Never violated; otherwise unknown, with a question.
pub(crate) fn route_for_every_holder(
    stated: &Reader,
    technical: &Reader,
    inputs: &Inputs,
) -> ReqResult {
    let processes: Vec<(&str, &str, &Claim)> = declared_claims(stated, PROCESS)
        .filter_map(|(subject, process, claim)| {
            Some((subject.strip_prefix("holder:")?, process, claim))
        })
        .collect();
    let property = |key: &str, technical: &ReqResult, eligible: Cond, names: Vec<String>| {
        let result =
            |value, statement: String| ReqResult::check(key, value, Coverage::complete(&statement));
        if technical.value == Value::Satisfied {
            return result(Value::Satisfied, "its technical item is satisfied".into())
                .citing(technical.claims.clone());
        }
        if let Some((_, process, claim)) = process_for(&processes, &names) {
            return result(
                Value::Satisfied,
                format!("erasure process recorded: {process}"),
            )
            .citing([claim.reference()]);
        }
        if eligible != Cond::False {
            stated.ask(question(
                PROCESS,
                &format!("holder:{}", names.first().map_or(key, String::as_str)),
                QuestionKind::DocumentationGap,
                AnswerSchema::YesNoWithReference,
                &format!("how is the data subject's data erased from {key}?"),
            ));
        }
        result(
            Value::Unknown,
            "no erasure process recorded and its technical item is not satisfied; question: how is it erased?".into(),
        )
    };
    let mut items: Vec<Item> = Vec::new();
    let found = containers(technical.run);
    let (mut inventory, held) = container_items(technical, inputs.decisions);
    for (container, item) in found.iter().zip(held) {
        let names = vec![
            container.key(),
            format!("{}/{}", container.orm, container.name),
            container.name.clone(),
        ];
        items.push(Item {
            property: property(&item.key, &item.property, item.eligible.value, names),
            key: item.key,
            found: item.found,
            eligible: item.eligible,
        });
    }
    let (processor_inventory, processors) = processor_items(technical, inputs);
    for (recipient, item) in processors {
        let mut names = vec![recipient.key.clone(), recipient.name().to_owned()];
        names.extend(recipient.hosts.iter().cloned());
        names.push(third_party_key(recipient.name()));
        items.push(Item {
            property: property(&item.key, &item.property, item.eligible.value, names),
            key: item.key,
            found: item.found,
            eligible: item.eligible,
        });
    }
    inventory.query = "data containers and recipients found".into();
    inventory
        .not_examined
        .extend(processor_inventory.not_examined);
    (inventory.gaps).extend(processor_inventory.gaps);
    inventory_obligation("erasure_route_for_every_holder", &inventory, &items)
}
