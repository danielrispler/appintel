//! Requirement 6's technical rows over the recipients of a run (#159): what
//! the notice must name and state, and what the rows leave unknown.

use crate::resolution::{Reader, Resolution};
use crate::{Catalogue, Decisions, Inputs, evaluate, notice, third_party_key};
use appintel_model::{EvidenceLocator, Origin, ReqResult, Value};
use appintel_store::{Claim, ClaimTarget, Evidence, Risk, Run, Snapshot};
use std::collections::BTreeSet;

fn snapshot() -> Snapshot {
    Snapshot {
        repository: "repo".into(),
        revision: "rev".into(),
    }
}

fn claim(subject: &str, predicate: &str, value: &str, origin: Origin, standing: &str) -> Claim {
    let locator = match origin {
        Origin::UserDeclaration => {
            EvidenceLocator::Declaration(appintel_model::DeclarationLocator {
                item_hash: "i".into(),
                context_version: "v".into(),
            })
        }
        _ => EvidenceLocator::Catalogue(appintel_model::CatalogueLocator {
            catalogue_sha256: "c".into(),
            entry_id: "x".into(),
        }),
    };
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target: ClaimTarget::Value(value.into()),
        scope: "s".into(),
        standing: standing.into(),
        confidence: "high".into(),
        units: Default::default(),
        inputs: Default::default(),
        evidence: vec![Evidence {
            origin,
            role: "r".into(),
            source: snapshot(),
            locator,
        }],
        verification: vec![],
    }
}

fn run(claims: Vec<Claim>) -> Run {
    Run {
        id: "r".into(),
        snapshot: snapshot(),
        started_at: String::new(),
        analyser_fingerprint: String::new(),
        entities: Default::default(),
        claims,
        coverage: Default::default(),
        questions: Default::default(),
    }
}

/// A recipient found in code, with its catalogue entry (Resend processes in
/// the US, as its entry advertises).
fn resend_in_code() -> Vec<Claim> {
    let catalogue = Catalogue::embedded();
    let organisation = catalogue.entries["resend"].organisation.clone();
    let key = third_party_key(&organisation);
    let locator = catalogue.locator("resend").unwrap();
    let from_code = |predicate: &str, value: &str| {
        let mut claim = claim(
            &key,
            predicate,
            value,
            Origin::StaticObservation,
            "supported",
        );
        claim.evidence[0].locator = EvidenceLocator::Catalogue(locator.clone());
        claim
    };
    vec![
        from_code("organisation", &organisation),
        from_code("uses_package", "resend"),
        from_code("advertised_locations", "US"),
    ]
}

fn key() -> String {
    third_party_key(&Catalogue::embedded().entries["resend"].organisation)
}

/// Requirement 6's technical facet over the run.
fn technical(claims: Vec<Claim>) -> String {
    let run = run(claims);
    let results = evaluate(&Inputs {
        run: &run,
        catalogue: Catalogue::embedded(),
        stale_entries: &BTreeSet::new(),
        decisions: &Decisions::default(),
    });
    let six = results
        .requirements
        .iter()
        .find(|r| r.requirement == "gdpr-6")
        .unwrap();
    six.facets["technical"].value.clone()
}

/// One of the two rows' results over the run.
fn row(claims: Vec<Claim>, check: fn(&Reader, &Inputs) -> ReqResult) -> ReqResult {
    let run = run(claims);
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let inputs = Inputs {
        run: &run,
        catalogue: Catalogue::embedded(),
        stale_entries: &BTreeSet::new(),
        decisions: &Decisions::default(),
    };
    // As `lib.rs::check` does: the reading's contradictions and questions.
    reader.settle(check(&reader, &inputs))
}

/// Every statement of a result and of its items, for finding a question.
fn statements(result: &ReqResult) -> String {
    let mut text = result.coverage.statement.clone();
    for child in &result.children {
        text.push_str("; ");
        text.push_str(&child.coverage.statement);
    }
    text
}

#[test]
fn no_notice_leaves_each_recipient_unknown_with_a_question() {
    let claims = resend_in_code();
    let named = row(claims.clone(), notice::recipients_stated_in_notice);
    assert_eq!(named.value, Value::Unknown, "{named:?}");
    assert!(
        statements(&named).contains("question: does the notice name Plus Five Five"),
        "{named:?}"
    );
    let stated = row(claims, notice::transfers_stated_in_notice);
    assert_eq!(stated.value, Value::Unknown, "{stated:?}");
    // Requirement 6's technical facet is never violated automatically.
    assert_eq!(technical(resend_in_code()), "unknown");
}

#[test]
fn a_recipient_outside_the_eea_without_a_statement_asks_about_transfers() {
    let run = run(resend_in_code());
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let inputs = Inputs {
        run: &run,
        catalogue: Catalogue::embedded(),
        stale_entries: &BTreeSet::new(),
        decisions: &Decisions::default(),
    };
    notice::transfers_stated_in_notice(&reader, &inputs);
    let questions = reader.questions();
    assert_eq!(questions.len(), 1, "{questions:?}");
    assert_eq!(questions[0].claim_type, "gdpr:notice_states_transfer");
    assert!(questions[0].ordering.risk.contains(&Risk::Transfers));
}

#[test]
fn a_supported_naming_claim_satisfies_its_recipient_only() {
    let mut claims = resend_in_code();
    claims.push(claim(
        &key(),
        "gdpr:notice_names_recipient",
        "Resend",
        Origin::Documented,
        "supported",
    ));
    let named = row(claims.clone(), notice::recipients_stated_in_notice);
    assert_eq!(named.value, Value::Satisfied, "{named:?}");
    // The naming claim says nothing about the transfer, which stays open.
    let stated = row(claims, notice::transfers_stated_in_notice);
    assert_eq!(stated.value, Value::Unknown, "{stated:?}");
}

#[test]
fn a_stated_transfer_satisfies_a_recipient_outside_the_eea() {
    let mut claims = resend_in_code();
    claims.push(claim(
        &key(),
        "gdpr:notice_states_transfer",
        "United States",
        Origin::Documented,
        "supported",
    ));
    let stated = row(claims, notice::transfers_stated_in_notice);
    assert_eq!(stated.value, Value::Satisfied, "{stated:?}");
}

#[test]
fn a_notice_naming_only_the_category_needs_review() {
    let mut claims = resend_in_code();
    claims.push(claim(
        &key(),
        "gdpr:notice_names_recipient",
        "Email Delivery",
        Origin::Documented,
        "supported",
    ));
    let named = row(claims, notice::recipients_stated_in_notice);
    assert_eq!(named.value, Value::NeedsReview, "{named:?}");
    assert!(
        statements(&named).contains("only by its category (Email Delivery)"),
        "{named:?}"
    );
}

#[test]
fn a_proposed_naming_claim_is_a_question_not_a_name() {
    let mut claims = resend_in_code();
    claims.push(claim(
        &key(),
        "gdpr:notice_names_recipient",
        "Resend",
        Origin::AiInference,
        "proposed",
    ));
    let named = row(claims, notice::recipients_stated_in_notice);
    assert_eq!(named.value, Value::Unknown, "{named:?}");
    assert!(
        statements(&named).contains("question: proposed"),
        "{named:?}"
    );
}

#[test]
fn a_recipient_inside_the_eea_needs_no_transfer_statement() {
    let catalogue = Catalogue::parse(
        br#"{
  "packages": {"mailer-sdk": "mailer"},
  "prefixes": {},
  "entries": {
    "mailer": {
      "organisation": "Mailer Ltd",
      "legal_seat": "IE",
      "offered_regions": [],
      "processing_locations": ["Ireland"],
      "recipient_categories": ["email delivery"],
      "region_fixes_processing": false,
      "provenance": {
        "source_url": "https://mailer.example/dpa",
        "retrieved": "2026-12-01",
        "limitations": "Advertised, not verified."
      },
      "status": "vendor_claim"
    }
  }
}"#,
    )
    .unwrap();
    let organisation = "Mailer Ltd";
    let key = third_party_key(organisation);
    let locator = catalogue.locator("mailer").unwrap();
    let from_code = |predicate: &str, value: &str| {
        let mut claim = claim(
            &key,
            predicate,
            value,
            Origin::StaticObservation,
            "supported",
        );
        claim.evidence[0].locator = EvidenceLocator::Catalogue(locator.clone());
        claim
    };
    let run = run(vec![
        from_code("organisation", organisation),
        from_code("advertised_locations", "Ireland"),
    ]);
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let inputs = Inputs {
        run: &run,
        catalogue: &catalogue,
        stale_entries: &BTreeSet::new(),
        decisions: &Decisions::default(),
    };
    let stated = notice::transfers_stated_in_notice(&reader, &inputs);
    assert_eq!(stated.value, Value::NotApplicable, "{stated:?}");
}

#[test]
fn a_location_named_in_words_is_in_the_eea_for_both_the_notice_and_the_transfer_rows() {
    for location in ["Germany", "DE", "eu-central-1"] {
        let catalogue = Catalogue::parse(
            format!(
                r#"{{"packages": {{"mailer-sdk": "mailer"}}, "prefixes": {{}}, "entries": {{"mailer": {{
                  "organisation": "Mailer GmbH", "legal_seat": "DE", "offered_regions": [],
                  "processing_locations": ["{location}"], "recipient_categories": [],
                  "region_fixes_processing": false,
                  "provenance": {{"source_url": "https://mailer.example/dpa",
                    "retrieved": "2026-12-01", "limitations": "None stated."}},
                  "status": "vendor_claim"}}}}}}"#
            )
            .as_bytes(),
        )
        .unwrap();
        let organisation = "Mailer GmbH";
        let key = third_party_key(organisation);
        let locator = catalogue.locator("mailer").unwrap();
        let from_code = |predicate: &str, value: &str| {
            let mut claim = claim(
                &key,
                predicate,
                value,
                Origin::StaticObservation,
                "supported",
            );
            claim.evidence[0].locator = EvidenceLocator::Catalogue(locator.clone());
            claim
        };
        let run = run(vec![
            from_code("organisation", organisation),
            from_code("advertised_locations", location),
        ]);
        let resolution = Resolution::new(&run);
        let stated = Reader::stated(&run, &resolution);
        let technical = Reader::technical(&run, &resolution);
        let inputs = Inputs {
            run: &run,
            catalogue: &catalogue,
            stale_entries: &BTreeSet::new(),
            decisions: &Decisions::default(),
        };
        let notice = notice::transfers_stated_in_notice(&stated, &inputs);
        assert_eq!(notice.value, Value::NotApplicable, "{location}: {notice:?}");
        let transfer = crate::transfers::transfer_status_established(
            inputs.catalogue,
            inputs.stale_entries,
            &technical,
            &stated,
        );
        assert_eq!(transfer.value, Value::Satisfied, "{location}: {transfer:?}");
        assert!(
            statements(&transfer).contains(&format!("{location}: in the EEA")),
            "{location}: {transfer:?}"
        );
    }
}

#[test]
fn a_recipient_whose_location_is_unresolved_is_unknown_for_its_transfer() {
    // Resend's catalogue entry has no processing locations for a fixed
    // region; without a location the transfer's eligibility is unknown.
    let catalogue = Catalogue::embedded();
    let mut claims = resend_in_code();
    claims.retain(|claim| claim.predicate != "advertised_locations");
    let run = run(claims);
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let inputs = Inputs {
        run: &run,
        catalogue,
        stale_entries: &BTreeSet::new(),
        decisions: &Decisions::default(),
    };
    let stated = notice::transfers_stated_in_notice(&reader, &inputs);
    assert_eq!(stated.value, Value::Unknown, "{stated:?}");
    assert!(statements(&stated).contains("question:"), "{stated:?}");
}

#[test]
fn a_stale_entry_turns_a_satisfied_recipient_into_needs_review() {
    let mut claims = resend_in_code();
    claims.push(claim(
        &key(),
        "gdpr:notice_names_recipient",
        "Resend",
        Origin::Documented,
        "supported",
    ));
    let run = run(claims);
    let stale: BTreeSet<String> = ["resend".to_string()].into();
    let resolution = Resolution::new(&run);
    let reader = Reader::stated(&run, &resolution);
    let inputs = Inputs {
        run: &run,
        catalogue: Catalogue::embedded(),
        stale_entries: &stale,
        decisions: &Decisions::default(),
    };
    let named = notice::recipients_stated_in_notice(&reader, &inputs);
    assert_eq!(named.value, Value::NeedsReview, "{named:?}");
}
