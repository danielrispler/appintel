//! `appintel export --format appintel-eval/1` (#177, spec #170 seam 1):
//! the conformance export of what the store holds, checked against the
//! public schema and against the native export of the same run.

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{approve, declare, version};
use serde_json::Value;
use std::collections::BTreeSet;

const EVAL: &str = "appintel-eval/1";
/// The claim types the evaluation derives and stores with its results,
/// which only the eval document carries.
const DERIVED: [&str; 2] = ["personal_data_signal", "gdpr:erasure_reach"];

/// The M1 application with a notice, recipients and declared categories,
/// approved, so the run holds code, declaration and document evidence. A
/// stand-in engine confirms every candidate flow with a source-to-sink trace.
fn declared_application() -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    source(
        root,
        "sender.ts",
        "export function send() {\n  fetch(\"https://pay.example.com/charge\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    crate::analysis::tests::analyse_at(&folder, 0);
    let notice = crate::context_tests::declarations_path(&folder).with_file_name("notice.md");
    std::fs::create_dir_all(notice.parent().unwrap()).unwrap();
    std::fs::write(
        &notice,
        "# Privacy notice\n\nWe share data with Example Pay.\n",
    )
    .unwrap();
    declare(
        &folder,
        "scope:\n  applies: true\n\
         documents:\n  - kind: privacy_notice\n    path: notice.md\n\
         data_categories:\n  - field: prisma/User/$.email\n    category: user.contact.email\n\
         subject_identifiers:\n  - field: prisma/User/$.id\n\
         recipients:\n  - organisation: Example Pay\n    hosts: [pay.example.com]\n    stores_personal_data: true\n",
    );
    let hash = version(&folder);
    approve(&folder, root, &hash);
    (platform, repository, folder)
}

fn export(folder: &DataFolder, args: &[&str]) -> String {
    let (status, json, stderr) = run(folder, args);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    json
}

fn validate(document: &Value) -> Result<(), String> {
    let schema = Path::new(env!("CARGO_MANIFEST_DIR"))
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
    schemas
        .validate(document, index)
        .map_err(|error| format!("{error:#}"))
}

#[test]
fn the_eval_export_validates_against_the_published_schema() {
    let (_platform, _repository, folder) = declared_application();
    let json = export(&folder, &["export", "--format", EVAL]);
    let document: Value = serde_json::from_str(&json).unwrap();
    if let Err(error) = validate(&document) {
        panic!("{error}\n{json}");
    }
    assert_eq!(document["format"], EVAL);
    assert_eq!(document["configuration"], "D");
}

/// Without the flag, or naming the native format, `export` writes
/// `appintel-export/2`; an unknown format is refused before anything is
/// written, naming the formats there are.
#[test]
fn the_format_flag_chooses_the_format_and_refuses_an_unknown_one() {
    let (_platform, _repository, folder) = declared_application();
    let default = export(&folder, &["export"]);
    assert!(
        default.contains("\"format\": \"appintel-export/2\""),
        "{default}"
    );
    assert_eq!(
        export(&folder, &["export", "--format", "appintel-export/2"]),
        default
    );
    let (status, stdout, stderr) = run(&folder, &["export", "--format", "appintel-eval/2"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.contains("unknown format `appintel-eval/2`")
            && stderr.contains("appintel-export/2")
            && stderr.contains("appintel-eval/1"),
        "{stderr}"
    );
}

/// The same stored run in both formats: everything the native export holds
/// that the store keeps today is in the eval document with the same meaning,
/// matched without reading statements.
#[test]
fn the_eval_export_holds_what_the_native_export_of_the_same_run_holds() {
    let (_platform, _repository, folder) = declared_application();
    let native: Value = serde_json::from_str(&export(&folder, &["export"])).unwrap();
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    assert!(
        !array(&eval["flows"]).is_empty(),
        "no confirmed flow to compare"
    );
    assert_complete(&native, &eval);
}

/// A store written before flow evidence had source and sink roles (#182)
/// holds every trace step as "supports". It exports the same native
/// document, and an eval document that still validates and is complete.
#[test]
fn a_store_from_before_flow_roles_exports_in_both_formats() {
    let (_platform, _repository, folder) = declared_application();
    let native = export(&folder, &["export"]);
    let changed = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE evidence SET role = 'supports' WHERE role IN ('source', 'sink')",
            [],
        )
        .unwrap();
    assert!(changed > 0);
    assert_eq!(export(&folder, &["export"]), native);
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    validate(&eval).unwrap();
    assert_complete(&serde_json::from_str(&native).unwrap(), &eval);
}

/// A store written by M3: schema version 13, its results kept with no
/// derived claims under the basis this build computes (the evaluation code
/// hash need not move: a change to the pack or the store alone leaves it).
/// Such results are not reused: the run is evaluated again, and exports in
/// both formats, the native one as before, the eval one with the claims
/// derived now.
#[test]
fn a_store_written_by_m3_exports_in_both_formats() {
    let (_platform, _repository, folder) = declared_application();
    let before = export(&folder, &["export"]);
    let db = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
    db.execute_batch(
        "ALTER TABLE evaluation_basis DROP COLUMN derived;
        ALTER TABLE index_entry ADD COLUMN legacy INTEGER NOT NULL DEFAULT 0;
        PRAGMA user_version = 13;",
    )
    .unwrap();
    drop(db);

    let native = export(&folder, &["export"]);
    assert_eq!(native, before);
    let json = export(&folder, &["export", "--format", EVAL]);
    let eval: Value = serde_json::from_str(&json).unwrap();
    if let Err(error) = validate(&eval) {
        panic!("{error}\n{json}");
    }
    assert_complete(&serde_json::from_str(&native).unwrap(), &eval);
    assert!(
        (array(&eval["claims"]).iter()).any(|c| c["type"] == "personal_data_signal"),
        "{json}"
    );
}

/// The claims the evaluation derives (#178), stored with its results: the
/// name signal on the user's email and the erasure trigger's reach to the
/// deletion, each with its code evidence and that evidence's origin. The
/// native export does not carry them. The email's category, declared and
/// signalled, is one inventory entry citing both claims.
#[test]
fn the_claims_derived_during_evaluation_are_exported_with_their_evidence_and_origin() {
    use crate::erasure_tests::{DELETES_BY_ID, IDENTIFIER, TRIGGER, USER};
    const EMAIL: &str =
        "data_categories:\n  - field: prisma/User/$.email\n    category: user.contact.email\n";

    let (_platform, repository, folder) = crate::erasure_tests::shop(USER, DELETES_BY_ID);
    crate::erasure_tests::declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}{EMAIL}"),
    );
    let native = export(&folder, &["export"]);
    let json = export(&folder, &["export", "--format", EVAL]);
    let eval: Value = serde_json::from_str(&json).unwrap();
    if let Err(error) = validate(&eval) {
        panic!("{error}\n{json}");
    }
    assert_complete(&serde_json::from_str(&native).unwrap(), &eval);
    for derived in DERIVED {
        assert!(!native.contains(derived), "{derived} in the native export");
    }

    let claim = |kind: &str, subject: &str| -> &Value {
        (array(&eval["claims"]).iter())
            .find(|c| c["type"] == kind && c["subject"]["name"] == subject)
            .unwrap_or_else(|| panic!("no {kind} on {subject} in {json}"))
    };
    let signal = claim("personal_data_signal", "prisma/User/$.email");
    assert_eq!(signal["subject"]["kind"], "data_field");
    assert_eq!(signal["value"], "user.contact.email");
    assert_eq!(signal["standing"], "supported");
    let reach = claim("gdpr:erasure_reach", "erase.ts#eraseUser");
    assert_eq!(reach["subject"]["kind"], "function");
    assert_eq!(reach["value"], "reachable|erase.ts#handleErasure");
    for (claim, path) in [(signal, "prisma/schema.prisma"), (reach, "erase.ts")] {
        let evidence = array(&claim["evidence"]);
        assert!(!evidence.is_empty(), "{claim}");
        for item in evidence {
            assert_eq!(item["origin"], "static_observation", "{claim}");
            assert_eq!(item["locator"]["path"], path, "{claim}");
        }
    }
    let email = (array(&eval["inventory"]).iter())
        .find(|f| f["field"] == "prisma/User/$.email")
        .unwrap_or_else(|| panic!("no email field in {json}"));
    let [category] = &array(&email["categories"])[..] else {
        panic!("{email}")
    };
    assert_eq!(category["category"], "user.contact.email");
    let cited = array(&category["claims"]);
    assert_eq!(cited.len(), 2, "{email}");
    assert!(cited.contains(&signal["id"]), "{email}");
}

/// Requirements 6, 9 and 12 hold their technical checks under `all_of`;
/// each check over an inventory keeps every item with its own value. The
/// native export holds no items there, so the fixture is the reference:
/// two recipients (one declared, one called), two Prisma models and three
/// endpoints, of which the two API routes have a guard chain to review.
#[test]
fn checks_inside_all_of_keep_their_per_item_values() {
    let (_platform, _repository, folder) = declared_application();
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    let recipients = serde_json::json!([
        ["third_party", "example pay", "unknown"],
        ["external_host", "api.example.test", "unknown"],
    ]);
    let expected = serde_json::json!([
        ["gdpr-6", "recipients_stated_in_notice", recipients],
        ["gdpr-6", "transfers_stated_in_notice", recipients],
        [
            "gdpr-9",
            "erasure_reaches_datastores",
            [
                ["data_field", "prisma/Post/$", "unknown"],
                ["data_field", "prisma/User/$", "unknown"],
            ]
        ],
        ["gdpr-9", "erasure_reaches_processors", recipients],
        ["gdpr-12", "transport_encryption", []],
        ["gdpr-12", "encryption_at_rest", []],
        [
            "gdpr-12",
            "access_control_on_endpoints",
            [
                ["endpoint", "./http/GET/api/users", "needs review"],
                ["endpoint", "./http/POST/api/users", "needs review"],
                [
                    "endpoint",
                    "./next-action/app/actions/subscribe.ts#subscribe",
                    "unknown"
                ],
            ]
        ],
        ["gdpr-12", "no_personal_data_in_logs", []],
    ]);
    let found: Vec<Value> = ["gdpr-6", "gdpr-9", "gdpr-12"]
        .iter()
        .flat_map(|id| {
            let requirement = (array(&eval["requirements"]).iter())
                .find(|r| r["requirement"] == *id)
                .unwrap();
            array(&requirement["facets"]["technical"]["checks"])
                .iter()
                .map(|check| {
                    let items: Vec<Value> = (array(&check["items"]).iter())
                        .map(|i| {
                            serde_json::json!([
                                i["entity"]["kind"],
                                i["entity"]["name"],
                                i["value"]
                            ])
                        })
                        .collect();
                    serde_json::json!([id, check["check"], items])
                })
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(Value::from(found), expected);
}

/// The types of the claims an item cites, looked up by id in the claims
/// section.
fn cited_types(eval: &Value, requirement: &str, check: &str, entity: &str) -> BTreeSet<String> {
    let requirement = (array(&eval["requirements"]).iter())
        .find(|r| r["requirement"] == requirement)
        .unwrap();
    let item = (requirement["facets"].as_object().unwrap().values())
        .flat_map(|facet| array(&facet["checks"]))
        .filter(|c| c["check"] == check)
        .flat_map(|c| array(&c["items"]))
        .find(|i| i["entity"]["name"] == entity)
        .unwrap_or_else(|| panic!("no item {entity} of {check}"));
    (array(&item["claims"]).iter())
        .map(|id| {
            let claim = (array(&eval["claims"]).iter())
                .find(|c| c["id"] == *id)
                .unwrap();
            claim["type"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// Each item cites the claims that found it and those its eligibility and
/// value were decided from (#180): a recipient by its declared organisation
/// or the outbound call to its host, a role and storage declaration for a
/// processor, a data container by its fields and their declared category,
/// an endpoint by the function implementing it.
#[test]
fn items_cite_the_claims_that_found_and_decided_them() {
    let (_platform, _repository, folder) = declared_application();
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    let expected = [
        (
            "gdpr-6",
            "recipients_stated_in_notice",
            "example pay",
            &["organisation", "has_host"][..],
        ),
        (
            "gdpr-6",
            "recipients_stated_in_notice",
            "api.example.test",
            &["external_host"],
        ),
        (
            "gdpr-6",
            "transfers_stated_in_notice",
            "example pay",
            &["organisation"],
        ),
        (
            "gdpr-9",
            "erasure_reaches_processors",
            "example pay",
            &["organisation", "gdpr:stores_personal_data"],
        ),
        (
            "gdpr-9",
            "erasure_reaches_datastores",
            "prisma/User/$",
            &["data_field", "gdpr:data_category"],
        ),
        (
            "gdpr-9",
            "erasure_reaches_datastores",
            "prisma/Post/$",
            &["data_field"],
        ),
        (
            "gdpr-12",
            "access_control_on_endpoints",
            "./http/GET/api/users",
            &["implements_endpoint"],
        ),
    ];
    for (requirement, check, entity, types) in expected {
        let cited = cited_types(&eval, requirement, check, entity);
        for kind in types {
            assert!(
                cited.contains(*kind),
                "{check} {entity} cites {cited:?}, not {kind}"
            );
        }
    }
}

/// A deletion of the user by its declared identifier, reachable from the
/// declared trigger, satisfies the user's container: the item cites the
/// site, its reach from the trigger (a claim derived during evaluation),
/// both declarations and the field's category. The route row's item,
/// satisfied by it, cites the same.
#[test]
fn a_satisfied_erasure_item_cites_the_deletion_its_reach_and_the_declarations() {
    use crate::erasure_tests::{DELETES_BY_ID, IDENTIFIER, TRIGGER, USER};
    let (_platform, repository, folder) = crate::erasure_tests::shop(USER, DELETES_BY_ID);
    crate::erasure_tests::declare_and_approve(
        &folder,
        repository.path(),
        &format!(
            "{TRIGGER}{IDENTIFIER}data_categories:\n  - field: prisma/User/$.email\n    category: user.contact.email\n"
        ),
    );
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    let decided = [
        "orm_site",
        "gdpr:erasure_reach",
        "gdpr:erasure_trigger",
        "gdpr:subject_identifier",
        "data_field",
        "gdpr:data_category",
    ];
    for check in [
        "erasure_reaches_datastores",
        "erasure_route_for_every_holder",
    ] {
        let cited = cited_types(&eval, "gdpr-9", check, "prisma/User/$");
        for kind in decided {
            assert!(cited.contains(kind), "{check} cites {cited:?}, not {kind}");
        }
    }
}

/// Results M3 stored, whose children hold no children of their own, whose
/// coverage holds no examined or not-examined lists (#181) and which cite no
/// claims (#180), still read: the native export is the same byte for byte,
/// and the eval document is valid, with no items for the checks inside
/// `all_of`, no lists and no cited claims. Results kept before migration 014
/// are evaluated again and gain them. (Results kept by a build before #180
/// are never read back as such: their basis names the pack version, which
/// the checks' change moved.)
#[test]
fn results_stored_by_m3_still_export_in_both_formats() {
    let (_platform, _repository, folder) = declared_application();
    let native = export(&folder, &["export"]);
    let db = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
    let rows: Vec<(i64, String)> = db
        .prepare("SELECT rowid, result FROM requirement_result")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    /// Removes every coverage list, counting the non-empty ones.
    fn strip_lists(value: &mut Value, removed: &mut usize) {
        strip(value, &["examined", "not_examined", "gaps"], removed)
    }
    fn strip(value: &mut Value, lists: &[&str], removed: &mut usize) {
        match value {
            Value::Object(map) => {
                for list in lists {
                    let list = map.remove(*list);
                    *removed += usize::from(list.is_some_and(|l| l != Value::Array(vec![])));
                }
                map.values_mut().for_each(|v| strip(v, lists, removed));
            }
            Value::Array(items) => items.iter_mut().for_each(|v| strip(v, lists, removed)),
            _ => {}
        }
    }
    let (mut stripped, mut lists, mut cited) = (0, 0, 0);
    for (rowid, result) in rows {
        let mut result: Value = serde_json::from_str(&result).unwrap();
        strip_lists(&mut result, &mut lists);
        strip(&mut result, &["claims"], &mut cited);
        for facet in result["facets"].as_object_mut().unwrap().values_mut() {
            for child in facet["children"].as_array_mut().unwrap() {
                stripped +=
                    usize::from(child.as_object_mut().unwrap().remove("children").is_some());
            }
        }
        db.execute(
            "UPDATE requirement_result SET result = ?1 WHERE rowid = ?2",
            rusqlite::params![result.to_string(), rowid],
        )
        .unwrap();
    }
    assert!(stripped > 0, "the fixture stores per-item values");
    assert!(lists > 0, "the fixture stores coverage lists");
    assert!(cited > 0, "the fixture stores claim references");
    drop(db);

    assert_eq!(export(&folder, &["export"]), native);
    let mut eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    if let Err(error) = validate(&eval) {
        panic!("{error}");
    }
    // The stored results were read, not evaluated again: no coverage list
    // is filled.
    let mut listed = 0;
    strip_lists(&mut eval["requirements"], &mut listed);
    assert_eq!(listed, 0);
    let gdpr_9 = (array(&eval["requirements"]).iter())
        .find(|r| r["requirement"] == "gdpr-9")
        .unwrap();
    for check in array(&gdpr_9["facets"]["technical"]["checks"]) {
        assert_eq!(check["items"], serde_json::json!([]), "{check}");
    }
    for requirement in array(&eval["requirements"]) {
        let mut results = Value::Array(vec![requirement["applicability"].clone()]);
        for facet in requirement["facets"].as_object().unwrap().values() {
            results
                .as_array_mut()
                .unwrap()
                .push(facet["checks"].clone());
        }
        let mut cited = 0;
        strip(&mut results, &["claims"], &mut cited);
        assert_eq!(cited, 0, "{requirement}");
    }

    // A store from before migration 014 (#178) keeps no derived claims, so
    // its results are evaluated again on read, and the lists come back.
    rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute("UPDATE evaluation_basis SET derived = NULL", [])
        .unwrap();
    assert_eq!(export(&folder, &["export"]), native);
    let mut eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    assert_results_cite_claims(&serde_json::from_str(&native).unwrap(), &eval);
    let mut listed = 0;
    strip_lists(&mut eval["requirements"], &mut listed);
    assert!(listed > 0, "the results were not evaluated again");
}

/// The completeness check, one helper per section. The tickets that fill
/// what the store does not hold yet (#178 to #182) extend these.
fn assert_complete(native: &Value, eval: &Value) {
    assert_results_complete(native, eval);
    assert_claims_complete(native, eval);
    assert_entities_complete(native, eval);
    assert_flows_complete(native, eval);
    assert_questions_complete(native, eval);
    assert_results_cite_claims(native, eval);
}

/// Every claim a result of the native run cites (#180), by id alone: each
/// applicability condition, check and item cites only claims of the
/// document's claims section (which `assert_claims_complete` matches to the
/// native claims), each one decided satisfied, violated or true cites at
/// least one, and so does every item, by the claims that found it. No
/// statement is read.
fn assert_results_cite_claims(native: &Value, eval: &Value) {
    let ids: Vec<&Value> = array(&eval["claims"]).iter().map(|c| &c["id"]).collect();
    let mut cited = 0;
    let mut check = |at: &str, result: &Value| {
        let claims = array(&result["claims"]);
        for id in claims {
            assert!(ids.contains(&id), "{at}: {id} names no claim");
        }
        let decided = ["satisfied", "violated", "true"].map(Value::from);
        if decided.contains(&result["value"]) {
            assert!(
                !claims.is_empty(),
                "{at} is decided and cites no claim: {result}"
            );
        }
        cited += claims.len();
    };
    let requirements = array(&eval["requirements"]);
    assert_eq!(
        requirements.len(),
        array(&native["evaluation"]["requirements"]).len()
    );
    for requirement in requirements {
        let id = requirement["requirement"].as_str().unwrap();
        let applicability = &requirement["applicability"];
        for condition in array(&applicability["conditions"])
            .iter()
            .chain(array(&applicability["exceptions"]))
        {
            check(&format!("{id} {}", condition["condition"]), condition);
        }
        for (name, facet) in requirement["facets"].as_object().unwrap() {
            for result in array(&facet["checks"]) {
                let at = format!("{id} {name} {}", result["check"]);
                check(&at, result);
                for item in array(&result["items"]) {
                    let at = format!("{at} {}", item["entity"]);
                    check(&at, item);
                    // At least the claims that found it.
                    assert!(!array(&item["claims"]).is_empty(), "{at} cites no claim");
                }
            }
        }
    }
    assert!(cited > 0, "no result cites a claim");
}

/// A file no extractor parsed may hold endpoints and datastores, so every
/// check over the endpoints or datastores found lists it as not examined.
#[test]
fn a_file_not_parsed_is_not_examined_by_the_inventories_it_could_add_to() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    source(root, "broken/compose.yaml", "services: [\n");
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    crate::analysis::tests::analyse_at(&folder, 0);
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    let broken = serde_json::json!({"kind": "file", "name": "broken/compose.yaml"});
    for name in [
        "encryption_at_rest",
        "access_control_on_endpoints",
        "retention_period_declared",
        "retention_mechanism",
    ] {
        let check = (array(&eval["requirements"]).iter())
            .flat_map(|r| r["facets"].as_object().unwrap().values())
            .flat_map(|facet| array(&facet["checks"]))
            .find(|c| c["check"] == name)
            .unwrap_or_else(|| panic!("no check {name}"));
        assert!(
            array(&check["coverage"]["not_examined"]).contains(&broken),
            "{check:#}"
        );
        let statement = check["coverage"]["statement"].as_str().unwrap();
        assert!(statement.contains("1 file not parsed"), "{check:#}");
    }
}

/// Spec #170: what each check did not examine, and why, is structured, so
/// a scorer never reads it from the statement. Leaf checks list what they
/// examined too: the external hosts reached, the functions writing logs.
/// Every gap's entities are among the check's items not examined.
#[test]
fn every_check_says_by_reason_what_it_did_not_examine() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    crate::analysis::tests::application(root);
    source(
        root,
        "sender.ts",
        "export function send(user, url) {\n  console.log(user.email);\n  fetch(\"https://pay.example.com/charge\");\n  fetch(\"http://localhost:3000/audit\");\n  fetch(url);\n}\n",
    );
    source(
        root,
        "compose.yaml",
        "services:\n  db:\n    image: postgres:16\n",
    );
    source(root, "broken/compose.yaml", "services: [\n");
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    crate::analysis::tests::analyse_at(&folder, 0);
    let eval: Value =
        serde_json::from_str(&export(&folder, &["export", "--format", EVAL])).unwrap();
    let checks: Vec<&Value> = (array(&eval["requirements"]).iter())
        .flat_map(|r| r["facets"].as_object().unwrap().values())
        .flat_map(|facet| array(&facet["checks"]))
        .collect();
    let check = |name: &str| -> &Value {
        (checks.iter().copied())
            .find(|c| c["check"] == name)
            .unwrap_or_else(|| panic!("no check {name}"))
    };
    let unparsed = "file_not_parsed";
    for (name, reasons) in [
        (
            "transport_encryption",
            &[
                "dynamic_host",
                "sdk_transport",
                "other_tls_setting",
                "private_host",
                unparsed,
            ][..],
        ),
        ("recipients_stated_in_notice", &["dynamic_host"]),
        ("erasure_reaches_processors", &["dynamic_host"]),
        (
            "no_personal_data_in_logs",
            &["indirect_log_value", "other_log_sink", unparsed],
        ),
        (
            "encryption_at_rest",
            &["encryption_configuration", unparsed],
        ),
        (
            "access_control_on_endpoints",
            &[
                "guard_in_called_function",
                "guard_by_reference",
                "other_guard_pattern",
                unparsed,
            ],
        ),
        ("retention_mechanism", &[unparsed]),
        ("retention_period_declared", &[unparsed]),
        (
            "erasure_reaches_datastores",
            &["datastore_not_linked", unparsed],
        ),
    ] {
        let coverage = &check(name)["coverage"];
        let given: Vec<&Value> = array(&coverage["gaps"])
            .iter()
            .map(|g| &g["reason"])
            .collect();
        assert_eq!(given, reasons, "{name}: {coverage:#}");
    }
    let broken = serde_json::json!([{"kind": "file", "name": "broken/compose.yaml"}]);
    let gap = |name: &str, reason: &str| -> Value {
        (array(&check(name)["coverage"]["gaps"]).iter())
            .find(|g| g["reason"] == reason)
            .unwrap()["entities"]
            .clone()
    };
    assert_eq!(gap("transport_encryption", unparsed), broken);
    assert_eq!(gap("no_personal_data_in_logs", unparsed), broken);
    assert_eq!(gap("erasure_reaches_datastores", unparsed), broken);
    assert_eq!(
        gap("transport_encryption", "sdk_transport"),
        serde_json::json!([])
    );
    assert_eq!(
        gap("recipients_stated_in_notice", "dynamic_host"),
        serde_json::json!([{"kind": "file", "name": "sender.ts"}])
    );
    assert_eq!(
        gap("transport_encryption", "private_host"),
        serde_json::json!([{"kind": "external_host", "name": "localhost"}])
    );
    assert!(
        !array(&gap("erasure_reaches_datastores", "datastore_not_linked")).is_empty(),
        "no datastore named"
    );
    let examined = |name: &str| array(&check(name)["coverage"]["examined"]).clone();
    assert!(
        examined("transport_encryption")
            .contains(&serde_json::json!({"kind": "external_host", "name": "pay.example.com"})),
        "{:#}",
        check("transport_encryption")
    );
    assert!(
        examined("no_personal_data_in_logs")
            .contains(&serde_json::json!({"kind": "function", "name": "sender.ts#send"})),
        "{:#}",
        check("no_personal_data_in_logs")
    );
    // Applicability ranged over the data fields its personal-data leaf read.
    let gdpr_12 = (array(&eval["requirements"]).iter())
        .find(|r| r["requirement"] == "gdpr-12")
        .unwrap();
    assert!(
        array(&gdpr_12["applicability"]["coverage"]["examined"])
            .contains(&serde_json::json!({"kind": "data_field", "name": "prisma/User/$.email"})),
        "{:#}",
        gdpr_12["applicability"]
    );
    for check in &checks {
        let not_examined = array(&check["coverage"]["not_examined"]);
        for gap in array(&check["coverage"]["gaps"]) {
            for entity in array(&gap["entities"]) {
                assert!(not_examined.contains(entity), "{check:#}");
            }
        }
    }
}

fn array(value: &Value) -> &Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not an array: {value}"))
}

/// Every requirement, applicability condition, facet, check and item, with
/// its value and coverage flag, and each check's examined items.
fn assert_results_complete(native: &Value, eval: &Value) {
    let mut items_examined = 0;
    let requirements = array(&native["evaluation"]["requirements"]);
    assert_eq!(requirements.len(), array(&eval["requirements"]).len());
    for expected in requirements {
        let id = &expected["requirement"];
        let actual = (array(&eval["requirements"]).iter())
            .find(|r| r["requirement"] == *id)
            .unwrap_or_else(|| panic!("{id} missing"));
        let applicability = &actual["applicability"];
        assert_eq!(
            applicability["value"], expected["applicability"]["value"],
            "{id}"
        );
        let pairs = |children: &Value| -> Vec<(Value, Value)> {
            array(children)
                .iter()
                .map(|c| (c["label"].clone(), c["value"].clone()))
                .collect()
        };
        let mut conditions: Vec<(Value, Value)> = (array(&applicability["conditions"]).iter())
            .chain(array(&applicability["exceptions"]))
            .map(|c| (c["condition"].clone(), c["value"].clone()))
            .collect();
        let mut stored = pairs(&expected["applicability"]["children"]);
        conditions.sort_by_key(|c| c.0.to_string());
        stored.sort_by_key(|c| c.0.to_string());
        assert_eq!(conditions, stored, "{id} applicability");

        let facets = expected["facets"].as_object().unwrap();
        assert_eq!(
            facets.keys().collect::<Vec<_>>(),
            actual["facets"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            "{id}"
        );
        for (name, stored) in facets {
            let facet = &actual["facets"][name];
            assert_eq!(facet["value"], stored["value"], "{id} {name}");
            assert_eq!(
                facet["coverage"]["complete"],
                stored["coverage"]["complete"]
            );
            let checks = array(&facet["checks"]);
            if stored["label"] == "all_of" {
                // The native export holds no items here; their values are
                // checked by `checks_inside_all_of_keep_their_per_item_values`.
                let found: Vec<_> = checks
                    .iter()
                    .map(|c| (&c["check"], &c["value"], &c["coverage"]["complete"]))
                    .collect();
                let expected: Vec<_> = array(&stored["children"])
                    .iter()
                    .map(|c| (&c["label"], &c["value"], &c["coverage"]["complete"]))
                    .collect();
                assert_eq!(found, expected, "{id} {name}");
            } else {
                let [check] = &checks[..] else {
                    panic!("{id} {name}: {checks:?}")
                };
                assert_eq!(check["check"], stored["label"]);
                assert_eq!(check["value"], stored["value"]);
                let values: Vec<_> = array(&check["items"]).iter().map(|i| &i["value"]).collect();
                let expected: Vec<_> = array(&stored["children"])
                    .iter()
                    .map(|c| &c["value"])
                    .collect();
                assert_eq!(values, expected, "{id} {name} items");
            }
            for check in checks {
                // Semantics §3: an inventory check examined every item of
                // its base inventory found, eligible or not.
                let examined = array(&check["coverage"]["examined"]);
                for item in array(&check["items"]) {
                    assert!(
                        examined.contains(&item["entity"]),
                        "{id} {name}: {} not examined",
                        item["entity"]
                    );
                }
                items_examined += examined.len();
                // A facet ranged over what its checks ranged over.
                for list in ["examined", "not_examined"] {
                    for entity in array(&check["coverage"][list]) {
                        assert!(
                            array(&facet["coverage"][list]).contains(entity),
                            "{id} {name}: facet {list} misses {entity}"
                        );
                    }
                }
            }
        }
    }
    assert!(items_examined > 0, "no check listed what it examined");
}

/// A locator's fields under one spelling, whichever format it came from.
fn locator(value: &Value) -> Value {
    let field = |names: &[&str]| {
        names
            .iter()
            .map(|n| &value[*n])
            .find(|v| !v.is_null())
            .cloned()
            .unwrap_or(Value::Null)
    };
    serde_json::json!([
        field(&["path"]),
        field(&["start_line", "sl"]),
        field(&["end_line", "el"]),
        field(&["start_column", "sc"]),
        field(&["end_column", "ec"]),
        field(&["start_byte"]),
        field(&["end_byte"]),
        field(&["content_sha256"]),
        field(&["item_sha256", "item_hash"]),
        field(&["context_version"]),
        field(&["document_sha256"]),
        field(&["quote_sha256"]),
        field(&["entry_id"]),
        field(&["catalogue_sha256"]),
    ])
}

/// Every claim of the run and every declaration, with its type, scope,
/// standing and each evidence item's origin and locator; every other claim
/// of the document is a derived one with evidence of a stated origin.
fn assert_claims_complete(native: &Value, eval: &Value) {
    let key = |claim: &Value, predicate: &str| {
        let evidence: Vec<Value> = array(&claim["evidence"])
            .iter()
            .map(|e| serde_json::json!([e["origin"], locator(&e["locator"])]))
            .collect();
        serde_json::json!([
            claim[predicate],
            claim["scope"],
            claim["standing"],
            evidence
        ])
        .to_string()
    };
    let mut stored: Vec<String> = (array(&native["run"]["claims"]).iter())
        .chain(array(&native["evaluation"]["declarations"]))
        .map(|c| key(c, "predicate"))
        .collect();
    let (derived, exported): (Vec<&Value>, Vec<&Value>) =
        (array(&eval["claims"]).iter()).partition(|c| DERIVED.iter().any(|d| c["type"] == *d));
    for claim in derived {
        let evidence = array(&claim["evidence"]);
        assert!(!evidence.is_empty(), "{claim}");
        assert!(evidence.iter().all(|e| e["origin"].is_string()), "{claim}");
    }
    let mut exported: Vec<String> = exported.into_iter().map(|c| key(c, "type")).collect();
    stored.sort();
    exported.sort();
    assert_eq!(exported, stored);
}

/// Every entity a claim names, by its native key.
fn assert_entities_complete(native: &Value, eval: &Value) {
    let exported: Vec<&Value> = (array(&eval["architecture"]["entities"]).iter())
        .map(|e| &e["store_id"])
        .collect();
    let claims = array(&native["run"]["claims"]);
    for key in native["run"]["entities"].as_object().unwrap().keys() {
        let named = claims
            .iter()
            .any(|c| c["subject"] == *key || c["target"]["entity"] == *key);
        if named {
            assert!(
                exported.contains(&&Value::from(key.as_str())),
                "{key} missing"
            );
        }
    }
}

/// Every confirmed flow, by its native key: its trigger, source and sink
/// anchors are the key's, without the repository; its steps are the claim's
/// evidence; and its source and sink evidence are the trace's first and
/// last step (the stand-in engine traces one step at each end).
fn assert_flows_complete(native: &Value, eval: &Value) {
    let repository = native["run"]["snapshot"]["repository"].as_str().unwrap();
    let confirmed: Vec<&Value> = (array(&native["run"]["claims"]).iter())
        .filter(|c| c["predicate"] == "data_reaches")
        .collect();
    let flows = array(&eval["flows"]);
    assert_eq!(flows.len(), confirmed.len());
    let locators = |items: &Value| -> Vec<Value> {
        array(items)
            .iter()
            .map(|e| locator(&e["locator"]))
            .collect()
    };
    for (flow, claim) in flows.iter().zip(confirmed) {
        assert_eq!(flow["store_id"], claim["subject"]);
        let anchors = format!(
            "flow:{}|{}|{}",
            flow["trigger"].as_str().unwrap(),
            flow["source"]["anchor"].as_str().unwrap(),
            flow["sink"]["anchor"].as_str().unwrap()
        );
        let mut key = claim["subject"].as_str().unwrap().to_owned();
        // Semantics §7: an entry function's flow is the endpoint's.
        for implements in (array(&native["run"]["claims"]).iter())
            .filter(|c| c["predicate"] == "implements_endpoint")
        {
            let function = implements["subject"].as_str().unwrap();
            let endpoint = implements["target"]["entity"].as_str().unwrap();
            key = key.replace(&function.replacen("function:", "entry:", 1), endpoint);
        }
        assert_eq!(anchors, key.replace(&format!("{repository}/"), ""));
        let steps = locators(&claim["evidence"]);
        assert_eq!(locators(&flow["steps"]), steps);
        assert_eq!(locators(&flow["source"]["evidence"]), [steps[0].clone()]);
        assert_eq!(
            locators(&flow["sink"]["evidence"]),
            [steps[steps.len() - 1].clone()]
        );
        assert_ne!(steps[0], steps[steps.len() - 1]);
    }
}

/// Every open question of the run and of the evaluation.
fn assert_questions_complete(native: &Value, eval: &Value) {
    let key = |q: &Value| format!("{} {} {}", q["kind"], q["claim_type"], q["scope"]);
    let mut stored: Vec<String> = (array(&native["run"]["questions"]).iter())
        .chain(array(&native["evaluation"]["questions"]))
        .map(key)
        .collect();
    let mut exported: Vec<String> = array(&eval["questions"]).iter().map(key).collect();
    stored.sort();
    exported.sort();
    assert_eq!(exported, stored);
}
