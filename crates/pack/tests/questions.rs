//! Questions the evaluation raises (#161): one per thing asked about, keyed
//! by claim type, subject and scope, each with its kind, its typed answer
//! schema and the requirements it leaves open.

use appintel_model::{DeclarationLocator, EvidenceLocator, Origin};
use appintel_pack::{Catalogue, Inputs, evaluate};
use appintel_store::{
    AnswerSchema, Claim, ClaimTarget, Evidence, OpenQuestion, QuestionKind, Run, Snapshot,
};
use std::collections::BTreeSet;

const SHOP: &str = "datastore:shop";
const SYSTEM: &str = "system:repo";
const ALL: [&str; 5] = ["gdpr-12", "gdpr-13", "gdpr-3", "gdpr-6", "gdpr-9"];

fn declared(predicate: &str, subject: &str, value: &str, standing: &str) -> Claim {
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target: ClaimTarget::Value(value.into()),
        scope: "declarations".into(),
        standing: standing.into(),
        confidence: "high".into(),
        units: Default::default(),
        inputs: Default::default(),
        evidence: vec![Evidence {
            origin: Origin::UserDeclaration,
            role: "declaration".into(),
            source: Snapshot {
                repository: "repo".into(),
                revision: "context:v".into(),
            },
            locator: EvidenceLocator::Declaration(DeclarationLocator {
                item_hash: format!("{predicate}{value}"),
                context_version: "v".into(),
            }),
        }],
        verification: vec![],
    }
}

fn questions(claims: Vec<Claim>) -> Vec<OpenQuestion> {
    let run = Run {
        id: "r".into(),
        snapshot: Snapshot {
            repository: "repo".into(),
            revision: "rev".into(),
        },
        started_at: String::new(),
        analyser_fingerprint: String::new(),
        entities: [(SHOP.to_owned(), "datastore".to_owned())].into(),
        claims,
        coverage: Default::default(),
        questions: Default::default(),
    };
    evaluate(&Inputs {
        run: &run,
        catalogue: Catalogue::embedded(),
        stale_entries: &Default::default(),
        decisions: &Default::default(),
    })
    .questions
}

fn find<'q>(questions: &'q [OpenQuestion], id: &str) -> &'q OpenQuestion {
    let ids: Vec<String> = questions.iter().map(OpenQuestion::id).collect();
    questions
        .iter()
        .find(|q| q.id() == id)
        .unwrap_or_else(|| panic!("no {id} among {ids:#?}"))
}

fn requirements(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[test]
fn nothing_declared_raises_one_question_per_thing_asked_with_its_answer_schema() {
    let questions = questions(vec![]);
    let ids: BTreeSet<String> = questions.iter().map(OpenQuestion::id).collect();
    assert_eq!(ids.len(), questions.len(), "one question per identity");

    let scope = find(&questions, "question:gdpr:scope/system:repo@declarations");
    assert_eq!(scope.kind, QuestionKind::MissingDeclaration);
    assert_eq!(scope.answer, AnswerSchema::YesNoWithReference);
    // An applicability leaf every requirement shares.
    assert_eq!(scope.ordering.dependent_requirements, requirements(&ALL));

    // `processes_personal_data` asks for a declared category of the system.
    let personal = find(
        &questions,
        "question:gdpr:data_category/system:repo@declarations",
    );
    assert_eq!(personal.kind, QuestionKind::MissingDeclaration);
    assert_eq!(personal.answer, AnswerSchema::YesNoWithReference);
    assert_eq!(personal.ordering.dependent_requirements, requirements(&ALL));

    let notice = find(
        &questions,
        "question:gdpr:privacy_notice/system:repo@declarations",
    );
    assert_eq!(notice.kind, QuestionKind::DocumentationGap);
    assert_eq!(notice.answer, AnswerSchema::YesNoWithReference);
    assert_eq!(
        notice.ordering.dependent_requirements,
        requirements(&["gdpr-6"])
    );

    let retention = find(
        &questions,
        "question:gdpr:retention_period/datastore:shop@declarations",
    );
    assert_eq!(retention.kind, QuestionKind::DocumentationGap);
    assert_eq!(retention.answer, AnswerSchema::Period);
    assert_eq!(
        retention.ordering.dependent_requirements,
        requirements(&["gdpr-3"])
    );
}

#[test]
fn a_declared_value_closes_its_question() {
    let questions = questions(vec![
        declared("gdpr:scope", SYSTEM, "applies", "verified"),
        declared("gdpr:retention_period", SHOP, "P30D", "verified"),
    ]);
    let ids: BTreeSet<String> = questions.iter().map(OpenQuestion::id).collect();
    assert!(!ids.contains("question:gdpr:scope/system:repo@declarations"));
    assert!(!ids.contains("question:gdpr:retention_period/datastore:shop@declarations"));
}

#[test]
fn a_proposed_claim_raises_a_question_and_counts_as_nothing() {
    let questions = questions(vec![declared(
        "gdpr:exception_recorded",
        SYSTEM,
        "17(3)",
        "proposed",
    )]);
    let proposed = find(
        &questions,
        "question:gdpr:exception_recorded/system:repo@declarations",
    );
    assert_eq!(proposed.kind, QuestionKind::ProposedClaim);
    assert_eq!(proposed.answer, AnswerSchema::YesNoWithReference);
    // Only requirements 6 and 9 have recordable exceptions.
    assert_eq!(
        proposed.ordering.dependent_requirements,
        requirements(&["gdpr-6", "gdpr-9"])
    );
}

#[test]
fn two_declared_statements_raise_a_question_offering_each() {
    let questions = questions(vec![
        declared("gdpr:retention_period", SHOP, "P30D", "verified"),
        declared("gdpr:retention_period", SHOP, "P1Y", "verified"),
    ]);
    let contradiction = find(
        &questions,
        "question:gdpr:retention_period/datastore:shop@declarations",
    );
    assert_eq!(contradiction.kind, QuestionKind::Contradiction);
    assert_eq!(
        contradiction.answer,
        AnswerSchema::Enum {
            options: vec!["P1Y".into(), "P30D".into()]
        }
    );
}
