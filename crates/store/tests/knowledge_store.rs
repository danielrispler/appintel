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

use appintel_model::{
    Capability, CatalogueLocator, DeclarationLocator, DocumentLocator, EvidenceLocator, Locator,
    Origin, SupportLevel,
};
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
                origin: Origin::StaticObservation,
                role: "supports".into(),
                source,
                locator: locator.into(),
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
            kind: appintel_store::QuestionKind::DocumentationGap,
            answer: appintel_store::AnswerSchema::Enum {
                options: vec!["P30D".into(), "P1Y".into()],
            },
            ordering: appintel_store::QuestionOrdering {
                risk: BTreeSet::from([appintel_store::Risk::Transfers]),
                development_impact: 2,
                blocked_decisions: 1,
                dependent_requirements: BTreeSet::from(["gdpr-3".into(), "gdpr-13".into()]),
            },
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
fn every_locator_variant_and_origin_round_trips_through_the_store() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    let mut run = sample_run();
    let code = run.claims[0].evidence[0].locator.clone();
    let locators = [
        code,
        EvidenceLocator::Declaration(DeclarationLocator {
            item_hash: "item-hash".into(),
            context_version: "context-hash".into(),
        }),
        EvidenceLocator::Document(DocumentLocator {
            document_sha256: "notice-hash".into(),
            start_byte: 12,
            end_byte: 24,
            quote_sha256: "quote-hash".into(),
        }),
        EvidenceLocator::Catalogue(CatalogueLocator {
            catalogue_sha256: "catalogue-hash".into(),
            entry_id: "stripe".into(),
        }),
    ];
    let template = run.claims[0].evidence[0].clone();
    run.claims[0].evidence = (Origin::ALL.iter())
        .flat_map(|&origin| {
            locators
                .iter()
                .map(move |locator| (origin, locator.clone()))
        })
        .map(|(origin, locator)| Evidence {
            origin,
            locator,
            ..template.clone()
        })
        .collect();
    store
        .write_manifest(
            &run.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    store.record_run(&run).unwrap();
    drop(store);
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.run(&run.id).unwrap(), Some(run));
}

/// The literal evidence row an M2 store holds: the bare code locator object.
#[test]
fn an_m2_evidence_row_reads_as_a_code_locator_from_a_static_observation() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    let run = sample_run();
    store
        .write_manifest(
            &run.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    store.record_run(&run).unwrap();
    drop(store);
    let db = rusqlite::Connection::open(path.join("knowledge.sqlite3")).unwrap();
    db.execute(
        "UPDATE evidence SET origin = 'static_observation', locator = ?1",
        [r#"{"path":"order.ts","start_byte":0,"end_byte":4,"sl":1,"sc":1,"el":1,"ec":5,"content_sha256":"0b8b0c5b5ccdbb3ac0ea8e4cfaa18d9e2bc01f2d4a62b4ba2b1d9e4d1c47b2a8"}"#],
    )
    .unwrap();
    drop(db);
    let store = SqliteStore::open(&path).unwrap();
    let evidence = &store.run(&run.id).unwrap().unwrap().claims[0].evidence[0];
    assert_eq!(evidence.origin, Origin::StaticObservation);
    let code = evidence.locator.as_code().expect("a code locator");
    assert_eq!(
        (code.path.as_str(), code.start_byte, code.end_byte, code.ec),
        ("order.ts", 0, 4, 5)
    );
    assert_eq!(
        code.content_sha256,
        "0b8b0c5b5ccdbb3ac0ea8e4cfaa18d9e2bc01f2d4a62b4ba2b1d9e4d1c47b2a8"
    );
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

/// A run without its own inputs cannot be evaluated (#169), so one dated ahead
/// by a wrong clock gives way to a run recorded after it with them. Recorded
/// after such a run, it is still the latest: older results never stand in.
#[test]
fn a_run_without_inputs_is_not_the_latest_once_a_later_recorded_run_has_them() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let run = |id: &str, started_at: &str| {
        let mut run = sample_run();
        run.id = id.into();
        run.started_at = started_at.into();
        run
    };
    let inputs = BTreeSet::from([InputVersion {
        kind: "extractor_input_set".into(),
        key: "appintel-extractor-ts".into(),
        version: "X1".into(),
    }]);
    let ahead = run("ahead", "2999-01-01T00:00:00Z");
    store
        .write_manifest(
            &ahead.snapshot,
            &Manifest::from([("order.ts".into(), "file-hash".into())]),
            None,
        )
        .unwrap();
    store.record_run(&ahead).unwrap();
    assert_eq!(store.latest_run("shop").unwrap(), Some(ahead));
    let again = run("again", "2026-12-15T12:00:00Z");
    store.record_run_with_inputs(&again, &inputs).unwrap();
    assert_eq!(store.latest_run("shop").unwrap(), Some(again));
    let newer = run("newer", "2026-12-15T13:00:00Z");
    store.record_run(&newer).unwrap();
    assert_eq!(store.latest_run("shop").unwrap(), Some(newer));
}

/// `subject predicate object`, resting on `route.ts` and on the given inputs.
fn rests_on(subject: &str, predicate: &str, object: &str, on: &[(&str, &str)]) -> Claim {
    let mut claim = sample_run().claims.remove(0);
    claim.subject = subject.into();
    claim.predicate = predicate.into();
    claim.target = ClaimTarget::Entity(object.into());
    claim.scope = "code".into();
    claim.units = BTreeSet::from([UnitVersion {
        repository: "shop".into(),
        path: "route.ts".into(),
        content_hash: "route".into(),
    }]);
    claim.inputs = inputs(on);
    claim
}

/// A run at `revision` of `claims`, each entity's kind its key's prefix.
fn run_at(id: &str, revision: &str, mut claims: Vec<Claim>) -> Run {
    let mut entities = BTreeMap::new();
    for claim in &mut claims {
        claim.evidence[0].source = snapshot(revision);
        let ClaimTarget::Entity(object) = &claim.target else {
            unreachable!()
        };
        for key in [&claim.subject, object] {
            entities.insert(key.clone(), key.split(':').next().unwrap().into());
        }
    }
    Run {
        id: id.into(),
        snapshot: snapshot(revision),
        entities,
        claims,
        questions: BTreeSet::new(),
        ..sample_run()
    }
}

fn inputs(items: &[(&str, &str)]) -> BTreeSet<InputVersion> {
    items
        .iter()
        .map(|(kind, version)| InputVersion {
            kind: kind.to_string(),
            key: "shop".into(),
            version: version.to_string(),
        })
        .collect()
}

/// #118: a tsconfig `paths` edit changes no code file, only the resolver's
/// and the engine's inputs. Run 1's call edge and flow rest on the old inputs,
/// so the projection at the edited snapshot shows run 2's edge and not them.
/// A claim whose dependency set still holds stays visible although run 2 did
/// not rediscover it (model section 7: omission never removes knowledge).
#[test]
fn a_claim_is_visible_only_where_every_input_it_rests_on_is_in_the_basis() {
    use appintel_store::{ClaimRef, Projection};
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let before = Manifest::from([
        ("route.ts".into(), "route".into()),
        ("tsconfig.json".into(), "lib".into()),
    ]);
    let mut after = before.clone();
    after.insert("tsconfig.json".into(), "safe".into());
    store
        .write_manifest(&snapshot("s1"), &before, None)
        .unwrap();
    store
        .write_manifest(&snapshot("s2"), &after, Some("s1"))
        .unwrap();
    store
        .record_basis_inputs(
            &snapshot("s1"),
            &inputs(&[("resolver_inputs", "R1"), ("engine_input_set", "E1")]),
        )
        .unwrap();
    store
        .record_basis_inputs(
            &snapshot("s2"),
            &inputs(&[("resolver_inputs", "R2"), ("engine_input_set", "E2")]),
        )
        .unwrap();
    store
        .record_run(&run_at(
            "r1",
            "s1",
            vec![
                rests_on(
                    "file:route.ts",
                    "call_edge",
                    "symbol:lib/users.ts#saveUser",
                    &[("resolver_inputs", "R1")],
                ),
                rests_on(
                    "flow:post",
                    "data_reaches",
                    "sink:lib/users.ts#0",
                    &[("engine_input_set", "E1")],
                ),
                rests_on("file:route.ts", "imports", "external:next", &[]),
            ],
        ))
        .unwrap();
    store
        .record_run(&run_at(
            "r2",
            "s2",
            vec![rests_on(
                "file:route.ts",
                "call_edge",
                "symbol:safe/users.ts#saveUser",
                &[("resolver_inputs", "R2")],
            )],
        ))
        .unwrap();

    let at = |revision| Projection::build(&store, &snapshot(revision)).unwrap();
    let claim = |run: &str, no| ClaimRef {
        run_id: run.into(),
        claim_no: no,
    };
    assert_eq!(
        at("s2").neighbourhood("file:route.ts", 1).claims,
        BTreeSet::from([claim("r1", 2), claim("r2", 0)])
    );
    assert!(at("s2").neighbourhood("flow:post", 1).claims.is_empty());
    assert_eq!(
        at("s1").neighbourhood("file:route.ts", 1).claims,
        BTreeSet::from([claim("r1", 0), claim("r1", 2)])
    );
    assert_eq!(
        at("s1").neighbourhood("flow:post", 1).claims,
        BTreeSet::from([claim("r1", 1)])
    );
}

/// #118 on one snapshot (spec seam 2): run 2 recomputes the engine input set
/// with new rules and the extraction with a new exclusion. The basis holds the
/// inputs computed for it last, so run 1's flow and extracted edge, which rest
/// on the replaced versions, are no longer visible beside run 2's. Run 1's
/// claim resting on an input run 2 recomputed unchanged stays visible though
/// run 2 omits it (model section 7).
#[test]
fn a_rerun_with_changed_inputs_on_one_snapshot_shows_only_the_latest_visible_claims() {
    use appintel_store::{ClaimRef, Projection};
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let manifest = Manifest::from([("route.ts".into(), "route".into())]);
    store
        .write_manifest(&snapshot("s1"), &manifest, None)
        .unwrap();
    store
        .record_basis_inputs(
            &snapshot("s1"),
            &inputs(&[
                ("extractor_input_set", "X1"),
                ("rules", "O1"),
                ("engine", "1.0"),
            ]),
        )
        .unwrap();
    store
        .record_run(&run_at(
            "r1",
            "s1",
            vec![
                rests_on(
                    "file:route.ts",
                    "call_edge",
                    "symbol:lib/users.ts#saveUser",
                    &[("extractor_input_set", "X1")],
                ),
                rests_on(
                    "flow:post",
                    "data_reaches",
                    "sink:lib/users.ts#0",
                    &[("rules", "O1"), ("engine", "1.0")],
                ),
                rests_on(
                    "flow:get",
                    "data_reaches",
                    "sink:lib/read.ts#0",
                    &[("engine", "1.0")],
                ),
            ],
        ))
        .unwrap();
    store
        .record_basis_inputs(
            &snapshot("s1"),
            &inputs(&[
                ("extractor_input_set", "X2"),
                ("rules", "O2"),
                ("engine", "1.0"),
            ]),
        )
        .unwrap();
    store
        .record_run(&run_at(
            "r2",
            "s1",
            vec![
                rests_on(
                    "file:route.ts",
                    "imports",
                    "external:next",
                    &[("extractor_input_set", "X2")],
                ),
                rests_on(
                    "flow:post",
                    "data_reaches",
                    "sink:lib/users.ts#1",
                    &[("rules", "O2"), ("engine", "1.0")],
                ),
            ],
        ))
        .unwrap();

    let projection = Projection::build(&store, &snapshot("s1")).unwrap();
    let claim = |run: &str, no| ClaimRef {
        run_id: run.into(),
        claim_no: no,
    };
    assert_eq!(
        projection.neighbourhood("file:route.ts", 1).claims,
        BTreeSet::from([claim("r2", 0)])
    );
    assert_eq!(
        projection.neighbourhood("flow:post", 1).claims,
        BTreeSet::from([claim("r2", 1)])
    );
    assert_eq!(
        projection.neighbourhood("flow:get", 1).claims,
        BTreeSet::from([claim("r1", 2)])
    );
}

/// Model section 7: knowledge is the union of visible claims deduplicated by
/// claim key, with each run's occurrence attached. Two runs that both make
/// one claim at one snapshot show it once.
#[test]
fn a_claim_visible_from_two_runs_appears_once_with_both_occurrences() {
    use appintel_store::{ClaimRef, Projection};
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let manifest = Manifest::from([("route.ts".into(), "route".into())]);
    store
        .write_manifest(&snapshot("s1"), &manifest, None)
        .unwrap();
    let edge = || rests_on("file:route.ts", "imports", "external:next", &[]);
    let other = rests_on("file:route.ts", "imports", "external:zod", &[]);
    store.record_run(&run_at("r1", "s1", vec![edge()])).unwrap();
    store
        .record_run(&run_at("r2", "s1", vec![other, edge()]))
        .unwrap();

    let projection = Projection::build(&store, &snapshot("s1")).unwrap();
    let claim = |run: &str, no| ClaimRef {
        run_id: run.into(),
        claim_no: no,
    };
    assert_eq!(
        projection.neighbourhood("file:route.ts", 1).claims,
        BTreeSet::from([claim("r1", 0), claim("r2", 0)])
    );
    assert_eq!(
        projection.path("file:route.ts", "external:next", 1),
        Some(vec![claim("r1", 0)])
    );
    let both = BTreeSet::from([claim("r1", 0), claim("r2", 1)]);
    assert_eq!(projection.occurrences(&claim("r2", 1)), both);
    assert_eq!(projection.occurrences(&claim("r1", 0)), both);
    assert!(projection.occurrences(&claim("r9", 0)).is_empty());
}

fn basis(revision: &str, approved_context_hash: Option<&str>) -> appintel_store::Basis {
    appintel_store::Basis {
        snapshot: snapshot(revision),
        analysis_inputs: inputs(&[("extractor", "1")]),
        approved_context_hash: approved_context_hash.map(str::to_owned),
        scope: appintel_store::EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0.1.0+abc".into(),
        evaluation_code: "code".into(),
        catalogue_hash: "cat".into(),
        stale_catalogue_entries: BTreeSet::new(),
    }
}

fn evaluation(basis: appintel_store::Basis, value: &str) -> appintel_store::Evaluation {
    use appintel_store::{RequirementResult, ResultCoverage, ResultObject};
    let object = |value: &str| ResultObject {
        label: "transport_encryption".into(),
        value: value.into(),
        coverage: ResultCoverage {
            complete: false,
            statement: "1 path found".into(),
            examined: vec!["external_host:api.example.com".into()],
            not_examined: vec!["file:src/broken.ts".into()],
            gaps: vec![appintel_model::Gap {
                reason: appintel_model::GapReason::FileNotParsed,
                items: vec!["file:src/broken.ts".into()],
            }],
        },
        children: vec![],
        decided_by: vec![],
        limited_by: vec![],
        contradictions: vec![],
        risk_acceptances: vec![],
        claims: vec![appintel_model::ClaimRef {
            subject: "external_host:api.example.com".into(),
            predicate: "transport_scheme".into(),
            target: "https".into(),
            scope: "code".into(),
        }],
    };
    appintel_store::Evaluation {
        basis_id: basis.id(),
        basis,
        requirements: vec![RequirementResult {
            requirement: "gdpr-12".into(),
            applicability: object("unknown"),
            facets: BTreeMap::from([("technical".into(), object(value))]),
        }],
        declarations: vec![],
        questions: vec![],
        derived: vec![],
    }
}

/// Business-context versions (#145): each ingest keeps the redacted items
/// by hash and the version's item list, which read back after reopening.
#[test]
fn context_versions_keep_their_items_and_manifest_per_repository() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    let items = [
        ("i1".to_owned(), r#"{"group":"scope"}"#.to_owned()),
        ("i2".to_owned(), r#"{"group":"system"}"#.to_owned()),
    ];
    store.record_context_version("shop", "v1", &items).unwrap();
    // A second version shares an item; recording one again changes nothing.
    store
        .record_context_version("shop", "v2", &items[1..])
        .unwrap();
    store.record_context_version("shop", "v1", &items).unwrap();
    drop(store);

    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        store.context_manifest("shop", "v1").unwrap(),
        Some(vec!["i1".to_owned(), "i2".to_owned()])
    );
    assert_eq!(
        store.context_manifest("shop", "v2").unwrap(),
        Some(vec!["i2".to_owned()])
    );
    assert_eq!(store.context_manifest("shop", "v3").unwrap(), None);
    assert_eq!(store.context_manifest("other", "v1").unwrap(), None);
    assert_eq!(
        store.declaration_item("shop", "i1").unwrap().as_deref(),
        Some(r#"{"group":"scope"}"#)
    );
    assert_eq!(store.declaration_item("other", "i1").unwrap(), None);
}

/// Every ingested decision record's redacted content is kept under its
/// hash, per repository, and survives the record's file being edited.
#[test]
fn decision_records_keep_their_content_per_repository() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    let records = [
        ("d1".to_owned(), r#"{"kind":"judgement"}"#.to_owned()),
        ("d2".to_owned(), r#"{"kind":"risk_acceptance"}"#.to_owned()),
    ];
    store.record_decision_records("shop", &records).unwrap();
    // Recording one again changes nothing.
    store
        .record_decision_records("shop", &records[..1])
        .unwrap();
    drop(store);

    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        store.decision_record("shop", "d1").unwrap().as_deref(),
        Some(r#"{"kind":"judgement"}"#)
    );
    assert_eq!(
        store.decision_record("shop", "d2").unwrap().as_deref(),
        Some(r#"{"kind":"risk_acceptance"}"#)
    );
    assert_eq!(store.decision_record("shop", "d3").unwrap(), None);
    assert_eq!(store.decision_record("other", "d1").unwrap(), None);
}

/// The declaration claims an evaluation rests on are kept with its results.
#[test]
fn an_evaluation_keeps_its_declaration_claims() {
    use appintel_model::{DeclarationLocator, EvidenceLocator, Origin};
    use appintel_store::{Claim, ClaimTarget, Evidence};
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    store
        .write_manifest(&snapshot("s1"), &Manifest::new(), None)
        .unwrap();
    let mut kept = evaluation(basis("s1", Some("v1")), "needs review");
    kept.declarations = vec![Claim {
        subject: "system:shop".into(),
        predicate: "gdpr:scope".into(),
        target: ClaimTarget::Value("applies".into()),
        scope: "declarations".into(),
        standing: "verified".into(),
        confidence: "high".into(),
        units: BTreeSet::new(),
        inputs: BTreeSet::new(),
        evidence: vec![Evidence {
            origin: Origin::UserDeclaration,
            role: "declaration".into(),
            source: snapshot("s1"),
            locator: EvidenceLocator::Declaration(DeclarationLocator {
                item_hash: "i1".into(),
                context_version: "v1".into(),
            }),
        }],
        verification: vec![],
    }];
    store.record_evaluation(&kept).unwrap();
    drop(store);
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        store.evaluation(&basis("s1", Some("v1"))).unwrap(),
        Some(kept)
    );
}

#[test]
fn results_are_kept_per_basis_and_read_back_after_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let mut store = SqliteStore::open(&path).unwrap();
    store
        .write_manifest(&snapshot("s1"), &Manifest::new(), None)
        .unwrap();
    let unapproved = evaluation(basis("s1", None), "violated");
    let approved = evaluation(basis("s1", Some("ctx")), "needs review");
    assert_ne!(unapproved.basis_id, approved.basis_id);
    store.record_evaluation(&unapproved).unwrap();
    store.record_evaluation(&approved).unwrap();
    drop(store);

    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        store.evaluation(&basis("s1", None)).unwrap(),
        Some(unapproved)
    );
    assert_eq!(
        store.evaluation(&basis("s1", Some("ctx"))).unwrap(),
        Some(approved)
    );
    assert_eq!(store.evaluation(&basis("s1", Some("other"))).unwrap(), None);
}

#[test]
fn results_need_their_snapshot_manifest() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    assert!(
        store
            .record_evaluation(&evaluation(basis("missing", None), "violated"))
            .is_err()
    );
}

#[test]
fn the_basis_inputs_of_a_snapshot_read_back() {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    store
        .write_manifest(&snapshot("s1"), &Manifest::new(), None)
        .unwrap();
    let recorded = inputs(&[("extractor", "1"), ("engine", "2")]);
    store
        .record_basis_inputs(&snapshot("s1"), &recorded)
        .unwrap();
    assert_eq!(store.basis_inputs(&snapshot("s1")).unwrap(), recorded);
    assert!(store.basis_inputs(&snapshot("s2")).unwrap().is_empty());
}

/// A run, its own inputs and its snapshot's basis inputs are recorded in one
/// transaction: no reader sees the run without its inputs, and a run that
/// fails to record replaces nothing.
#[test]
fn a_run_and_its_inputs_are_recorded_together_or_not_at_all() {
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
    let before = inputs(&[("extractor_input_set", "X1")]);
    store.record_basis_inputs(&run.snapshot, &before).unwrap();

    let after = inputs(&[("extractor_input_set", "X2")]);
    let mut invalid = run.clone();
    invalid.claims[0].evidence.clear();
    assert!(store.record_run_with_inputs(&invalid, &after).is_err());
    assert_eq!(store.run(&run.id).unwrap(), None);
    assert!(store.run_inputs(&run.id).unwrap().is_empty());
    assert_eq!(store.basis_inputs(&run.snapshot).unwrap(), before);

    store.record_run_with_inputs(&run, &after).unwrap();
    assert_eq!(store.run(&run.id).unwrap(), Some(run.clone()));
    assert_eq!(store.run_inputs(&run.id).unwrap(), after);
    assert_eq!(store.basis_inputs(&run.snapshot).unwrap(), after);
}
