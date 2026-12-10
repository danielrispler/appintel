use appintel_store::{KnowledgeStore, Manifest, Snapshot, SqliteStore};
use tempfile::tempdir;

fn snapshot(revision: &str) -> Snapshot {
    Snapshot {
        repository: "shop".into(),
        revision: revision.into(),
    }
}

#[test]
fn manifests_reuse_units_and_reconstruct_edits_and_deletions_after_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let original = Manifest::from([
        ("shared.ts".into(), "same".into()),
        ("edited.ts".into(), "old".into()),
        ("deleted.ts".into(), "gone".into()),
    ]);
    let updated = Manifest::from([
        ("shared.ts".into(), "same".into()),
        ("edited.ts".into(), "new".into()),
    ]);
    let mut sqlite = SqliteStore::open(&path).unwrap();
    let store: &mut dyn KnowledgeStore = &mut sqlite;
    store
        .write_manifest(&snapshot("a"), &original, None)
        .unwrap();
    store
        .write_manifest(&snapshot("b"), &updated, Some("a"))
        .unwrap();
    store
        .write_manifest(&snapshot("b"), &updated, Some("a"))
        .unwrap();
    assert!(
        store
            .write_manifest(&snapshot("a"), &updated, None)
            .is_err()
    );
    drop(sqlite);
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.manifest(&snapshot("a")).unwrap(), Some(original));
    assert_eq!(store.manifest(&snapshot("b")).unwrap(), Some(updated));
    assert_eq!(store.manifest(&snapshot("missing")).unwrap(), None);
}

use appintel_model::{Capability, Locator, SupportLevel};
use appintel_store::{
    Claim, ClaimTarget, Coverage, Evidence, InputVersion, OpenQuestion, Run, UnitVersion,
    VerificationRecord,
};
use std::collections::{BTreeMap, BTreeSet};

fn sample_run() -> Run {
    let source = snapshot("a");
    let locator = Locator::from_source("order.ts", "send()", 0..4).unwrap();
    Run {
        id: "analysis-1".into(),
        snapshot: source.clone(),
        started_at: "2026-12-10T12:00:00Z".into(),
        analyser_fingerprint: "oxc/rules-1".into(),
        entities: BTreeMap::from([
            ("function:shop/order".into(), "function".into()),
            ("host:example.test".into(), "external_host".into()),
        ]),
        claims: vec![Claim {
            subject: "function:shop/order".into(),
            predicate: "calls".into(),
            target: ClaimTarget::Entity("host:example.test".into()),
            scope: "code:shop".into(),
            standing: "supported".into(),
            confidence: "medium".into(),
            units: BTreeSet::from([UnitVersion {
                repository: "shop".into(),
                path: "order.ts".into(),
                content_hash: "file-hash".into(),
            }]),
            inputs: BTreeSet::from([InputVersion {
                kind: "criterion".into(),
                key: "call-site".into(),
                version: "1".into(),
            }]),
            evidence: vec![Evidence {
                origin: "static_observation".into(),
                role: "supports".into(),
                source,
                locator,
            }],
            verification: vec![VerificationRecord {
                criterion: "call-site".into(),
                version: "1".into(),
                method: "extractor".into(),
                result: "supported".into(),
                established: "found call at order.ts:1".into(),
            }],
        }],
        coverage: BTreeMap::from([
            (
                "opengrep".into(),
                Coverage {
                    status: "completed".into(),
                    detail: String::new(),
                    units: BTreeMap::from([
                        ("scanned".into(), BTreeSet::from(["order.ts".into()])),
                        (
                            "not_scanned".into(),
                            BTreeSet::from([".env".into(), "key.pem".into()]),
                        ),
                    ]),
                    counts: BTreeMap::from([
                        ("skipped_rules".into(), 0),
                        ("other_errors".into(), 2),
                    ]),
                    support: BTreeMap::new(),
                },
            ),
            (
                "extractor".into(),
                Coverage {
                    status: "completed".into(),
                    detail: String::new(),
                    units: BTreeMap::new(),
                    counts: BTreeMap::new(),
                    support: BTreeMap::from([
                        (
                            Capability::EntryPoints,
                            SupportLevel::Partial {
                                gaps: vec!["middleware".into(), "Express".into()],
                            },
                        ),
                        (Capability::Configuration, SupportLevel::Supported),
                        (Capability::Sinks, SupportLevel::Unsupported),
                    ]),
                },
            ),
        ]),
        questions: BTreeSet::from([OpenQuestion {
            claim_type: "data_reaches".into(),
            subject: "function:shop/order".into(),
            scope: "code:shop".into(),
            reason: "no_anchored_trace".into(),
        }]),
    }
}

#[test]
fn a_run_reopens_with_entities_claims_evidence_verification_and_dependencies() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut sqlite = SqliteStore::open(&path).unwrap();
    let store: &mut dyn KnowledgeStore = &mut sqlite;
    let run = sample_run();
    store
        .write_manifest(
            &run.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    store.record_run(&run).unwrap();
    let mut next = run.clone();
    next.id = "analysis-2".into();
    next.claims[0].target = ClaimTarget::Value("classified".into());
    store.record_run(&next).unwrap();
    drop(sqlite);
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.run("analysis-1").unwrap(), Some(run));
    assert_eq!(store.run("analysis-2").unwrap(), Some(next));
    assert_eq!(store.run("missing").unwrap(), None);
}

#[test]
fn an_untraceable_claim_rolls_back_the_run_and_allows_retry() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let run = sample_run();
    store
        .write_manifest(
            &run.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    let mut invalid = run.clone();
    invalid.claims[0].evidence.clear();
    assert!(store.record_run(&invalid).is_err());
    assert_eq!(store.run(&run.id).unwrap(), None);
    store.record_run(&run).unwrap();
    assert_eq!(store.run(&run.id).unwrap(), Some(run));
}

#[test]
fn schema_rejects_dangling_references_and_invalid_claim_or_evidence_states() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let run = sample_run();
    store
        .write_manifest(
            &run.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    let cases: &[fn(&mut Run)] = &[
        |r: &mut Run| r.snapshot.revision = "absent".into(),
        |r| r.claims[0].subject = "absent".into(),
        |r| r.claims[0].target = ClaimTarget::Entity("absent".into()),
        |r| {
            r.claims[0].units.insert(UnitVersion {
                repository: "other".into(),
                path: "order.ts".into(),
                content_hash: "file-hash".into(),
            });
        },
        |r| r.claims[0].standing = "unknown".into(),
        |r| r.claims[0].confidence = "0.9".into(),
        |r| r.claims[0].evidence[0].origin = "verified".into(),
        |r| r.claims.push(r.claims[0].clone()),
        |r| {
            let mut question = r.questions.pop_first().unwrap();
            question.subject = "absent".into();
            r.questions.insert(question);
        },
    ];
    for damage in cases {
        let mut invalid = run.clone();
        damage(&mut invalid);
        assert!(store.record_run(&invalid).is_err(), "{invalid:?}");
        assert_eq!(store.run(&invalid.id).unwrap(), None);
    }
}

#[test]
fn the_latest_run_of_a_repository_is_the_last_one_started() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let first = sample_run();
    store
        .write_manifest(
            &first.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    assert_eq!(store.latest_run("shop").unwrap(), None);
    let mut second = first.clone();
    second.id = "analysis-0".into();
    second.started_at = "2026-12-10T12:00:01Z".into();
    store.record_run(&second).unwrap();
    store.record_run(&first).unwrap();
    assert_eq!(store.latest_run("shop").unwrap(), Some(second));
    assert_eq!(store.latest_run("other").unwrap(), None);
}
