//! The `appintel-eval/1` mapping on stored runs the CLI fixtures cannot
//! produce without an engine: confirmed flows, every key form and a
//! catalogue locator. The CLI tests (`eval_export_tests.rs` in the
//! `appintel` crate) check it end to end.
use appintel_export::eval;
use appintel_model::{CatalogueLocator, Locator, Origin};
use appintel_store::{
    AnswerSchema, Basis, Claim, ClaimTarget, Evaluation, EvaluationScope, Evidence, OpenQuestion,
    QuestionKind, RequirementResult, ResultCoverage, ResultObject, Run, Snapshot,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const REPO: &str = "github.com/acme/shop";
const SOURCE: &str = "export async function POST(req) {\n  const body = await req.json();\n  await send(body.email);\n}\n";

fn code(range: std::ops::Range<usize>) -> Evidence {
    Evidence {
        origin: Origin::StaticObservation,
        role: "supports".into(),
        source: snapshot(),
        locator: Locator::from_source("app/route.ts", SOURCE, range)
            .unwrap()
            .into(),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        repository: REPO.into(),
        revision: "0123abc".into(),
    }
}

fn claim(subject: &str, predicate: &str, target: ClaimTarget, evidence: Vec<Evidence>) -> Claim {
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target,
        scope: "code".into(),
        standing: "supported".into(),
        confidence: "high".into(),
        units: BTreeSet::new(),
        inputs: BTreeSet::new(),
        evidence,
        verification: vec![],
    }
}

fn question(subject: &str) -> OpenQuestion {
    OpenQuestion {
        claim_type: "gdpr:erasure_process".into(),
        subject: subject.into(),
        scope: "declarations".into(),
        reason: "no erasure process recorded".into(),
        kind: QuestionKind::DocumentationGap,
        answer: AnswerSchema::YesNoWithReference,
        ordering: Default::default(),
    }
}

fn flow() -> String {
    format!(
        "flow:endpoint:{REPO}/./http/POST/api/users|endpoint:{REPO}/./http/POST/api/users/input$|host:mail.example.com/op:unresolved"
    )
}

fn stored() -> (Run, Evaluation) {
    let datastore = format!("datastore:{REPO}/api@{REPO}/env:DATABASE_URL");
    let activity = format!("gdpr:processing_activity:{REPO}/newsletter");
    let catalogue = Evidence {
        origin: Origin::Documented,
        role: "catalogue".into(),
        source: snapshot(),
        locator: appintel_model::EvidenceLocator::Catalogue(CatalogueLocator {
            catalogue_sha256: "c".repeat(64),
            entry_id: "mailer".into(),
        }),
    };
    let run = Run {
        id: "r1".into(),
        snapshot: snapshot(),
        started_at: "2026-12-11T10:00:00Z".into(),
        analyser_fingerprint: "test".into(),
        entities: BTreeMap::from([
            (datastore.clone(), "datastore".into()),
            (flow(), "flow".into()),
            (activity.clone(), "gdpr:processing_activity".into()),
            ("pkg:npm/next".into(), "package".into()),
        ]),
        claims: vec![
            claim(
                &flow(),
                "data_reaches",
                ClaimTarget::Entity("sink:x".into()),
                vec![code(0..33), code(37..67), code(70..93)],
            ),
            claim(
                "function:app/route.ts#POST",
                "writes",
                ClaimTarget::Entity(datastore),
                vec![code(70..93)],
            ),
            claim(
                &activity,
                "uses_package",
                ClaimTarget::Entity("pkg:npm/next".into()),
                vec![catalogue],
            ),
            claim(
                &format!("system:{REPO}"),
                "contact",
                ClaimTarget::Value("dpo@acme-shop.example.com".into()),
                vec![code(0..6)],
            ),
        ],
        coverage: BTreeMap::new(),
        questions: BTreeSet::from([question("holder:data_container:prisma/User")]),
    };
    let basis = Basis {
        snapshot: snapshot(),
        analysis_inputs: BTreeSet::new(),
        approved_context_hash: None,
        scope: EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0".into(),
        evaluation_code: "0".into(),
        catalogue_hash: "0".into(),
        stale_catalogue_entries: BTreeSet::new(),
    };
    let evaluation = Evaluation {
        basis_id: basis.id(),
        basis,
        requirements: vec![],
        declarations: vec![],
        questions: vec![],
        derived: vec![],
    };
    (run, evaluation)
}

fn exported() -> Value {
    let (run, evaluation) = stored();
    export_of(&run, &evaluation)
}

/// The eval document of `run`, checked against the published schema.
fn export_of(run: &Run, evaluation: &Evaluation) -> Value {
    let mut out = Vec::new();
    eval::export(run, evaluation, &mut out).unwrap();
    let document: Value = serde_json::from_slice(&out).unwrap();
    let schema = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/evaluation/appintel-eval-1/schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(schema).unwrap()).unwrap();
    let mut schemas = boon::Schemas::new();
    let mut compiler = boon::Compiler::new();
    compiler
        .add_resource("urn:appintel:eval:1", schema)
        .unwrap();
    let index = compiler
        .compile("urn:appintel:eval:1", &mut schemas)
        .unwrap();
    if let Err(error) = schemas.validate(&document, index) {
        panic!("{error:#}\n{document:#}");
    }
    document
}

fn subject(document: &Value, predicate: &str) -> Value {
    let claim = (document["claims"].as_array().unwrap().iter())
        .find(|c| c["type"] == predicate)
        .unwrap();
    json!([claim["subject"], claim["object"]])
}

/// Semantics §§4 and 14: the native key without its kind prefix and its
/// repository segments.
#[test]
fn native_keys_become_natural_keys_without_the_repository() {
    let document = exported();
    assert_eq!(
        subject(&document, "writes"),
        json!([
            {"kind": "function", "name": "app/route.ts#POST"},
            {"kind": "datastore", "name": "api@env:DATABASE_URL"},
        ])
    );
    assert_eq!(
        subject(&document, "uses_package"),
        json!([
            {"kind": "gdpr:processing_activity", "name": "newsletter"},
            {"kind": "package", "name": "pkg:npm/next"},
        ])
    );
    assert_eq!(
        subject(&document, "contact")[0],
        json!({"kind": "system", "name": REPO})
    );
    // A holder is the entity holding the data; a container, its root field.
    assert_eq!(
        document["questions"][0]["subject"],
        json!({"kind": "data_field", "name": "prisma/User/$"})
    );
}

/// A confirmed flow stored before its ends had roles (every step
/// "supports"): its anchors from its key, the first trace step at the source
/// end, the last at the sink end, every step in between.
#[test]
fn a_confirmed_flow_carries_its_anchors_and_evidence_at_both_ends() {
    let document = exported();
    let [flow] = &document["flows"].as_array().unwrap()[..] else {
        panic!("{}", document["flows"])
    };
    assert_eq!(flow["trigger"], "endpoint:./http/POST/api/users");
    assert_eq!(
        flow["source"]["anchor"],
        "endpoint:./http/POST/api/users/input$"
    );
    assert_eq!(
        flow["sink"]["anchor"],
        "host:mail.example.com/op:unresolved"
    );
    let line = |evidence: &Value| evidence["locator"]["start_line"].clone();
    assert_eq!(line(&flow["source"]["evidence"][0]), 1);
    assert_eq!(line(&flow["sink"]["evidence"][0]), 3);
    assert_eq!(flow["steps"].as_array().unwrap().len(), 3);
    assert_eq!(flow["store_id"], self::flow());
}

#[test]
fn a_catalogue_locator_keeps_its_entry_and_hash() {
    let document = exported();
    let claim = (document["claims"].as_array().unwrap().iter())
        .find(|c| c["type"] == "uses_package")
        .unwrap();
    assert_eq!(
        claim["evidence"][0],
        json!({"origin": "documented", "role": "supports", "locator":
            {"kind": "catalogue", "entry_id": "mailer", "catalogue_sha256": "c".repeat(64)}})
    );
}

/// Every string passes the redactor on the way out, so a personal value
/// the store holds unredacted does not reach the document.
#[test]
fn every_string_is_redacted_on_export() {
    let document = exported().to_string();
    assert!(
        !document.contains("dpo@acme-shop.example.com"),
        "{document}"
    );
    assert!(document.contains("<redacted:email>"), "{document}");
}

/// #182: the ends of a flow are its stored source and sink roles, one per
/// trace, wherever they stand in the evidence; every role exports as
/// "supports" (the schema has only supports and opposes).
#[test]
fn a_flows_ends_are_its_stored_source_and_sink_roles() {
    let (mut run, evaluation) = stored();
    let role = |role: &str, range| Evidence {
        role: role.into(),
        ..code(range)
    };
    run.claims[0].evidence = vec![
        role("source", 37..60),
        role("sink", 70..90),
        role("source", 27..30),
        role("supports", 37..60),
        role("sink", 70..90),
    ];
    let document = export_of(&run, &evaluation);
    let flow = &document["flows"][0];
    let lines = |end: &Value| -> Vec<Value> {
        (end.as_array().unwrap().iter())
            .map(|e| {
                assert_eq!(e["role"], "supports");
                e["locator"]["start_line"].clone()
            })
            .collect()
    };
    assert_eq!(lines(&flow["source"]["evidence"]), [json!(2), json!(1)]);
    assert_eq!(lines(&flow["sink"]["evidence"]), [json!(3), json!(3)]);
    assert_eq!(lines(&flow["steps"]).len(), 5);
}

/// Semantics §7: a flow stored at its entry function is triggered by the
/// endpoint that function implements; the stored key stays its store id.
#[test]
fn a_flow_at_an_endpoints_function_is_triggered_by_the_endpoint() {
    let (mut run, evaluation) = stored();
    let entry = "entry:app/route.ts#POST";
    let key = format!("flow:{entry}|{entry}/input$|host:mail.example.com/op:unresolved");
    run.entities.insert(key.clone(), "flow".into());
    run.claims[0].subject = key.clone();
    run.claims.push(claim(
        "function:app/route.ts#POST",
        "implements_endpoint",
        ClaimTarget::Entity(format!("endpoint:{REPO}/./http/POST/api/users")),
        vec![code(0..33)],
    ));
    let document = export_of(&run, &evaluation);
    let flow = &document["flows"][0];
    assert_eq!(flow["trigger"], "endpoint:./http/POST/api/users");
    assert_eq!(
        flow["source"]["anchor"],
        "endpoint:./http/POST/api/users/input$"
    );
    assert_eq!(flow["store_id"], key);
    // The flow's entity name everywhere follows its anchors.
    assert_eq!(
        subject(&document, "data_reaches")[0]["name"],
        "endpoint:./http/POST/api/users|endpoint:./http/POST/api/users/input$|host:mail.example.com/op:unresolved"
    );
}

/// Semantics §§6 and 7: the store holds no claim placing a field or
/// categorising a flow, so the document says those were not looked for
/// rather than reporting that none were found.
#[test]
fn placements_and_flow_categories_the_store_cannot_hold_are_not_examined() {
    let (mut run, evaluation) = stored();
    run.claims.push(claim(
        &format!("data_field:{REPO}/prisma/User/$.email"),
        "gdpr:data_category",
        ClaimTarget::Value("user.contact.email".into()),
        vec![code(0..6)],
    ));
    let document = export_of(&run, &evaluation);
    assert_eq!(
        document["inventory"][0]["not_examined"],
        json!(["collected", "stored", "logged", "sent"])
    );
    assert_eq!(
        document["flows"][0]["not_examined"],
        json!(["data_categories"])
    );
}

/// A function implementing two endpoints names neither: its flow keeps its
/// `entry:` trigger.
#[test]
fn a_flow_at_a_function_implementing_two_endpoints_keeps_its_entry_trigger() {
    let (mut run, evaluation) = stored();
    let entry = "entry:app/route.ts#POST";
    let key = format!("flow:{entry}|{entry}/input$|host:mail.example.com/op:unresolved");
    run.entities.insert(key.clone(), "flow".into());
    run.claims[0].subject = key;
    for endpoint in ["./http/POST/api/users", "./http/PUT/api/users"] {
        run.claims.push(claim(
            "function:app/route.ts#POST",
            "implements_endpoint",
            ClaimTarget::Entity(format!("endpoint:{REPO}/{endpoint}")),
            vec![code(0..33)],
        ));
    }
    let document = export_of(&run, &evaluation);
    let flow = &document["flows"][0];
    assert_eq!(flow["trigger"], entry);
    assert_eq!(flow["source"]["anchor"], format!("{entry}/input$"));
}

/// Every `claims` array of ids anywhere in `value`, flattened.
fn cited_ids(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match (key.as_str(), value) {
                    ("claims", Value::Array(ids)) if ids.iter().all(Value::is_string) => {
                        into.extend(ids.iter().map(|id| id.as_str().unwrap().to_owned()))
                    }
                    _ => cited_ids(value, into),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| cited_ids(v, into)),
        _ => {}
    }
}

/// A claim the document cannot hold (its subject names no kind of the
/// schema) gets no id, so nothing cites an id the document lacks.
#[test]
fn every_cited_claim_is_in_the_document() {
    let (mut run, mut evaluation) = stored();
    let unmappable = claim(
        "unknownkind:x",
        "writes",
        ClaimTarget::Entity("function:app/route.ts#POST".into()),
        vec![code(0..6)],
    );
    let cited = vec![unmappable.reference(), run.claims[1].reference()];
    run.claims.insert(0, unmappable);
    let result = |label: &str, value: &str| ResultObject {
        label: label.into(),
        value: value.into(),
        coverage: ResultCoverage {
            complete: true,
            statement: "s".into(),
            examined: vec![],
            not_examined: vec![],
            gaps: vec![],
        },
        children: vec![],
        decided_by: vec![],
        limited_by: vec![],
        contradictions: vec![],
        risk_acceptances: vec![],
        claims: cited.clone(),
    };
    evaluation.requirements = vec![RequirementResult {
        requirement: "gdpr-1".into(),
        applicability: result("applicability", "applies"),
        facets: BTreeMap::from([("technical".into(), result("check", "satisfied"))]),
    }];
    let document = export_of(&run, &evaluation);
    let ids: BTreeSet<&str> = (document["claims"].as_array().unwrap().iter())
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    // The check cites the mapped claim it rests on, and only that one.
    let writes = (document["claims"].as_array().unwrap().iter())
        .find(|c| c["type"] == "writes")
        .unwrap();
    assert_eq!(
        document["requirements"][0]["facets"]["technical"]["checks"][0]["claims"],
        json!([writes["id"]])
    );
    let mut cited = Vec::new();
    cited_ids(&document, &mut cited);
    for id in cited {
        assert!(ids.contains(id.as_str()), "{id} is cited but not listed");
    }
}

/// Spec #170: why something was not examined is structured, one entry per
/// reason: an entity gap names its entities by natural key, a construct gap
/// only its reason. An item no schema kind names is left out of its gap.
#[test]
fn a_results_gaps_are_exported_by_reason_with_their_entities() {
    use appintel_model::{Gap, GapReason};
    let (run, mut evaluation) = stored();
    let file = format!("file:{REPO}/broken.ts");
    let coverage = ResultCoverage {
        complete: false,
        statement: String::new(),
        examined: vec![],
        not_examined: vec![file.clone()],
        gaps: vec![
            Gap {
                reason: GapReason::FileNotParsed,
                items: vec![file, "unknownkind:x".into()],
            },
            GapReason::GuardByReference.into(),
        ],
    };
    let result = |label: &str, value: &str| ResultObject {
        label: label.into(),
        value: value.into(),
        coverage: coverage.clone(),
        children: vec![],
        decided_by: vec![],
        limited_by: vec![],
        contradictions: vec![],
        risk_acceptances: vec![],
        claims: vec![],
    };
    evaluation.requirements = vec![RequirementResult {
        requirement: "gdpr-12".into(),
        applicability: result("applicability", "applies"),
        facets: BTreeMap::from([(
            "technical".into(),
            result("access_control_on_endpoints", "needs review"),
        )]),
    }];
    let document = export_of(&run, &evaluation);
    let expected = json!([
        {"reason": "file_not_parsed", "entities": [{"kind": "file", "name": "broken.ts"}]},
        {"reason": "guard_by_reference", "entities": []},
    ]);
    let requirement = &document["requirements"][0];
    assert_eq!(requirement["applicability"]["coverage"]["gaps"], expected);
    assert_eq!(
        requirement["facets"]["technical"]["coverage"]["gaps"],
        expected
    );
    assert_eq!(
        requirement["facets"]["technical"]["checks"][0]["coverage"]["gaps"],
        expected
    );
    assert_eq!(document["version"], "1.2.0");
}
