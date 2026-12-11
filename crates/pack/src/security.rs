//! Requirement 12's remaining rows (`gdpr-pack.md` section 4.2, #156):
//! encryption at rest, access control on endpoints handling personal data,
//! and personal data in logs. The first two are inventory obligations that
//! are never violated automatically; the third is a path obligation that is
//! violated on a classified field written directly in a log sink's
//! arguments and otherwise needs review.

use crate::decisions::Decisions;
use crate::declarations::{declared_claims, refs};
use crate::next_matcher;
use crate::personal_data::{
    DECLARED, SIGNAL, classify, holds_personal_data, verified_not_personal,
};
use crate::resolution::{Reader, question};
use crate::{Inventory, Item, inventory_obligation, plural};
use appintel_model::{Cond, CondResult, Coverage, GapReason, Origin, ReqResult, Value};
use appintel_store::{AnswerSchema, Claim, ClaimTarget, QuestionKind};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Where a claim's first code evidence sits, as `path:line:column`.
fn site(claim: &Claim) -> String {
    (claim.evidence.iter())
        .find_map(|evidence| evidence.locator.as_code())
        .map_or("unknown location".to_owned(), |at| {
            format!("{}:{}:{}", at.path, at.sl, at.sc)
        })
}

fn file(claim: &Claim) -> Option<&str> {
    (claim.evidence.iter())
        .find_map(|evidence| evidence.locator.as_code())
        .map(|at| at.path.as_str())
}

/// The JSON a fact claim carries as its value.
fn key(claim: &Claim) -> Json {
    match &claim.target {
        ClaimTarget::Value(text) => serde_json::from_str(text).unwrap_or(Json::Null),
        ClaimTarget::Entity(_) => Json::Null,
    }
}

fn text<'j>(key: &'j Json, field: &str) -> &'j str {
    key[field].as_str().unwrap_or_default()
}

// Encryption at rest

/// Requirement 12, encryption at rest: an inventory over datastores found,
/// eligible when they hold personal data. Satisfied by a declared measure.
/// Configuration is not read in M3, so it is never violated: without a
/// declaration an eligible item is unknown, with a question.
pub(crate) fn encryption_at_rest(reader: &Reader, decisions: &Decisions) -> ReqResult {
    const LABEL: &str = "encryption_at_rest";
    const CLAIM: &str = "encryption_at_rest";
    let run = reader.run;
    let measures: Vec<(&str, &str, &Claim)> = declared_claims(reader, CLAIM).collect();
    let datastores: Vec<&String> = (run.entities.iter())
        .filter(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key)
        .collect();
    let items: Vec<Item> = datastores
        .iter()
        .map(|datastore| {
            let eligible = holds_personal_data(reader, decisions, datastore);
            let stating: Vec<&Claim> = (measures.iter())
                .filter(|(subject, _, _)| subject == datastore)
                .map(|(_, _, claim)| *claim)
                .collect();
            let found: Vec<&str> = (measures.iter())
                .filter(|(subject, _, _)| subject == datastore)
                .map(|(_, measure, _)| *measure)
                .collect();
            let property = if found.is_empty() {
                if eligible.value != Cond::False {
                    reader.ask(question(
                        CLAIM,
                        datastore,
                        QuestionKind::MissingDeclaration,
                        AnswerSchema::YesNoWithReference,
                        &format!(
                            "is {datastore} encrypted at rest? Declare the measure, or the provider's default"
                        ),
                    ));
                }
                ReqResult::check(
                    datastore,
                    Value::Unknown,
                    Coverage::complete(
                        "no encryption at rest declared; question: is it encrypted at rest? \
                         Declare the measure, or the provider's default",
                    ),
                )
            } else {
                ReqResult::check(
                    datastore,
                    Value::Satisfied,
                    Coverage::complete(&format!(
                        "encryption at rest declared: {}",
                        found.join(", ")
                    )),
                )
                .citing(refs(stating))
            };
            Item {
                key: (*datastore).clone(),
                found: refs(reader.naming(datastore)),
                eligible,
                property,
            }
        })
        .collect();
    let mut result = inventory_obligation(
        LABEL,
        &Inventory {
            query: "datastores found".into(),
            not_examined: vec![
                "encryption configuration (declared measures only; a provider default is never read)"
                    .into(),
            ],
            gaps: vec![GapReason::EncryptionConfiguration.into()],
            absence_verified: false,
        }
        .with_unparsed(reader.run),
        &items,
    );
    let unmatched: Vec<String> = (measures.iter())
        .filter(|(subject, _, _)| !datastores.iter().any(|datastore| datastore == subject))
        .map(|(subject, measure, _)| format!("{subject} ({measure})"))
        .collect();
    if !unmatched.is_empty() {
        result.coverage.statement.push_str(&format!(
            "; declared measures matching no datastore found: {}",
            unmatched.join(", ")
        ));
    }
    result
}

// Personal data in logs

/// Requirement 12, personal data in logs: an absence obligation over the
/// fields written directly in a log sink's arguments. Violated when a
/// field's name classifies as personal data; otherwise needs review, since a
/// value can reach a sink through variables, calls and deeper paths.
pub(crate) fn no_personal_data_in_logs(reader: &Reader) -> ReqResult {
    const LABEL: &str = "no_personal_data_in_logs";
    let accesses = reader.claims(&["log_field_access"]);
    let mut personal = Vec::new();
    for claim in &accesses {
        let key = key(claim);
        let name = text(&key, "path").trim_start_matches("$.");
        if let Some(category) = classify(name) {
            personal.push(format!(
                "{name} ({category}) reaches {}.{} at {}",
                text(&key, "library"),
                text(&key, "operation"),
                site(claim)
            ));
        }
    }
    let mut statement = format!(
        "{} written directly in log sink arguments",
        match accesses.len() {
            1 => "1 field access".to_owned(),
            n => format!("{n} field accesses"),
        }
    );
    if !personal.is_empty() {
        statement.push_str(&format!("; personal-data fields: {}", personal.join("; ")));
    }
    statement.push_str(
        "; not examined: values reaching a sink through variables, calls or deeper paths, and \
         sinks other than console, pino and OpenTelemetry",
    );
    let mut coverage = Coverage::default()
        .with_gap(GapReason::IndirectLogValue, [])
        .with_gap(GapReason::OtherLogSink, []);
    if let Some((prose, gap)) = crate::inventory::unparsed(reader.run) {
        statement.push_str(&format!("; {prose}"));
        coverage = coverage.with_gap(gap.reason, gap.items);
    }
    // The functions and files whose log sink arguments were read.
    let writers: BTreeSet<&String> = accesses.iter().map(|claim| &claim.subject).collect();
    coverage.examined = writers.into_iter().cloned().collect();
    let value = if personal.is_empty() {
        Value::NeedsReview
    } else {
        Value::Violated
    };
    ReqResult::check(
        LABEL,
        value,
        Coverage {
            statement,
            ..coverage
        },
    )
}

// Access control on endpoints

/// One route registration an endpoint implements.
struct Route<'r> {
    function: &'r str,
    framework: &'r str,
    method: String,
    path: String,
    /// The Express router and the order among its registrations.
    registration: Option<(String, u64)>,
    file: &'r str,
    claim: &'r Claim,
}

struct Guard<'r> {
    function: &'r str,
    what: String,
    registration: Option<(String, u64)>,
    site: String,
    file: Option<&'r str>,
    claim: &'r Claim,
}

struct Middleware<'r> {
    framework: String,
    matchers: Vec<String>,
    registration: Option<(String, u64)>,
    site: String,
    file: Option<&'r str>,
    claim: &'r Claim,
}

fn registration(key: &Json) -> Option<(String, u64)> {
    let registration = key.get("registration")?;
    Some((
        registration["router"].as_str()?.to_owned(),
        registration["order"].as_u64()?,
    ))
}

/// What the claims say about guards, routes and what handlers call.
struct Facts<'r> {
    /// Endpoint to the functions that implement it.
    endpoints: BTreeMap<&'r str, BTreeSet<&'r str>>,
    routes: Vec<Route<'r>>,
    guards: Vec<Guard<'r>>,
    middleware: Vec<Middleware<'r>>,
    /// Function to the ORM models its sites use, with the site's claim.
    orm: BTreeMap<&'r str, Vec<(String, String, &'r Claim)>>,
    /// Function to the functions it calls.
    calls: BTreeMap<&'r str, BTreeSet<&'r str>>,
}

fn facts<'r>(reader: &Reader<'r>) -> Facts<'r> {
    let mut facts = Facts {
        endpoints: (reader.run.entities.iter())
            .filter(|(_, kind)| kind.as_str() == "endpoint")
            .map(|(endpoint, _)| (endpoint.as_str(), BTreeSet::new()))
            .collect(),
        routes: vec![],
        guards: vec![],
        middleware: vec![],
        orm: BTreeMap::new(),
        calls: BTreeMap::new(),
    };
    let predicates = [
        "implements_endpoint",
        "route_handler",
        "access_guard",
        "middleware",
        "orm_site",
        "call_edge",
    ];
    for claim in reader.claims(&predicates) {
        let subject = claim.subject.as_str();
        let key = key(claim);
        match (claim.predicate.as_str(), &claim.target) {
            ("implements_endpoint", ClaimTarget::Entity(endpoint)) => {
                if let Some(functions) = facts.endpoints.get_mut(endpoint.as_str()) {
                    functions.insert(subject);
                }
            }
            ("call_edge", ClaimTarget::Entity(target)) if target.starts_with("function:") => {
                facts.calls.entry(subject).or_default().insert(target);
            }
            ("route_handler", _) => facts.routes.push(Route {
                function: subject,
                framework: if text(&key, "framework") == "express" {
                    "express"
                } else {
                    "next_app"
                },
                method: text(&key, "method").to_owned(),
                path: text(&key, "path").to_owned(),
                registration: registration(&key),
                file: file(claim).unwrap_or_default(),
                claim,
            }),
            ("access_guard", _) => facts.guards.push(Guard {
                function: subject,
                what: format!("{}.{}", text(&key, "package"), text(&key, "operation")),
                registration: registration(&key),
                site: site(claim),
                file: file(claim),
                claim,
            }),
            ("middleware", _) => facts.middleware.push(Middleware {
                framework: text(&key, "framework").to_owned(),
                matchers: (key["matchers"].as_array().into_iter().flatten())
                    .map(|m| m.as_str().unwrap_or("unresolved").to_owned())
                    .collect(),
                registration: registration(&key),
                site: site(claim),
                file: file(claim),
                claim,
            }),
            ("orm_site", _) => facts.orm.entry(subject).or_default().push((
                text(&key, "model").to_owned(),
                site(claim),
                claim,
            )),
            _ => {}
        }
    }
    facts
}

/// Whether a `use` matcher (a leading path literal) covers a route path.
fn express_covers(matcher: &str, path: &str) -> Option<bool> {
    if matcher == "unresolved" {
        return None;
    }
    let matcher = matcher.trim_end_matches('/');
    Some(path == matcher || path.starts_with(&format!("{matcher}/")))
}

/// The matchers' verdict on a path: covered, or not, or not statically known.
fn covered(matchers: &[String], path: &str, cover: fn(&str, &str) -> Option<bool>) -> Option<bool> {
    if matchers.is_empty() {
        return Some(true);
    }
    let verdicts: Vec<Option<bool>> = matchers.iter().map(|m| cover(m, path)).collect();
    if verdicts.contains(&Some(true)) {
        Some(true)
    } else if verdicts.contains(&None) {
        None
    } else {
        Some(false)
    }
}

/// An endpoint's method and path, or its server action, without its
/// repository and service.
fn short(endpoint: &str) -> String {
    if let Some((_, rest)) = endpoint.split_once("/http/") {
        return rest.replacen('/', " /", 1);
    }
    match endpoint.split_once("/next-action/") {
        Some((_, rest)) => format!("action {rest}"),
        None => endpoint.to_owned(),
    }
}

enum Chain {
    Guarded(String),
    Unguarded,
    Unresolved(String),
}

/// The guard chain of one endpoint: a guard in the handler itself, an
/// Express guard registered on the route's router before it and matching
/// its path, or a guard in a Next.js middleware whose matchers cover it.
/// With the chain, the claims it was decided from: the endpoint's routes,
/// and the guards and middleware found in its chain.
fn chain<'r>(
    facts: &Facts<'r>,
    endpoint: &str,
    functions: &BTreeSet<&str>,
) -> (Chain, Vec<&'r Claim>) {
    let mut guarded = Vec::new();
    let mut unresolved = Vec::new();
    let mut cited: Vec<&Claim> = Vec::new();
    for guard in &facts.guards {
        if guard.registration.is_none() && functions.contains(guard.function) {
            guarded.push(format!("{} in the handler at {}", guard.what, guard.site));
            cited.push(guard.claim);
        }
    }
    for route in &facts.routes {
        let implements = functions.contains(route.function)
            && endpoint.ends_with(&format!("/http/{}{}", route.method, route.path));
        if !implements {
            continue;
        }
        cited.push(route.claim);
        if route.framework == "express" {
            let Some((router, order)) = &route.registration else {
                unresolved.push("the route's registration order is unknown".to_owned());
                continue;
            };
            if router.ends_with("#unresolved") {
                unresolved.push("the route's router is unresolved".to_owned());
                continue;
            }
            for guard in &facts.guards {
                let Some((guard_router, guard_order)) = &guard.registration else {
                    continue;
                };
                if guard_router != router || guard_order >= order {
                    continue;
                }
                let registered = facts.middleware.iter().find(|m| {
                    m.framework == "express"
                        && m.registration.as_ref() == guard.registration.as_ref()
                });
                let verdict =
                    registered.and_then(|m| covered(&m.matchers, &route.path, express_covers));
                if verdict != Some(false) {
                    cited.push(guard.claim);
                    cited.extend(registered.map(|m| m.claim));
                }
                match verdict {
                    Some(true) => guarded.push(format!(
                        "{} registered before the route, at {}",
                        guard.what, guard.site
                    )),
                    Some(false) => {}
                    None => unresolved.push(format!(
                        "the matcher of the guard at {} is not statically known",
                        guard.site
                    )),
                }
            }
        } else {
            for middleware in (facts.middleware.iter()).filter(|m| m.framework == "next_app") {
                let Some(middleware_file) = middleware.file else {
                    continue;
                };
                let directory = middleware_file.rsplit_once('/').map_or("", |(dir, _)| dir);
                if !directory.is_empty() && !route.file.starts_with(&format!("{directory}/")) {
                    continue;
                }
                let Some(guard) = (facts.guards.iter())
                    .find(|g| g.registration.is_none() && g.file == Some(middleware_file))
                else {
                    continue;
                };
                let shown = match middleware.matchers.as_slice() {
                    [] => "on every route".to_owned(),
                    matchers => format!("matching {}", matchers.join(", ")),
                };
                let verdict = covered(&middleware.matchers, &route.path, next_matcher::covers);
                if verdict != Some(false) {
                    cited.extend([middleware.claim, guard.claim]);
                }
                match verdict {
                    Some(true) => guarded.push(format!(
                        "{} in the middleware at {} {shown}",
                        guard.what, middleware.site
                    )),
                    Some(false) => {}
                    None => unresolved.push(format!(
                        "a matcher of the middleware at {} is not statically known",
                        middleware.site
                    )),
                }
            }
        }
    }
    let chain = if !guarded.is_empty() {
        Chain::Guarded(guarded.join("; "))
    } else if !unresolved.is_empty() {
        Chain::Unresolved(unresolved.join("; "))
    } else {
        Chain::Unguarded
    };
    (chain, cited)
}

/// The classified fields by their container (a Prisma model or Drizzle
/// table), lowercased: a name signal not set aside by an approved manual
/// verification, or a declared category.
fn personal_containers<'r>(
    reader: &Reader<'r>,
    decisions: &Decisions,
) -> BTreeMap<String, (BTreeSet<String>, Vec<&'r Claim>)> {
    let mut containers: BTreeMap<String, (BTreeSet<String>, Vec<&'r Claim>)> = BTreeMap::new();
    for claim in reader.claims(&[SIGNAL, DECLARED]) {
        let declared = claim.predicate == DECLARED;
        if declared
            && !(claim.evidence.iter()).any(|evidence| evidence.origin == Origin::UserDeclaration)
        {
            continue;
        }
        if reader.run.entities.get(&claim.subject).map(String::as_str) != Some("data_field")
            || (!declared && verified_not_personal(decisions, &claim.subject).is_some())
        {
            continue;
        }
        // `data_field:<repository>/<orm>/<container>/<path>`.
        let mut parts = claim.subject.rsplit('/');
        let (Some(path), Some(container)) = (parts.next(), parts.next()) else {
            continue;
        };
        let (fields, claims) = containers
            .entry(
                container
                    .replace("%2F", "/")
                    .replace("%25", "%")
                    .to_lowercase(),
            )
            .or_default();
        fields.insert(path.trim_start_matches("$.").to_owned());
        claims.push(claim);
    }
    containers
}

/// The eligibility leaf "handles personal data" of one endpoint: true when a
/// function it reaches over resolved calls uses an ORM model that holds a
/// classified field. Unknown otherwise, as a bounded search cannot show that
/// a handler touches none; false only by an approved manual verification.
fn handles_personal_data(
    facts: &Facts,
    containers: &BTreeMap<String, (BTreeSet<String>, Vec<&Claim>)>,
    decisions: &Decisions,
    endpoint: &str,
    functions: &BTreeSet<&str>,
) -> CondResult {
    const LABEL: &str = "handles personal data";
    if verified_not_personal(decisions, endpoint).is_some() {
        return CondResult::new(
            LABEL,
            Cond::False,
            Coverage::complete("verified by hand to handle no personal data"),
        );
    }
    let mut seen: BTreeSet<&str> = functions.clone();
    let mut queue: VecDeque<&str> = functions.iter().copied().collect();
    let mut reached = Vec::new();
    // The sites reached and the claims that classify their models.
    let mut cited: Vec<&Claim> = Vec::new();
    while let Some(function) = queue.pop_front() {
        for (model, at, site) in facts.orm.get(function).into_iter().flatten() {
            if let Some((fields, classified)) = containers.get(&model.to_lowercase()) {
                let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
                reached.push(format!("{model} ({}) at {at}", fields.join(", ")));
                cited.push(site);
                cited.extend(classified);
            }
        }
        for next in facts.calls.get(function).into_iter().flatten() {
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    if reached.is_empty() {
        return CondResult::new(
            LABEL,
            Cond::Unknown,
            Coverage::incomplete(&format!(
                "no ORM use of a model with classified fields among {}",
                plural(seen.len(), "reachable function")
            )),
        );
    }
    CondResult::new(
        LABEL,
        Cond::True,
        Coverage::complete(&format!(
            "uses a model with classified fields, at most medium confidence: {}",
            reached.join("; ")
        )),
    )
    .citing(refs(cited))
}

/// Requirement 12, access control: an inventory over endpoints found,
/// eligible when the handler reads or writes personal data. An item is
/// satisfied by a guard in its resolved chain, even when its eligibility is
/// unknown. Never violated: a public endpoint such as sign-up is legitimate.
/// The counts of guarded, unguarded and unresolved endpoints over the full
/// inventory, and over the confirmed personal-data endpoints, are in the
/// coverage statement.
pub(crate) fn access_control_on_endpoints(reader: &Reader, decisions: &Decisions) -> ReqResult {
    const LABEL: &str = "access_control_on_endpoints";
    let facts = facts(reader);
    let containers = personal_containers(reader, decisions);
    // (guarded, unguarded, unresolved) over everything and over the items
    // confirmed to handle personal data.
    let mut all = [0; 3];
    let mut confirmed = [0; 3];
    let mut listed: [Vec<String>; 3] = Default::default();
    let items: Vec<Item> = facts
        .endpoints
        .iter()
        .map(|(endpoint, functions)| {
            let eligible = handles_personal_data(&facts, &containers, decisions, endpoint, functions);
            let (chain, decided_by) = chain(&facts, endpoint, functions);
            let (slot, property) = match chain {
                Chain::Guarded(by) => (
                    0,
                    ReqResult::check(
                        endpoint,
                        Value::Satisfied,
                        Coverage::complete(&format!("guarded: {by}")),
                    ),
                ),
                Chain::Unguarded => {
                    if eligible.value == Cond::Unknown {
                        reader.ask(question(
                            DECLARED,
                            endpoint,
                            QuestionKind::MissingDeclaration,
                            AnswerSchema::YesNoWithReference,
                            &format!(
                                "does {endpoint} read or write personal data? It has no guard in its resolved chain; verify it by hand"
                            ),
                        ));
                    }
                    (
                        1,
                        ReqResult::check(
                            endpoint,
                            Value::NeedsReview,
                            Coverage::complete("no guard in its resolved middleware chain"),
                        ),
                    )
                }
                Chain::Unresolved(why) => {
                    reader.ask(question(
                        DECLARED,
                        endpoint,
                        QuestionKind::MissingDeclaration,
                        AnswerSchema::YesNoWithReference,
                        &format!("is {endpoint} guarded? {why}; verify it by hand"),
                    ));
                    (
                    2,
                    ReqResult::check(
                        endpoint,
                        Value::Unknown,
                        Coverage::incomplete(&format!("guard chain unresolved: {why}")),
                    ),
                    )
                }
            };
            let property = property.citing(refs(decided_by));
            all[slot] += 1;
            listed[slot].push(short(endpoint));
            if eligible.value == Cond::True {
                confirmed[slot] += 1;
            }
            Item {
                key: (*endpoint).to_owned(),
                found: refs(reader.naming(endpoint)),
                eligible,
                property,
            }
        })
        .collect();
    let mut result = inventory_obligation(
        LABEL,
        &Inventory {
            query: "endpoints found".into(),
            not_examined: vec![
                "guards in functions a handler calls".into(),
                "guards passed by reference, such as app.use(requireAuth)".into(),
                "guard patterns beyond next-auth, express-jwt and jsonwebtoken".into(),
            ],
            gaps: vec![
                GapReason::GuardInCalledFunction.into(),
                GapReason::GuardByReference.into(),
                GapReason::OtherGuardPattern.into(),
            ],
            absence_verified: false,
        }
        .with_unparsed(reader.run),
        &items,
    );
    let counts = |[guarded, unguarded, unresolved]: [usize; 3]| {
        format!("{guarded} guarded, {unguarded} unguarded, {unresolved} unresolved")
    };
    result.coverage.statement.push_str(&format!(
        "; guard chains over all {}: {}; over the {} confirmed to handle personal data: {}",
        plural(items.len(), "endpoint"),
        counts(all),
        confirmed.iter().sum::<usize>(),
        counts(confirmed)
    ));
    for (name, endpoints) in ["guarded", "unguarded", "unresolved"].iter().zip(&listed) {
        if !endpoints.is_empty() {
            result
                .coverage
                .statement
                .push_str(&format!("; {name}: {}", endpoints.join(", ")));
        }
    }
    result
}
