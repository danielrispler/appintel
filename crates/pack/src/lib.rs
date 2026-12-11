//! The requirement pack: requirements as data, validated against their JSON
//! Schema and linted at build time (`gdpr-pack.md` section 1), and their
//! checks and condition leaves as named Rust functions.

use appintel_model::{
    Cond, CondResult, Coverage, ReqResult, Value, all_of, any_of, applicability, unless, when,
};
use appintel_store::{
    AnswerSchema, Claim, OpenQuestion, QuestionKind, RequirementResult, ResultChild, ResultObject,
    Run,
};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

mod adequacy;
mod catalogue;
mod decisions;
mod declarations;
mod erasure;
mod inventory;
mod next_matcher;
mod notice;
mod personal_data;
mod recipients;
mod resolution;
mod retention;
mod security;
mod transfers;
mod transport;
mod version_sources;
pub use adequacy::*;
pub use catalogue::*;
pub use decisions::*;
pub use erasure::{
    IDENTIFIER, PROCESS, REACH, ROLE, Reach, STORES, TRIGGER, deleting_functions, erasure_triggers,
    reach_value,
};
pub use inventory::*;
pub use personal_data::{DECLARED, SIGNAL, classify, signals};
pub use recipients::*;
use resolution::Reader;
pub use resolution::{Level, Resolution};
pub use version_sources::{VERSION_EXTENSIONS, VERSION_SOURCES};

/// The host of a public external host entity. Private and local hosts are
/// keyed under their repository, so their key holds a `/`.
pub(crate) fn public_host(key: &str) -> Option<&str> {
    key.strip_prefix("external_host:")
        .filter(|host| !host.contains('/'))
}

/// `n` and `word`, with an `s` unless `n` is 1.
pub(crate) fn plural(n: usize, word: &str) -> String {
    match n {
        1 => format!("1 {word}"),
        n => format!("{n} {word}s"),
    }
}

/// The pack's version: its semver plus the content hash of everything
/// [`VERSION_SOURCES`] lists, the checks' code included.
pub const VERSION: &str = env!("APPINTEL_PACK_VERSION");

/// A requirement as the pack declares it. Fields the evaluation does not
/// read stay in the YAML.
#[derive(Debug, Deserialize)]
pub struct Requirement {
    pub id: String,
    pub title: String,
    /// Shown in reports: "unreviewed draft" until professional review.
    pub review: String,
    pub provisions: Vec<Provision>,
    /// The official text, quoted with attribution.
    pub text: Vec<Quote>,
    /// Which parts of the provisions are evaluated, and which are not.
    pub covers: Vec<String>,
    pub excludes: Vec<String>,
    pub applicability: ApplicabilityTree,
    /// Facet name to its expression tree.
    pub facets: BTreeMap<String, Tree>,
    /// Claim types that become mandatory coverage for investigations.
    pub claim_types_needed: Vec<String>,
    pub checks: BTreeMap<String, CheckDeclaration>,
    pub measures: Vec<Measure>,
    pub guidance: Vec<Guidance>,
    /// Which of confirmation, judgement and risk acceptance apply.
    pub human_decisions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Provision {
    pub article: String,
    pub celex: String,
    pub eli: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Quote {
    pub provision: String,
    pub quote: String,
    pub attribution: String,
}

/// A non-binding suggestion with its source: EDPB, CNIL or ours.
#[derive(Debug, Deserialize)]
pub struct Measure {
    pub text: String,
    pub source: String,
    pub reference: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Guidance {
    pub authority: String,
    pub title: String,
    pub url: Option<String>,
}

/// The normal form `when(A, unless(X, .))` (`verification.md` section 3.5).
#[derive(Debug, Deserialize)]
pub struct ApplicabilityTree {
    /// Their conjunction is A.
    pub conditions: Vec<String>,
    /// Their disjunction is X.
    pub exceptions: Vec<String>,
}

/// A facet's expression tree over named checks and conditions.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tree {
    Check(String),
    AllOf(Vec<Tree>),
    AnyOf(Vec<Tree>),
    When { condition: String, body: Box<Tree> },
    Unless { exception: String, body: Box<Tree> },
}

#[derive(Debug, Deserialize)]
pub struct CheckDeclaration {
    pub shape: Shape,
    pub neutral_capable: bool,
    pub acceptance_criterion: String,
}

/// A check's obligation shape (`verification.md` section 3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Inventory,
    Path,
    /// A legal facet's check: settled only by a recorded judgement.
    Judgement,
}

static PACK: LazyLock<Vec<Requirement>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/pack.json")))
        .expect("the build validated the pack")
});

/// The pack's requirements, ordered by file name.
pub fn requirements() -> &'static [Requirement] {
    &PACK
}

/// What one evaluation reads besides the pack.
pub struct Inputs<'a> {
    pub run: &'a Run,
    /// The loaded provider catalogue.
    pub catalogue: &'a Catalogue,
    /// Its entries stale on the evaluation date: results resting on them
    /// need review ([`needs_review_when_stale`]).
    pub stale_entries: &'a BTreeSet<String>,
    /// The approved decision records the basis names.
    pub decisions: &'a Decisions,
}

/// What one evaluation produced.
pub struct Results {
    pub requirements: Vec<RequirementResult>,
    /// The questions raised, one per identity, ordered by it, each listing
    /// the requirements that raised it.
    pub questions: Vec<OpenQuestion>,
    /// The name signals derived from the run's data fields, which the
    /// results rest on.
    pub signals: Vec<Claim>,
}

/// Evaluate every requirement's applicability and facets over a run's
/// claims, with the approved decision records applied. Pure: the caller
/// keeps the results under their basis.
pub fn evaluate(inputs: &Inputs) -> Results {
    // The name signals are derived from the run's data fields here, so a
    // result never rests on a signal the classifier would not give now.
    let mut run = inputs.run.clone();
    let signals = signals(inputs.run);
    run.claims.extend(signals.iter().cloned());
    let ctx = &Ctx {
        inputs,
        resolution: Resolution::new(&run),
        run,
        questions: RefCell::default(),
    };
    let requirements = requirements()
        .iter()
        .map(|requirement| {
            let at = At { ctx, requirement };
            RequirementResult {
                requirement: requirement.id.clone(),
                applicability: applicability_result(&requirement.applicability, &at),
                facets: requirement
                    .facets
                    .iter()
                    .map(|(facet, tree)| {
                        let mut object = ResultObject::from(&at.tree(tree));
                        (inputs.decisions).annotate(&requirement.id, facet, &mut object);
                        (facet.clone(), object)
                    })
                    .collect(),
            }
        })
        .collect();
    Results {
        requirements,
        questions: ctx.questions.take().into_values().collect(),
        signals,
    }
}

/// The inputs with the contradictions found among the claims of the basis,
/// and the questions raised so far, by identity.
struct Ctx<'a> {
    inputs: &'a Inputs<'a>,
    /// The run with the personal-data signals added.
    run: Run,
    resolution: Resolution,
    questions: RefCell<BTreeMap<String, OpenQuestion>>,
}

/// One requirement's evaluation: its checks and leaves, each settled by the
/// judgements recorded on it when it needs review.
struct At<'a> {
    ctx: &'a Ctx<'a>,
    requirement: &'a Requirement,
}

impl At<'_> {
    fn tree(&self, tree: &Tree) -> ReqResult {
        let all = |kids: &[Tree]| -> Vec<ReqResult> { kids.iter().map(|k| self.tree(k)).collect() };
        match tree {
            Tree::Check(name) => self.check(name),
            Tree::AllOf(kids) => all_of("all_of", &all(kids)),
            Tree::AnyOf(kids) => any_of("any_of", &all(kids)),
            Tree::When { condition: c, body } => {
                when(&format!("when {c}"), &self.condition(c), &self.tree(body))
            }
            Tree::Unless { exception, body } => unless(
                &format!("unless {exception}"),
                &self.condition(exception),
                &self.tree(body),
            ),
        }
    }

    /// A check of shape judgement needs review until a judgement settles
    /// it: no automated run decides a legal point (`gdpr-pack.md` section 2).
    fn check(&self, name: &str) -> ReqResult {
        let judgement = (self.requirement.checks.get(name))
            .is_some_and(|declared| declared.shape == Shape::Judgement);
        // shortcut: only inventory checks (`inventory_obligation`) list the items examined and
        // not examined; a leaf check (transport_encryption, no_personal_data_in_logs and the
        // like) states its gaps in prose only. Give it lists when a scorer reads them.
        let result = if judgement {
            ReqResult::check(
                name,
                Value::NeedsReview,
                Coverage::complete("needs legal review: no judgement recorded"),
            )
        } else {
            check(name, self)
        };
        (self.ctx.inputs.decisions).settle_check(&self.requirement.id, result)
    }

    fn condition(&self, name: &str) -> CondResult {
        (self.ctx.inputs.decisions).settle_condition(&self.requirement.id, condition(name, self))
    }

    /// Keep the questions a reading raised. A question raised again keeps
    /// its first form and adds this requirement to those that depend on it.
    fn raise(&self, raised: Vec<OpenQuestion>) {
        let mut questions = self.ctx.questions.borrow_mut();
        for question in raised {
            let kept = questions.entry(question.id()).or_insert(question);
            (kept.ordering.dependent_requirements).insert(self.requirement.id.clone());
        }
    }
}

/// The named checks. A declared check without an implementation is unknown.
fn check(name: &str, at: &At) -> ReqResult {
    let (run, resolution) = (&at.ctx.run, &at.ctx.resolution);
    // Technical checks read the technical side of a contradiction,
    // documentation checks the stated side.
    let technical = Reader::technical(run, resolution);
    let stated = Reader::stated(run, resolution);
    let result = match name {
        "transport_encryption" => technical.settle(transport::transport_encryption(&technical)),
        "encryption_at_rest" => stated.settle(security::encryption_at_rest(
            &stated,
            at.ctx.inputs.decisions,
        )),
        "access_control_on_endpoints" => technical.settle(security::access_control_on_endpoints(
            &technical,
            at.ctx.inputs.decisions,
        )),
        "no_personal_data_in_logs" => {
            technical.settle(security::no_personal_data_in_logs(&technical))
        }
        "privacy_notice_supplied" => stated.settle(declarations::privacy_notice_supplied(&stated)),
        "retention_mechanism" => technical.settle(retention::retention_mechanism(
            &technical,
            at.ctx.inputs.decisions,
        )),
        "retention_period_declared" => stated.settle(declarations::retention_period_declared(
            &stated,
            at.ctx.inputs.decisions,
        )),
        "recipients_stated_in_notice" => {
            stated.settle(notice::recipients_stated_in_notice(&stated, at.ctx.inputs))
        }
        "transfers_stated_in_notice" => {
            stated.settle(notice::transfers_stated_in_notice(&stated, at.ctx.inputs))
        }
        "erasure_reaches_datastores" => {
            technical.settle(erasure::reaches_datastores(&technical, at.ctx.inputs))
        }
        "erasure_reaches_processors" => {
            technical.settle(erasure::reaches_processors(&technical, at.ctx.inputs))
        }
        "erasure_route_for_every_holder" => stated.settle(erasure::route_for_every_holder(
            &stated,
            &technical,
            at.ctx.inputs,
        )),
        "transfer_status_established" => technical.settle(transfers::transfer_status_established(
            &technical,
            &stated,
            at.ctx.inputs,
        )),
        "transfer_basis_recorded" => {
            stated.settle(transfers::transfer_basis_recorded(&stated, at.ctx.inputs))
        }
        _ => ReqResult::check(
            name,
            Value::Unknown,
            Coverage::incomplete("check not implemented"),
        ),
    };
    at.raise(technical.questions());
    at.raise(stated.questions());
    result
}

/// The named condition leaves. A leaf without an implementation is unknown.
fn condition(name: &str, at: &At) -> CondResult {
    let stated = Reader::stated(&at.ctx.run, &at.ctx.resolution);
    let result = if name == "scope_declared" {
        stated.settle_condition(declarations::scope_declared(name, &stated))
    } else if name == "processes_personal_data" {
        stated.settle_condition(personal_data::processes_personal_data(
            name,
            &stated,
            at.ctx.inputs.decisions,
        ))
    } else if let Some(provision) = declarations::exception_provision(name) {
        stated.settle_condition(declarations::exception_recorded(name, provision, &stated))
    } else {
        CondResult::new(
            name,
            Cond::Unknown,
            Coverage::incomplete("condition not implemented"),
        )
    };
    let mut questions = stated.questions();
    // An unknown leaf that raised nothing more specific asks itself.
    if result.value == Cond::Unknown && questions.is_empty() {
        questions.push(resolution::question(
            name,
            &declarations::system(&stated),
            QuestionKind::UnknownLeaf,
            AnswerSchema::YesNoWithReference,
            &format!("{name} is unknown: {}", result.coverage.statement),
        ));
    }
    at.raise(questions);
    result
}

/// The applicability outcome with its conditions and exceptions as
/// children. The deciding children are those that produced A or X, as the
/// outcome used them: the exceptions when exempt, the conditions when not
/// applicable, otherwise both.
fn applicability_result(tree: &ApplicabilityTree, at: &At) -> ResultObject {
    let conditions: Vec<CondResult> = tree.conditions.iter().map(|c| at.condition(c)).collect();
    let exceptions: Vec<CondResult> = tree.exceptions.iter().map(|e| at.condition(e)).collect();
    let a = conditions.iter().fold(Cond::True, |a, c| a.and(c.value));
    let x = exceptions.iter().fold(Cond::False, |x, e| x.or(e.value));
    let outcome = applicability(a, x);
    let at = |leaves: &[CondResult], value: Cond, all: Cond| -> Vec<bool> {
        leaves
            .iter()
            .map(|leaf| value == all || leaf.value == value)
            .collect()
    };
    let (mut by_a, mut by_x) = (
        at(&conditions, a, Cond::True),
        at(&exceptions, x, Cond::False),
    );
    match outcome {
        appintel_model::Applicability::Exempt => by_a.fill(false),
        appintel_model::Applicability::NotApplicable => by_x.fill(false),
        _ => {}
    }
    let leaves: Vec<(&CondResult, bool)> = conditions
        .iter()
        .zip(by_a)
        .chain(exceptions.iter().zip(by_x))
        .collect();
    let mut contradictions = Vec::new();
    for (leaf, _) in &leaves {
        for key in &leaf.contradictions {
            if !contradictions.contains(key) {
                contradictions.push(key.clone());
            }
        }
    }
    let labels = |keep: &dyn Fn(&(&CondResult, bool)) -> bool| -> Vec<String> {
        leaves
            .iter()
            .filter(|l| keep(l))
            .map(|(l, _)| l.label.clone())
            .collect()
    };
    ResultObject {
        label: "applicability".into(),
        value: outcome.as_str().into(),
        coverage: (&Coverage {
            complete: leaves.iter().all(|(l, _)| l.coverage.complete),
            statement: leaves
                .iter()
                .map(|(l, _)| format!("{}: {}", l.label, l.coverage.statement))
                .collect::<Vec<_>>()
                .join("; "),
            // shortcut: no condition leaf lists items yet; union the leaves' lists when one does.
            ..Coverage::default()
        })
            .into(),
        children: leaves
            .iter()
            .map(|(leaf, _)| ResultChild {
                label: leaf.label.clone(),
                value: leaf.value.as_str().into(),
                coverage: (&leaf.coverage).into(),
                children: vec![],
                claims: leaf.claims.clone(),
            })
            .collect(),
        decided_by: labels(&|(_, deciding)| *deciding),
        limited_by: labels(&|(leaf, deciding)| !deciding && !leaf.coverage.complete),
        contradictions,
        risk_acceptances: Vec::new(),
        claims: Vec::new(),
    }
}

#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod recipients_tests;
#[cfg(test)]
mod resolution_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validate;
