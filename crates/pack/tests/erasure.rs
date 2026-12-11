//! The claims the application reads to compute erasure reach (#155) are
//! read as the checks read them (`verification.md` section 3.7): a proposed
//! or withdrawn claim is neither present nor absent.

use appintel_model::{DeclarationLocator, EvidenceLocator, Locator, Origin, content_sha256};
use appintel_pack::{TRIGGER, deleting_functions, erasure_triggers};
use appintel_store::{Claim, ClaimTarget, Evidence, Run, Snapshot};
use std::collections::BTreeSet;

fn snapshot() -> Snapshot {
    Snapshot {
        repository: "repo".into(),
        revision: "rev".into(),
    }
}

fn claim(subject: &str, predicate: &str, value: &str, standing: &str, origin: Origin) -> Claim {
    let locator = match origin {
        Origin::UserDeclaration => EvidenceLocator::Declaration(DeclarationLocator {
            item_hash: content_sha256(value.as_bytes()),
            context_version: "v".into(),
        }),
        _ => Locator {
            path: "app/route.ts".into(),
            start_byte: 0,
            end_byte: 1,
            sl: 1,
            sc: 1,
            el: 1,
            ec: 2,
            content_sha256: content_sha256(b"x"),
        }
        .into(),
    };
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target: ClaimTarget::Value(value.into()),
        scope: "code".into(),
        standing: standing.into(),
        confidence: "high".into(),
        units: Default::default(),
        inputs: Default::default(),
        evidence: vec![Evidence {
            origin,
            role: "test".into(),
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

#[test]
fn a_proposed_trigger_is_not_a_trigger() {
    let run = run(vec![
        claim(
            "system:repo",
            TRIGGER,
            "function:app/a.ts#DELETE",
            "supported",
            Origin::UserDeclaration,
        ),
        claim(
            "system:repo",
            TRIGGER,
            "function:app/b.ts#DELETE",
            "proposed",
            Origin::UserDeclaration,
        ),
    ]);
    assert_eq!(
        erasure_triggers(&run),
        BTreeSet::from(["app/a.ts#DELETE".to_owned()])
    );
}

#[test]
fn a_withdrawn_delete_site_holds_no_deletion() {
    let site = r#"{"orm":"prisma","model":"User","op":"delete","where_fields":["$.id"]}"#;
    let run = run(vec![
        claim(
            "function:app/a.ts#DELETE",
            "orm_site",
            site,
            "supported",
            Origin::StaticObservation,
        ),
        claim(
            "function:app/b.ts#DELETE",
            "orm_site",
            site,
            "withdrawn",
            Origin::StaticObservation,
        ),
    ]);
    assert_eq!(
        deleting_functions(&run),
        BTreeSet::from(["app/a.ts#DELETE".to_owned()])
    );
}
