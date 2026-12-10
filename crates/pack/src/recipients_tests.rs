//! The recipient inventory reads claims through the Reader (#147) and
//! merges a declared name with the catalogue entry it names (#151).

use crate::{Catalogue, recipients, third_party_key};
use appintel_model::{DeclarationLocator, EvidenceLocator, Origin};
use appintel_store::{Claim, ClaimTarget, Evidence, Run, Snapshot};

fn snapshot() -> Snapshot {
    Snapshot {
        repository: "repo".into(),
        revision: "rev".into(),
    }
}

fn claim(
    subject: &str,
    predicate: &str,
    target: ClaimTarget,
    locator: EvidenceLocator,
    origin: Origin,
    standing: &str,
) -> Claim {
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target,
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

fn declaration() -> EvidenceLocator {
    EvidenceLocator::Declaration(DeclarationLocator {
        item_hash: "i".into(),
        context_version: "v".into(),
    })
}

fn declared(name: &str, standing: &str) -> Claim {
    claim(
        &third_party_key(name),
        "organisation",
        ClaimTarget::Value(name.into()),
        declaration(),
        Origin::UserDeclaration,
        standing,
    )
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

#[test]
fn a_proposed_declared_recipient_is_a_question_and_no_item() {
    let inventory = recipients(
        &run(vec![declared("Stripe", "proposed")]),
        Catalogue::embedded(),
    );
    assert!(inventory.items.is_empty());
    assert!(
        inventory
            .notes
            .iter()
            .any(|note| note.contains("question:")),
        "{:?}",
        inventory.notes
    );
}

#[test]
fn a_withdrawn_declared_recipient_is_ignored() {
    let inventory = recipients(
        &run(vec![declared("Stripe", "withdrawn")]),
        Catalogue::embedded(),
    );
    assert!(inventory.items.is_empty());
    assert!(inventory.notes.is_empty());
}

#[test]
fn a_declared_brand_and_the_catalogue_entry_it_names_are_one_recipient() {
    let catalogue = Catalogue::embedded();
    let locator = catalogue.locator("resend").unwrap();
    let organisation = catalogue.entries["resend"].organisation.clone();
    let party = third_party_key(&organisation);
    let from_code = |predicate: &str, target: ClaimTarget| {
        claim(
            &party,
            predicate,
            target,
            EvidenceLocator::Catalogue(locator.clone()),
            Origin::StaticObservation,
            "supported",
        )
    };
    let claims = vec![
        from_code("organisation", ClaimTarget::Value(organisation.clone())),
        from_code("uses_package", ClaimTarget::Value("resend".into())),
        from_code("advertised_locations", ClaimTarget::Value("US".into())),
        declared("Resend", "supported"),
    ];
    let inventory = recipients(&run(claims), catalogue);
    assert_eq!(inventory.items.len(), 1, "{:?}", inventory.items);
    let item = &inventory.items[0];
    assert_eq!(item.key, party);
    assert!(item.declared && item.in_code);
}

#[test]
fn a_declared_brand_alone_still_resolves_to_its_catalogue_entry() {
    let catalogue = Catalogue::embedded();
    let inventory = recipients(&run(vec![declared("Resend", "supported")]), catalogue);
    assert_eq!(inventory.items.len(), 1);
    assert_eq!(inventory.items[0].entry, catalogue.locator("resend"));
}

#[test]
fn every_declared_brand_of_a_catalogue_entry_resolves_to_it() {
    let catalogue = Catalogue::embedded();
    for (brand, id) in [
        ("Sentry", "sentry"),
        ("AWS", "aws"),
        ("OpenAI", "openai"),
        ("Stripe", "stripe"),
    ] {
        let inventory = recipients(&run(vec![declared(brand, "supported")]), catalogue);
        assert_eq!(inventory.items.len(), 1, "{brand}");
        assert_eq!(inventory.items[0].entry, catalogue.locator(id), "{brand}");
        assert_eq!(
            inventory.items[0].key,
            third_party_key(&catalogue.entries[id].organisation)
        );
    }
}
