//! Contradictions, standing and confidence per basis (#147).

use crate::{Cond, Level, Resolution, resolution::Reader};
use appintel_model::{
    Coverage, DeclarationLocator, EvidenceLocator, Locator, Origin, ReqResult, Value,
};
use appintel_store::{Claim, ClaimTarget, Evidence, Run, Snapshot};

const SHOP: &str = "datastore:shop";

fn snapshot() -> Snapshot {
    Snapshot {
        repository: "repo".into(),
        revision: "rev".into(),
    }
}

fn evidence(origin: Origin) -> Evidence {
    let locator = match origin {
        Origin::UserDeclaration => EvidenceLocator::Declaration(DeclarationLocator {
            item_hash: "i".into(),
            context_version: "v".into(),
        }),
        _ => Locator {
            path: "a.ts".into(),
            start_byte: 0,
            end_byte: 1,
            sl: 1,
            sc: 1,
            el: 1,
            ec: 2,
            content_sha256: "h".into(),
        }
        .into(),
    };
    Evidence {
        origin,
        role: "r".into(),
        source: snapshot(),
        locator,
    }
}

fn claim(predicate: &str, value: &str, origin: Origin, standing: &str) -> Claim {
    Claim {
        subject: SHOP.into(),
        predicate: predicate.into(),
        target: ClaimTarget::Value(value.into()),
        scope: "s".into(),
        standing: standing.into(),
        confidence: "high".into(),
        units: Default::default(),
        inputs: Default::default(),
        evidence: vec![evidence(origin)],
        verification: vec![],
    }
}

fn run(claims: Vec<Claim>) -> Run {
    Run {
        id: "r".into(),
        snapshot: snapshot(),
        started_at: String::new(),
        analyser_fingerprint: String::new(),
        entities: [(SHOP.to_owned(), "datastore".to_owned())].into(),
        claims,
        coverage: Default::default(),
        questions: Default::default(),
    }
}

const PERIOD: &str = "gdpr:retention_period";

fn declared(value: &str) -> Claim {
    claim(PERIOD, value, Origin::UserDeclaration, "supported")
}

fn observed(value: &str) -> Claim {
    claim(PERIOD, value, Origin::StaticObservation, "supported")
}

fn check_value(reader: &Reader, value: Value) -> ReqResult {
    let result = ReqResult::check("c", value, Coverage::complete("read"));
    let _ = reader.claims(&[PERIOD]);
    reader.settle(result)
}

#[test]
fn a_stated_side_against_a_technical_side_is_split_by_audience() {
    let run = run(vec![declared("P1Y"), observed("P90D")]);
    let resolution = Resolution::new(&run);
    assert_eq!(resolution.contradictions().len(), 1);

    let technical = Reader::technical(&run, &resolution);
    let used: Vec<_> = technical.claims(&[PERIOD]);
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].target, ClaimTarget::Value("P90D".into()));

    let stated = Reader::stated(&run, &resolution);
    let used: Vec<_> = stated.claims(&[PERIOD]);
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].target, ClaimTarget::Value("P1Y".into()));

    // Both carry the flag; the value is kept.
    for reader in [&technical, &stated] {
        let result = check_value(reader, Value::Satisfied);
        assert_eq!(result.value, Value::Satisfied);
        assert_eq!(result.contradictions.len(), 1);
        assert!(
            result
                .coverage
                .statement
                .contains("contradicted by observation"),
            "{}",
            result.coverage.statement
        );
    }
}

#[test]
fn stated_against_stated_is_unknown_with_a_question() {
    let run = run(vec![declared("P1Y"), declared("P2Y")]);
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let result = check_value(&reader, Value::Satisfied);
    assert_eq!(result.value, Value::Unknown);
    assert!(
        result
            .coverage
            .statement
            .contains("question: which statement holds?")
    );
    let leaf = reader.settle_condition(appintel_model::CondResult::new(
        "x",
        Cond::True,
        Coverage::complete("x"),
    ));
    assert_eq!(leaf.value, Cond::Unknown);
}

#[test]
fn technical_against_technical_needs_review() {
    let run = run(vec![observed("P30D"), observed("P90D")]);
    let resolution = Resolution::new(&run);
    let reader = Reader::technical(&run, &resolution);
    assert_eq!(
        check_value(&reader, Value::Satisfied).value,
        Value::NeedsReview
    );
    assert_eq!(
        check_value(&reader, Value::Violated).value,
        Value::NeedsReview
    );
    // Nothing is known to review: unknown stays unknown, neutral stays neutral.
    assert_eq!(check_value(&reader, Value::Unknown).value, Value::Unknown);
    assert_eq!(
        check_value(&reader, Value::NotApplicable).value,
        Value::NotApplicable
    );
}

#[test]
fn a_proposed_side_is_a_challenge_not_a_contradiction() {
    let run = run(vec![
        declared("P1Y"),
        claim(PERIOD, "P90D", Origin::StaticObservation, "proposed"),
    ]);
    let resolution = Resolution::new(&run);
    assert!(resolution.contradictions().is_empty());
    let reader = Reader::stated(&run, &resolution);
    let result = check_value(&reader, Value::Satisfied);
    assert_eq!(result.value, Value::Satisfied);
    assert!(result.contradictions.is_empty());
    assert!(result.coverage.statement.contains("question: proposed"));
    assert_eq!(resolution.standing(&run.claims[0]), "supported");
}

#[test]
fn proposed_is_neither_present_nor_absent_and_withdrawn_is_ignored() {
    let proposed = claim(
        "gdpr:exception_recorded",
        "17(3)",
        Origin::UserDeclaration,
        "proposed",
    );
    let withdrawn = claim(
        "gdpr:exception_recorded",
        "17(3)",
        Origin::UserDeclaration,
        "withdrawn",
    );
    let leaf = |claims| {
        let run = run(claims);
        let resolution = Resolution::new(&run);
        let reader = Reader::stated(&run, &resolution);
        let result = crate::declarations::exception_recorded("x", "17(3)", &reader);
        reader.settle_condition(result)
    };
    let with_proposed = leaf(vec![proposed]);
    assert_eq!(with_proposed.value, Cond::Unknown);
    assert!(
        with_proposed
            .coverage
            .statement
            .contains("question: proposed")
    );
    let with_withdrawn = leaf(vec![withdrawn]);
    assert_eq!(with_withdrawn.value, Cond::False);
    assert!(!with_withdrawn.coverage.statement.contains("question"));
}

#[test]
fn standing_and_confidence_per_basis_leave_stored_claims_alone() {
    let run = run(vec![declared("P1Y"), observed("P90D"), observed("P7D")]);
    let resolution = Resolution::new(&run);
    for claim in &run.claims {
        assert_eq!(resolution.standing(claim), "contradicted");
        // An unresolved contradiction caps at low, over a high stored value.
        assert_eq!(claim.confidence, "high");
        assert_eq!(resolution.confidence(claim), Level::Low);
        assert_eq!(claim.standing, "supported");
    }
    let key = resolution.contradictions().into_iter().next().unwrap();
    assert!(key.ends_with("confidence low"), "{key}");
}

#[test]
fn caps_apply_last_and_corroboration_needs_the_types_opt_in() {
    let mut both = claim("some_type", "v", Origin::StaticObservation, "supported");
    both.confidence = "medium".into();
    both.evidence.push(evidence(Origin::RuntimeObservation));
    let resolution = Resolution::default();
    // No claim type opts in yet: two sources do not lift medium.
    assert_eq!(resolution.confidence(&both), Level::Medium);

    // A claim type's own cap wins over a stored high.
    let signal = claim(
        "personal_data_signal",
        "email",
        Origin::StaticObservation,
        "supported",
    );
    assert_eq!(resolution.confidence(&signal), Level::Medium);
    let mut weak = signal.clone();
    weak.confidence = "low".into();
    assert_eq!(resolution.confidence(&weak), Level::Low);
}

#[test]
fn a_conflict_in_a_set_valued_predicate_is_no_contradiction() {
    let run = run(vec![
        claim(
            "transport_scheme",
            "http",
            Origin::StaticObservation,
            "supported",
        ),
        claim(
            "transport_scheme",
            "https",
            Origin::StaticObservation,
            "supported",
        ),
    ]);
    assert!(Resolution::new(&run).contradictions().is_empty());
}
