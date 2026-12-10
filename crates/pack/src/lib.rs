//! The requirement pack: requirements as data, validated against their JSON
//! Schema and linted at build time (`gdpr-pack.md` section 1), and their
//! checks and condition leaves as named Rust functions.

use appintel_model::{
    Cond, CondResult, Coverage, ReqResult, Value, all_of, any_of, applicability, unless, when,
};
use appintel_store::{
    AnswerSchema, OpenQuestion, QuestionKind, RequirementResult, ResultChild, ResultObject, Run,
};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

mod adequacy;
mod catalogue;
mod declarations;
mod inventory;
mod resolution;
mod transport;
pub use adequacy::*;
pub use catalogue::*;
pub use inventory::*;
use resolution::Reader;
pub use resolution::{Level, Resolution};

/// The pack's version: its semver plus the content hash of the schema and
/// the requirement files.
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
}

/// What one evaluation produced.
pub struct Results {
    pub requirements: Vec<RequirementResult>,
    /// The questions raised, one per identity, ordered by it, each listing
    /// the requirements that raised it.
    pub questions: Vec<OpenQuestion>,
}

/// Evaluate every requirement's applicability and facets over a run's
/// claims. Pure: the caller keeps the results under their basis.
pub fn evaluate(inputs: &Inputs) -> Results {
    let ctx = &Ctx {
        inputs,
        resolution: Resolution::new(inputs.run),
        requirement: RefCell::default(),
        questions: RefCell::default(),
    };
    let requirements = requirements()
        .iter()
        .map(|requirement| {
            ctx.requirement.replace(requirement.id.clone());
            RequirementResult {
                requirement: requirement.id.clone(),
                applicability: applicability_result(&requirement.applicability, ctx),
                facets: requirement
                    .facets
                    .iter()
                    .map(|(facet, tree)| {
                        (facet.clone(), ResultObject::from(&evaluate_tree(tree, ctx)))
                    })
                    .collect(),
            }
        })
        .collect();
    Results {
        requirements,
        questions: ctx.questions.take().into_values().collect(),
    }
}

/// The inputs with the contradictions found among the claims of the basis,
/// and the questions raised so far.
struct Ctx<'a> {
    inputs: &'a Inputs<'a>,
    resolution: Resolution,
    /// The requirement being evaluated.
    requirement: RefCell<String>,
    questions: RefCell<BTreeMap<String, OpenQuestion>>,
}

impl Ctx<'_> {
    /// Keep the questions a reading raised for the requirement being
    /// evaluated. A question raised again keeps its first form and adds the
    /// requirement to those that depend on it.
    fn raise(&self, raised: Vec<OpenQuestion>) {
        let requirement = self.requirement.borrow();
        let mut questions = self.questions.borrow_mut();
        for question in raised {
            let kept = questions.entry(question.id()).or_insert(question);
            kept.ordering
                .dependent_requirements
                .insert(requirement.clone());
        }
    }
}

fn evaluate_tree(tree: &Tree, run: &Ctx) -> ReqResult {
    let all =
        |kids: &[Tree]| -> Vec<ReqResult> { kids.iter().map(|k| evaluate_tree(k, run)).collect() };
    match tree {
        Tree::Check(name) => check(name, run),
        Tree::AllOf(kids) => all_of("all_of", &all(kids)),
        Tree::AnyOf(kids) => any_of("any_of", &all(kids)),
        Tree::When { condition: c, body } => when(
            &format!("when {c}"),
            &condition(c, run),
            &evaluate_tree(body, run),
        ),
        Tree::Unless { exception, body } => unless(
            &format!("unless {exception}"),
            &condition(exception, run),
            &evaluate_tree(body, run),
        ),
    }
}

/// The named checks. A declared check without an implementation is unknown.
fn check(name: &str, ctx: &Ctx) -> ReqResult {
    let (run, resolution) = (ctx.inputs.run, &ctx.resolution);
    // Technical checks read the technical side of a contradiction,
    // documentation checks the stated side.
    let technical = Reader::technical(run, resolution);
    let stated = Reader::stated(run, resolution);
    let result = match name {
        "transport_encryption" => technical.settle(transport::transport_encryption(&technical)),
        "privacy_notice_supplied" => stated.settle(declarations::privacy_notice_supplied(&stated)),
        "retention_period_declared" => {
            stated.settle(declarations::retention_period_declared(&stated))
        }
        _ => ReqResult::check(
            name,
            Value::Unknown,
            Coverage::incomplete("check not implemented"),
        ),
    };
    ctx.raise(technical.questions());
    ctx.raise(stated.questions());
    result
}

/// The named condition leaves. A leaf without an implementation is unknown.
fn condition(name: &str, ctx: &Ctx) -> CondResult {
    let stated = Reader::stated(ctx.inputs.run, &ctx.resolution);
    let result = if name == "scope_declared" {
        stated.settle_condition(declarations::scope_declared(name, &stated))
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
    ctx.raise(questions);
    result
}

/// The applicability outcome with its conditions and exceptions as
/// children. The deciding children are those that produced A or X, as the
/// outcome used them: the exceptions when exempt, the conditions when not
/// applicable, otherwise both.
fn applicability_result(tree: &ApplicabilityTree, run: &Ctx) -> ResultObject {
    let conditions: Vec<CondResult> = tree.conditions.iter().map(|c| condition(c, run)).collect();
    let exceptions: Vec<CondResult> = tree.exceptions.iter().map(|e| condition(e, run)).collect();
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
        })
            .into(),
        children: leaves
            .iter()
            .map(|(leaf, _)| ResultChild {
                label: leaf.label.clone(),
                value: leaf.value.as_str().into(),
                coverage: (&leaf.coverage).into(),
            })
            .collect(),
        decided_by: labels(&|(_, deciding)| *deciding),
        limited_by: labels(&|(leaf, deciding)| !deciding && !leaf.coverage.complete),
        contradictions,
    }
}

#[cfg(test)]
mod resolution_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validate;
