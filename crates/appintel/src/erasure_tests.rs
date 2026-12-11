//! Requirement 9 through the CLI (#155): erasure reaches each data
//! container and processor, and every holder has an erasure route
//! (`gdpr-pack.md` section 4.2). The export carries each check's value and
//! coverage, so one container, or containers that fare alike, sit in each
//! fixture; the pack's tests read the items.

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{approve, declare, version};

const DATASOURCE: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n";
pub(crate) const USER: &str = "model User {\n  id Int @id\n  email String\n}\n";
/// Posts carry an email, so they hold personal data as users do.
const POST: &str = "model Post {\n  id Int @id\n  authorId Int\n  email String\n  author User @relation(fields: [authorId], references: [id]CASCADE)\n}\n";

const CLIENT: &str =
    "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n";

/// A shop with `schema`, an outbound call and `erase.ts`.
pub(crate) fn shop(
    schema: &str,
    erase: &str,
) -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(
        root,
        "package.json",
        r#"{"name":"shop","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        root,
        "prisma/schema.prisma",
        &format!("{DATASOURCE}{schema}"),
    );
    source(root, "db.ts", CLIENT);
    source(root, "erase.ts", erase);
    source(
        root,
        "sender.ts",
        "export function send() {\n  fetch(\"https://pay.example.com/charge\");\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    (platform, repository, folder)
}

/// Declare `declarations` and approve their version.
pub(crate) fn declare_and_approve(folder: &DataFolder, repository: &Path, declarations: &str) {
    declare(folder, declarations);
    let hash = version(folder);
    approve(folder, repository, &hash);
}

fn export(folder: &DataFolder) -> serde_json::Value {
    let (status, json, stderr) = run(folder, &["export"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    serde_json::from_str(&json).unwrap()
}

fn requirement(folder: &DataFolder) -> serde_json::Value {
    export(folder)["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirement"] == "gdpr-9")
        .expect("requirement 9 is evaluated")
        .clone()
}

/// A technical check's result, or the documentation facet's.
fn check(folder: &DataFolder, name: &str) -> serde_json::Value {
    let requirement = requirement(folder);
    if name == "erasure_route_for_every_holder" {
        return requirement["facets"]["documentation"].clone();
    }
    requirement["facets"]["technical"]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == name)
        .unwrap_or_else(|| panic!("no {name} in {requirement:#}"))
        .clone()
}

fn value(folder: &DataFolder, name: &str) -> String {
    check(folder, name)["value"].as_str().unwrap().to_owned()
}

/// The claim types and subjects of the official evaluation's questions.
fn questions(folder: &DataFolder) -> Vec<(String, String)> {
    export(folder)["evaluation"]["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| {
            (
                q["claim_type"].as_str().unwrap().to_owned(),
                q["subject"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn asked(folder: &DataFolder, claim_type: &str) -> Vec<String> {
    (questions(folder).into_iter())
        .filter(|(kind, _)| kind == claim_type)
        .map(|(_, subject)| subject)
        .collect()
}

pub(crate) const TRIGGER: &str =
    "erasure_triggers:\n  - trigger: function:erase.ts#handleErasure\n";
pub(crate) const IDENTIFIER: &str = "subject_identifiers:\n  - field: prisma/User/$.id\n";
const DATASTORES: &str = "erasure_reaches_datastores";
const PROCESSORS: &str = "erasure_reaches_processors";
const ROUTE: &str = "erasure_route_for_every_holder";

/// `handleErasure` calls `eraseUser`, which deletes the user by its id.
pub(crate) const DELETES_BY_ID: &str = "import { prisma } from \"./db\";\nexport async function eraseUser(id: number) {\n  await prisma.user.delete({ where: { id } });\n}\nexport async function handleErasure(id: number) {\n  await eraseUser(id);\n}\n";

/// The recipient behind the shop's outbound call, with its role.
fn pay(role: &str, stores: bool) -> String {
    format!(
        "recipients:\n  - organisation: Example Pay\n    hosts: [pay.example.com]\n    stores_personal_data: {stores}\nprocessing_activities:\n  - name: Payments\n    recipients:\n      - recipient: Example Pay\n        role: {role}\n"
    )
}

#[test]
fn without_a_declared_trigger_the_technical_rows_are_unknown_with_a_question() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{IDENTIFIER}{}", pay("processor", true)),
    );
    assert_eq!(value(&folder, DATASTORES), "unknown");
    assert_eq!(value(&folder, PROCESSORS), "unknown");
    assert_eq!(
        asked(&folder, "gdpr:erasure_trigger").len(),
        1,
        "{:?}",
        questions(&folder)
    );
}

#[test]
fn with_neither_trigger_nor_identifier_declared_the_datastore_row_asks_for_both() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(&folder, repository.path(), &pay("processor", true));
    assert_eq!(value(&folder, DATASTORES), "unknown");
    assert_eq!(asked(&folder, "gdpr:erasure_trigger").len(), 1);
    assert_eq!(
        asked(&folder, "gdpr:subject_identifier"),
        ["data_container:prisma/User"],
        "{:?}",
        questions(&folder)
    );

    // A declared identifier closes its question; the trigger's stays.
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{IDENTIFIER}{}", pay("processor", true)),
    );
    assert!(asked(&folder, "gdpr:subject_identifier").is_empty());
    assert_eq!(asked(&folder, "gdpr:erasure_trigger").len(), 1);
}

#[test]
fn a_deletion_by_the_subject_identifier_reachable_from_the_trigger_satisfies_the_datastore_row() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(value(&folder, DATASTORES), "satisfied");
    assert!(asked(&folder, "gdpr:erasure_trigger").is_empty());
}

/// With two identifiers declared for one container, no order picks the one
/// a deletion is judged by: a deletion by either needs review, in whichever
/// order they are declared.
#[test]
fn with_several_identifiers_declared_for_a_container_its_deletion_needs_review() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    for order in [
        "  - field: prisma/User/$.id\n  - field: prisma/User/$.email\n",
        "  - field: prisma/User/$.email\n  - field: prisma/User/$.id\n",
    ] {
        declare_and_approve(
            &folder,
            repository.path(),
            &format!("{TRIGGER}subject_identifiers:\n{order}"),
        );
        let check = check(&folder, DATASTORES);
        assert_eq!(check["value"], "needs review", "{check:#}");
    }
}

#[test]
fn a_subject_targeted_deletion_the_trigger_does_not_reach_needs_review() {
    let (_p, repository, folder) = shop(
        USER,
        "import { prisma } from \"./db\";\nexport async function eraseUser(id: number) {\n  await prisma.user.delete({ where: { id } });\n}\nexport async function handleErasure(id: number) {\n  return id;\n}\n",
    );
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(value(&folder, DATASTORES), "needs review");
}

#[test]
fn a_clean_up_job_deleting_other_records_does_not_satisfy_an_item_and_every_operation_resolved_is_violated()
 {
    let (_p, repository, folder) = shop(
        USER,
        "import { prisma } from \"./db\";\nexport async function cleanUp(before: Date) {\n  await prisma.user.deleteMany({ where: { createdAt: { lt: before } } });\n}\nexport async function handleErasure() {\n  await cleanUp(new Date());\n}\n",
    );
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(value(&folder, DATASTORES), "violated");
}

#[test]
fn an_unresolved_operation_on_an_unreached_item_needs_review() {
    let (_p, repository, folder) = shop(
        USER,
        "import { prisma } from \"./db\";\nexport async function purge(filter: object) {\n  await prisma.user.deleteMany({ where: filter });\n}\nexport async function handleErasure() {\n  return 1;\n}\n",
    );
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(value(&folder, DATASTORES), "needs review");
}

#[test]
fn a_cascade_from_a_subject_targeted_deletion_reaches_the_dependent_container() {
    let declarations = format!("{TRIGGER}{IDENTIFIER}");
    let cascading = POST.replace("CASCADE", ", onDelete: Cascade");
    let (_p, repository, folder) = shop(&format!("{USER}{cascading}"), DELETES_BY_ID);
    declare_and_approve(&folder, repository.path(), &declarations);
    assert_eq!(value(&folder, DATASTORES), "satisfied");

    // Without the cascade the posts have no deletion at all.
    let plain = POST.replace("CASCADE", "");
    let (_p, repository, folder) = shop(&format!("{USER}{plain}"), DELETES_BY_ID);
    declare_and_approve(&folder, repository.path(), &declarations);
    assert_eq!(value(&folder, DATASTORES), "violated");
}

#[test]
fn without_a_declared_subject_identifier_the_item_is_unknown_with_a_question() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(&folder, repository.path(), TRIGGER);
    assert_eq!(value(&folder, DATASTORES), "unknown");
    assert_eq!(
        asked(&folder, "gdpr:subject_identifier"),
        ["data_container:prisma/User"]
    );
}

#[test]
fn the_processor_row_is_needs_review_unknown_or_not_applicable_and_never_violated() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    let declare_with = |extra: &str| {
        declare_and_approve(
            &folder,
            repository.path(),
            &format!("{TRIGGER}{IDENTIFIER}{extra}"),
        );
        value(&folder, PROCESSORS)
    };
    // Erasure at a processor can happen outside code.
    assert_eq!(declare_with(&pay("processor", true)), "needs review");
    // Its role or storage is not declared: eligibility is unknown.
    assert_eq!(declare_with(""), "unknown");
    assert_eq!(
        asked(&folder, "gdpr:recipient_role").len(),
        1,
        "{:?}",
        questions(&folder)
    );
    // A recipient that is no processor, or stores nothing, is ineligible.
    assert_eq!(declare_with(&pay("controller", true)), "not applicable");
    assert_eq!(declare_with(&pay("processor", false)), "not applicable");
}

#[test]
fn the_documentation_row_is_unknown_until_a_route_is_recorded_and_never_violated() {
    let (_p, repository, folder) = shop(USER, "export {};\n");
    // The shop's one recipient is a controller, so only the user table counts.
    let base = format!("{TRIGGER}{IDENTIFIER}{}", pay("controller", true));
    declare_and_approve(&folder, repository.path(), &base);
    // The user table is not erased and nothing records how it is.
    assert_eq!(value(&folder, ROUTE), "unknown");
    assert_eq!(asked(&folder, "gdpr:erasure_process").len(), 1);

    declare_and_approve(
        &folder,
        repository.path(),
        &format!(
            "{base}erasure_processes:\n  - holder: User\n    process: The operator deletes the account by hand on request.\n"
        ),
    );
    assert_eq!(value(&folder, ROUTE), "satisfied");
    assert!(asked(&folder, "gdpr:erasure_process").is_empty());
}

#[test]
fn the_documentation_row_is_satisfied_by_a_satisfied_technical_item() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}{}", pay("controller", true)),
    );
    assert_eq!(value(&folder, DATASTORES), "satisfied");
    assert_eq!(value(&folder, ROUTE), "satisfied");
}

#[test]
fn a_recipient_construct_not_examined_leaves_the_documentation_row_incomplete() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    source(
        repository.path(),
        "hook.ts",
        "export function hook(host: string) {\n  fetch(`https://${host}/in`);\n}\n",
    );
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}{}", pay("controller", true)),
    );
    assert_eq!(check(&folder, PROCESSORS)["coverage"]["complete"], false);
    let route = check(&folder, ROUTE);
    assert_eq!(route["coverage"]["complete"], false, "{route:#}");
    assert!(
        route["coverage"]["statement"]
            .as_str()
            .unwrap()
            .contains("hook.ts"),
        "{route:#}"
    );
}

#[test]
fn a_recorded_17_3_exception_exempts_the_requirement_and_its_absence_leaves_it_applicable() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(&folder, repository.path(), "scope:\n  applies: true\n");
    let applicability = requirement(&folder)["applicability"].clone();
    assert_ne!(applicability["value"], "exempt", "{applicability:#}");

    declare_and_approve(
        &folder,
        repository.path(),
        "scope:\n  applies: true\nexceptions:\n  - provision: 17(3)\n",
    );
    let applicability = requirement(&folder)["applicability"].clone();
    assert_eq!(applicability["value"], "exempt", "{applicability:#}");
}

#[test]
fn the_legal_row_stays_needs_review_whatever_the_technical_rows_say() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(
        requirement(&folder)["facets"]["legal"]["value"],
        "needs review"
    );
}

/// Requirement 9's datastore reach for `run`, evaluated now on its basis
/// with the approved declarations.
fn datastore_reach_of(folder: &DataFolder, run: &Run) -> String {
    datastore_check_of(folder, run).0["value"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Requirement 9's datastore row for `run`, as `datastore_reach_of`
/// evaluates it, and whether the results were reused.
fn datastore_check_of(folder: &DataFolder, run: &Run) -> (serde_json::Value, bool) {
    let (requirements, reused) = official_of(folder, run);
    let requirement = (requirements.as_array().unwrap().iter())
        .find(|r| r["requirement"] == "gdpr-9")
        .unwrap()
        .clone();
    let check = (requirement["facets"]["technical"]["children"]
        .as_array()
        .unwrap()
        .iter())
    .find(|c| c["label"] == DATASTORES)
    .unwrap()
    .clone();
    (check, reused)
}

/// The official requirement results for `run`, evaluated now on its basis
/// with the approved declarations, and whether they were reused.
fn official_of(folder: &DataFolder, run: &Run) -> (serde_json::Value, bool) {
    let config = folder.configuration().unwrap();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let context = crate::context::Context::load(
        folder,
        &config.trusted,
        &mut store,
        &run.snapshot.repository,
    )
    .unwrap();
    let evaluated = crate::evaluation::current(
        &config.trusted,
        &mut store,
        run,
        &context,
        appintel_pack::Catalogue::embedded(),
        appintel_pack::Date::of(std::time::SystemTime::now()),
    )
    .unwrap();
    (
        serde_json::to_value(&evaluated.official.requirements).unwrap(),
        evaluated.reused,
    )
}

/// Every facet value and child value at any depth of `requirements` that is
/// decided (satisfied or violated), as `requirement/facet/label: value`.
/// How many results, at any depth, name legacy data in their statement, and
/// those of them without the `legacy_index` gap.
fn legacy_gaps(requirements: &serde_json::Value) -> (usize, Vec<String>) {
    fn walk(row: &serde_json::Value, count: &mut usize, missing: &mut Vec<String>) {
        let coverage = &row["coverage"];
        if (coverage["statement"].as_str().unwrap()).contains("legacy data; re-analyze") {
            *count += 1;
            let gaps = coverage["gaps"].as_array().cloned().unwrap_or_default();
            if !gaps.contains(&serde_json::json!({"reason": "legacy_index"})) {
                missing.push(row["label"].to_string());
            }
        }
        for child in row["children"].as_array().into_iter().flatten() {
            walk(child, count, missing);
        }
    }
    let (mut count, mut missing) = (0, Vec::new());
    for requirement in requirements.as_array().unwrap() {
        for object in requirement["facets"].as_object().unwrap().values() {
            walk(object, &mut count, &mut missing);
        }
    }
    (count, missing)
}

fn decided(requirements: &serde_json::Value) -> Vec<String> {
    fn walk(row: &serde_json::Value, at: &str, found: &mut Vec<String>) {
        let value = row["value"].as_str().unwrap();
        if value == "satisfied" || value == "violated" {
            found.push(format!("{at}/{}: {value}", row["label"]));
        }
        for child in row["children"].as_array().into_iter().flatten() {
            walk(child, at, found);
        }
    }
    let mut found = Vec::new();
    for requirement in requirements.as_array().unwrap() {
        let id = requirement["requirement"].as_str().unwrap();
        for (facet, object) in requirement["facets"].as_object().unwrap() {
            walk(object, &format!("{id}/{facet}"), &mut found);
        }
    }
    found
}

/// A run without its own inputs, or whose index is legacy data, decides no
/// check: the clean-up job that requirement 9 finds violated on current data
/// (Codex's review of 03a734f) needs review on legacy data, with coverage
/// saying so, and is violated again once analysed afresh.
#[test]
fn legacy_data_decides_no_check_of_the_evaluation() {
    let (_p, repository, folder) = shop(
        USER,
        "import { prisma } from \"./db\";\nexport async function cleanUp(before: Date) {\n  await prisma.user.deleteMany({ where: { createdAt: { lt: before } } });\n}\nexport async function handleErasure() {\n  await cleanUp(new Date());\n}\n",
    );
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    let current = latest_run(&folder);
    assert_eq!(datastore_reach_of(&folder, &current), "violated");
    assert!(!decided(&official_of(&folder, &current).0).is_empty());

    let mut legacy = current.clone();
    legacy.id = "run-legacy".into();
    SqliteStore::open(folder.path().unwrap())
        .unwrap()
        .record_run(&legacy)
        .unwrap();
    let undecided = |run: &Run| {
        let (check, reused) = datastore_check_of(&folder, run);
        assert_eq!(check["value"], "needs review", "{check:#}");
        assert!(
            (check["coverage"]["statement"].as_str().unwrap()).contains("legacy data; re-analyze"),
            "{check:#}"
        );
        assert!(
            (check["coverage"]["gaps"].as_array().unwrap())
                .contains(&serde_json::json!({"reason": "legacy_index"})),
            "{check:#}"
        );
        assert!(!reused);
        let (requirements, _) = official_of(&folder, run);
        assert_eq!(decided(&requirements), Vec::<String>::new());
        // Every result legacy data left undecided says so as a gap too.
        let (legacy, without_gap) = legacy_gaps(&requirements);
        assert!(legacy > 1, "only the erasure check names legacy data");
        assert_eq!(without_gap, Vec::<String>::new());
    };
    undecided(&legacy);

    rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute("UPDATE index_entry SET legacy = 1", [])
        .unwrap();
    undecided(&current);

    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert_eq!(
        datastore_reach_of(&folder, &latest_run(&folder)),
        "violated"
    );
}

/// Data from before a run's own inputs and index were kept cannot decide
/// requirement 9's reach: a run recorded without its own inputs (before
/// migration 011), and index rows the migration 012 backfill assigned to an
/// input set (marked by migration 013), leave a subject-targeted deletion
/// needing review with coverage saying so, and the results are not kept.
#[test]
fn legacy_data_never_lets_erasure_reach_decide_the_datastore_row() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    let current = latest_run(&folder);
    assert_eq!(datastore_reach_of(&folder, &current), "satisfied");

    let mut legacy = current.clone();
    legacy.id = "run-legacy".into();
    SqliteStore::open(folder.path().unwrap())
        .unwrap()
        .record_run(&legacy)
        .unwrap();
    let legacy_data = |run: &Run| {
        for _ in 0..2 {
            let (check, reused) = datastore_check_of(&folder, run);
            assert_eq!(check["value"], "needs review", "{check:#}");
            assert!(
                check["coverage"]["statement"]
                    .as_str()
                    .unwrap()
                    .contains("legacy data; re-analyze"),
                "{check:#}"
            );
            assert!(
                (check["coverage"]["gaps"].as_array().unwrap())
                    .contains(&serde_json::json!({"reason": "legacy_index"})),
                "{check:#}"
            );
            assert!(!reused);
        }
    };
    legacy_data(&legacy);

    rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute("UPDATE index_entry SET legacy = 1", [])
        .unwrap();
    legacy_data(&current);

    // Analysing again writes the run's own index, which decides again.
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert_eq!(
        datastore_reach_of(&folder, &latest_run(&folder)),
        "satisfied"
    );
}

fn latest_run(folder: &DataFolder) -> Run {
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let repository = crate::repository::key(folder.repository()).unwrap();
    store.latest_run(&repository).unwrap().unwrap()
}

/// Erasure reach is read from the structural index of the evaluated run's
/// own extraction: a broad run of the same snapshot, which indexes an
/// out-of-scope intermediary's calls, does not make the trigger reach the
/// deletion for a run under a scope that excludes it.
#[test]
fn erasure_reach_reads_the_index_of_the_runs_own_scope() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let root = repository.path();
    source(
        root,
        "package.json",
        r#"{"name":"shop","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(root, "prisma/schema.prisma", &format!("{DATASOURCE}{USER}"));
    source(root, "db.ts", CLIENT);
    source(
        root,
        "erase.ts",
        "import { prisma } from \"./db\";\nimport { bridge } from \"./scripts/bridge\";\nexport async function eraseUser(id: number) {\n  await prisma.user.delete({ where: { id } });\n}\nexport async function handleErasure(id: number) {\n  await bridge(id);\n}\n",
    );
    source(
        root,
        "scripts/bridge.ts",
        "import { eraseUser } from \"../erase\";\nexport async function bridge(id: number) {\n  await eraseUser(id);\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), root).unwrap();
    let analyze = |args: &[&str]| {
        let (status, _, stderr) = run(&folder, args);
        assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
        latest_run(&folder)
    };
    let scoped = analyze(&["analyze", "--deterministic-only", "--exclude", "^scripts/"]);
    let broad = analyze(&["analyze", "--deterministic-only"]);
    assert_eq!(scoped.snapshot, broad.snapshot);
    declare_and_approve(&folder, root, &format!("{TRIGGER}{IDENTIFIER}"));

    assert_eq!(datastore_reach_of(&folder, &broad), "satisfied");
    assert_ne!(datastore_reach_of(&folder, &scoped), "satisfied");
}
