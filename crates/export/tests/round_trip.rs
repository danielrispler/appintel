use appintel_export::{Document, FORMAT, SCHEMA, export, latest_run};
use appintel_model::{Capability, EntityKind, Locator, Origin, SupportLevel};
use appintel_store::{
    Basis, Evaluation, RequirementResult, ResultChild, ResultCoverage, ResultObject, RiskAcceptance,
};
use appintel_store::{
    Claim, ClaimTarget, Coverage, Evidence, InputVersion, KnowledgeStore, Manifest, OpenQuestion,
    Run, Snapshot, SqliteStore, UnitVersion, VerificationRecord,
};
use std::collections::{BTreeMap, BTreeSet};

fn run(id: &str, started_at: &str) -> Run {
    let source = Snapshot {
        repository: "/work/shop".into(),
        revision: "working:abc".into(),
    };
    let locator =
        Locator::from_source("app/route.ts", "export function POST() {}", 16..20).unwrap();
    Run {
        id: id.into(),
        snapshot: source.clone(),
        started_at: started_at.into(),
        analyser_fingerprint: "appintel-extractor-ts/0.1.0".into(),
        entities: BTreeMap::from([
            ("file:app/route.ts".into(), "file".into()),
            ("flow:x".into(), "flow".into()),
        ]),
        claims: vec![Claim {
            subject: "file:app/route.ts".into(),
            predicate: "route_handler".into(),
            target: ClaimTarget::Value(
                r#"{"framework":"next_app","method":"POST","path":"/"}"#.into(),
            ),
            scope: "code".into(),
            standing: "supported".into(),
            confidence: "high".into(),
            units: BTreeSet::from([UnitVersion {
                repository: "/work/shop".into(),
                path: "app/route.ts".into(),
                content_hash: "h".into(),
            }]),
            inputs: BTreeSet::from([InputVersion {
                kind: "extractor".into(),
                key: "appintel-extractor-ts".into(),
                version: "0.1.0".into(),
            }]),
            evidence: vec![Evidence {
                origin: Origin::StaticObservation,
                role: "supports".into(),
                source,
                locator: locator.into(),
            }],
            verification: vec![VerificationRecord {
                criterion: "evidence-exists".into(),
                version: "1".into(),
                method: "appintel-extractor-ts".into(),
                result: "supported".into(),
                established: "extractor found route_handler at app/route.ts:1:17".into(),
            }],
        }],
        coverage: BTreeMap::from([(
            "opengrep".into(),
            Coverage {
                status: "not_started".into(),
                detail: "sandbox unavailable".into(),
                units: BTreeMap::from([(
                    "not_scanned".into(),
                    BTreeSet::from(["app/route.ts".into()]),
                )]),
                counts: BTreeMap::from([("candidates".into(), 1)]),
                support: BTreeMap::from([(
                    Capability::DataflowConfirmation,
                    SupportLevel::Partial {
                        gaps: vec!["files omitted from the interfile graph".into()],
                    },
                )]),
            },
        )]),
        questions: BTreeSet::from([OpenQuestion {
            claim_type: "data_reaches".into(),
            subject: "flow:x".into(),
            scope: "code".into(),
            reason: "engine_incomplete".into(),
            kind: appintel_store::QuestionKind::UnconfirmedFlow,
            answer: appintel_store::AnswerSchema::YesNoWithReference,
            ordering: Default::default(),
        }]),
    }
}

#[test]
fn the_export_reads_back_as_exactly_the_latest_stored_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let older = run("r1", "2026-12-10T10:00:00Z");
    store
        .write_manifest(
            &older.snapshot,
            &Manifest::from([("app/route.ts".into(), "h".into())]),
            None,
        )
        .unwrap();
    store.record_run(&older).unwrap();
    let latest = run("r2", "2026-12-10T11:00:00Z");
    store.record_run(&latest).unwrap();

    let mut json = Vec::new();
    let run = latest_run(&store, "/work/shop").unwrap();
    export(run, evaluation(), &mut json).unwrap();
    let document: Document = serde_json::from_slice(&json).unwrap();
    assert_eq!(document.format, FORMAT);
    let stored = store.run("r2").unwrap().unwrap();
    assert_eq!(document.run, appintel_export::Run::from(stored));
    assert_eq!(
        document.evaluation,
        appintel_export::Evaluation::from(evaluation())
    );
}

/// Ticket #140: a third party and a pack-owned, namespaced processing
/// activity are stored and exported by their kind, and a claim may relate
/// them. Their producers come in later M3 tickets.
#[test]
fn m3_entity_kinds_read_back_from_the_store_and_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let mut recorded = run("r1", "2026-12-11T10:00:00Z");
    let activity = "gdpr:processing_activity:/work/shop/default";
    recorded.entities.extend([
        (
            "third_party:amazon web services".into(),
            EntityKind::ThirdParty.as_str().into(),
        ),
        (
            activity.into(),
            EntityKind::GdprProcessingActivity.as_str().into(),
        ),
    ]);
    let mut recipient = recorded.claims[0].clone();
    recipient.subject = activity.into();
    recipient.predicate = "recipient".into();
    recipient.target = ClaimTarget::Entity("third_party:amazon web services".into());
    recorded.claims.push(recipient);
    store
        .write_manifest(
            &recorded.snapshot,
            &Manifest::from([("app/route.ts".into(), "h".into())]),
            None,
        )
        .unwrap();
    store.record_run(&recorded).unwrap();

    let stored = store.run("r1").unwrap().unwrap();
    assert_eq!(stored, recorded);
    assert_eq!(stored.entities[activity], "gdpr:processing_activity");
    assert_eq!(
        stored.entities["third_party:amazon web services"],
        "third_party"
    );
    let mut json = Vec::new();
    let latest = latest_run(&store, "/work/shop").unwrap();
    export(latest, evaluation(), &mut json).unwrap();
    let document: Document = serde_json::from_slice(&json).unwrap();
    assert_eq!(document.run, appintel_export::Run::from(recorded));
}

#[test]
fn exporting_a_repository_without_a_run_fails() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    let error = latest_run(&store, "/work/shop").unwrap_err();
    assert!(error.to_string().contains("no analysis"), "{error}");
}

fn evaluation() -> Evaluation {
    let basis = Basis {
        snapshot: run("r1", "2026-12-10T10:00:00Z").snapshot,
        analysis_inputs: BTreeSet::new(),
        approved_context_hash: None,
        scope: appintel_store::EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0.1.0+abc".into(),
        evaluation_code: "code".into(),
        catalogue_hash: "cat".into(),
        stale_catalogue_entries: BTreeSet::new(),
    };
    let coverage = |complete, statement: &str| ResultCoverage {
        complete,
        statement: statement.into(),
        examined: vec!["external_host:api.example.com".into()],
        not_examined: vec!["file:src/broken.ts".into()],
        gaps: vec![appintel_model::Gap {
            reason: appintel_model::GapReason::FileNotParsed,
            items: vec!["file:src/broken.ts".into()],
        }],
    };
    // Claim references are projected out of the native format.
    let cited = || {
        vec![appintel_model::ClaimRef {
            subject: "external_host:api.example.com".into(),
            predicate: "transport_scheme".into(),
            target: "http".into(),
            scope: "code".into(),
        }]
    };
    let leaf = ResultObject {
        label: "transport_encryption".into(),
        value: "violated".into(),
        coverage: coverage(false, "plaintext http to api.example.com"),
        children: vec![],
        decided_by: vec![],
        limited_by: vec![],
        contradictions: vec![],
        risk_acceptances: vec![RiskAcceptance {
            record: "r".repeat(64),
            owner: "Ops lead".into(),
            expires: "2027-06-30".into(),
            rationale: "Internal network only until the migration.".into(),
        }],
        claims: cited(),
    };
    let applicability = ResultObject {
        label: "applicability".into(),
        value: "unknown".into(),
        coverage: coverage(false, "not implemented"),
        children: vec![ResultChild {
            label: "scope_declared".into(),
            value: "unknown".into(),
            coverage: coverage(false, "not implemented"),
            // Projected out of the native format.
            children: vec![ResultChild {
                label: "datastore:a".into(),
                value: "unknown".into(),
                coverage: coverage(false, "not implemented"),
                children: vec![],
                claims: cited(),
            }],
            claims: cited(),
        }],
        decided_by: vec!["scope_declared".into()],
        limited_by: vec![],
        contradictions: vec![],
        risk_acceptances: vec![],
        claims: vec![],
    };
    Evaluation {
        basis_id: basis.id(),
        basis,
        requirements: vec![RequirementResult {
            requirement: "gdpr-12".into(),
            applicability,
            facets: BTreeMap::from([("technical".into(), leaf)]),
        }],
        declarations: vec![],
        questions: vec![],
        derived: vec![],
    }
}

/// The export as JSON and its schema's validation of it.
fn validate(document: &serde_json::Value) -> Result<(), String> {
    let schema: serde_json::Value = serde_json::from_str(SCHEMA).unwrap();
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    compiler
        .add_resource("urn:appintel:export", schema)
        .unwrap();
    let index = compiler
        .compile("urn:appintel:export", &mut schemas)
        .unwrap();
    schemas
        .validate(document, index)
        .map_err(|error| error.to_string())
}

fn exported() -> serde_json::Value {
    let mut json = Vec::new();
    export(run("r1", "2026-12-10T10:00:00Z"), evaluation(), &mut json).unwrap();
    serde_json::from_slice(&json).unwrap()
}

/// Ticket #182: a flow's source and sink roles are stored for the eval
/// format only; `appintel-export/2` keeps writing them as "supports".
#[test]
fn flow_end_roles_export_as_supports_in_the_native_format() {
    let mut stored = run("r1", "2026-12-10T10:00:00Z");
    let step = stored.claims[0].evidence[0].clone();
    stored.claims[0].evidence = ["source", "supports", "sink", "opposes"]
        .map(|role| Evidence {
            role: role.into(),
            ..step.clone()
        })
        .to_vec();
    let roles: Vec<String> = appintel_export::Run::from(stored).claims[0]
        .evidence
        .iter()
        .map(|e| e.role.clone())
        .collect();
    assert_eq!(roles, ["supports", "supports", "supports", "opposes"]);
}

/// Ticket #176: `appintel-export/2` is written from the export's own
/// projection, so a field added to a stored run, claim, evidence, evaluation
/// or result type stays out of it unless the projection adds it on purpose.
/// The field lists are the format's, as the golden fixtures pin them.
#[test]
fn the_native_export_holds_only_its_projected_fields() {
    let document = exported();
    let keys = |value: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    let run = &document["run"];
    let claim = &run["claims"][0];
    let evaluation = &document["evaluation"];
    let requirement = &evaluation["requirements"][0];
    let result = &requirement["facets"]["technical"];
    let expected: [(&serde_json::Value, &[&str]); 7] = [
        (&document, &["evaluation", "format", "run"]),
        (
            run,
            &[
                "analyser_fingerprint",
                "claims",
                "coverage",
                "entities",
                "id",
                "questions",
                "snapshot",
                "started_at",
            ],
        ),
        (
            claim,
            &[
                "confidence",
                "evidence",
                "inputs",
                "predicate",
                "scope",
                "standing",
                "subject",
                "target",
                "units",
                "verification",
            ],
        ),
        (
            &claim["evidence"][0],
            &["locator", "origin", "role", "source"],
        ),
        (
            evaluation,
            &[
                "basis",
                "basis_id",
                "declarations",
                "questions",
                "requirements",
            ],
        ),
        (requirement, &["applicability", "facets", "requirement"]),
        (
            result,
            &[
                "children",
                "contradictions",
                "coverage",
                "decided_by",
                "label",
                "limited_by",
                "risk_acceptances",
                "value",
            ],
        ),
    ];
    for (value, fields) in expected {
        assert_eq!(keys(value), fields);
    }
    assert_eq!(
        keys(&requirement["applicability"]["children"][0]),
        ["coverage", "label", "value"]
    );
    // #181: the examined and not-examined lists are appintel-eval/1's only.
    for coverage in [
        &result["coverage"],
        &requirement["applicability"]["children"][0]["coverage"],
    ] {
        assert_eq!(keys(coverage), ["complete", "statement"]);
    }
}

#[test]
fn an_export_validates_against_its_schema() {
    validate(&exported()).unwrap();
}

#[test]
fn a_result_without_coverage_fails_the_export_schema() {
    for field in ["value", "coverage", "decided_by", "limited_by"] {
        let mut document = exported();
        document["evaluation"]["requirements"][0]["facets"]["technical"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            validate(&document).is_err(),
            "a result without {field} passed"
        );
    }
    let mut document = exported();
    document["evaluation"]["requirements"][0]["applicability"]["children"][0]
        .as_object_mut()
        .unwrap()
        .remove("coverage");
    assert!(
        validate(&document).is_err(),
        "a child without coverage passed"
    );
}

#[test]
fn contradictions_may_be_absent_from_a_result() {
    let mut document = exported();
    document["evaluation"]["requirements"][0]["facets"]["technical"]
        .as_object_mut()
        .unwrap()
        .remove("contradictions");
    validate(&document).unwrap();
}
