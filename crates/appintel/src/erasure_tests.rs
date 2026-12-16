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

fn datastore_check(erase: &str, path: &str, contents: &str, exclude: &[&str]) -> serde_json::Value {
    let (_platform, repository, folder) = shop(USER, erase);
    source(
        repository.path(),
        "package.json",
        r#"{"name":"shop","dependencies":{"@prisma/client":"*","drizzle-orm":"*","pg":"*"}}"#,
    );
    source(repository.path(), path, contents);
    let mut args = vec!["analyze", "--deterministic-only"];
    args.extend_from_slice(exclude);
    let (status, _, stderr) = run(&folder, &args);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    check(&folder, DATASTORES)
}

/// The datastore row of a Drizzle application whose `./tables` exports `db`
/// and `tables`, with `drizzle/users/$.id` declared as the identifier.
fn drizzle_check(tables: &str, erase: &str) -> serde_json::Value {
    let (_platform, repository, folder) = shop("", erase);
    let root = repository.path();
    source(
        root,
        "package.json",
        r#"{"name":"shop","dependencies":{"drizzle-orm":"*"}}"#,
    );
    source(
        root,
        "tables.ts",
        &format!(
            "import {{ pgSchema, pgTable, text }} from 'drizzle-orm/pg-core';\nimport {{ drizzle }} from 'drizzle-orm/node-postgres';\nexport const db = drizzle(url);\n{tables}"
        ),
    );
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    declare_and_approve(
        &folder,
        root,
        &format!("{TRIGGER}subject_identifiers:\n  - field: drizzle/users/$.id\n"),
    );
    check(&folder, DATASTORES)
}

#[test]
fn deleting_from_another_schemas_table_of_the_same_name_does_not_reach_the_subject() {
    let erase = |table: &str| {
        format!(
            "import {{ eq }} from 'drizzle-orm';\nimport {{ authUsers, db, users }} from './tables';\nexport async function handleErasure(id: string) {{ await db.delete({table}).where(eq({table}.id, id)); }}"
        )
    };
    let tables = "export const authUsers = pgSchema('auth').table('users', { id: text('id') });\nexport const users = pgTable('users', { id: text('id'), email: text('email') });";
    assert_eq!(
        drizzle_check(tables, &erase("authUsers"))["value"],
        "violated"
    );
    let tables = "export const authUsers = 1;\nexport const users = pgTable('users', { id: text('id'), email: text('email') });";
    assert_eq!(drizzle_check(tables, &erase("users"))["value"], "satisfied");
}

#[test]
fn an_imported_cached_prisma_client_reaches_the_subject_deletion() {
    for operator in ["??", "||"] {
        let client = format!(
            "import {{ PrismaClient }} from '@prisma/client';\nconst cache = globalThis as unknown as {{ prisma?: PrismaClient }};\nexport const prisma = cache.prisma {operator} new PrismaClient();"
        );
        assert_eq!(
            datastore_check(DELETES_BY_ID, "db.ts", &client, &[])["value"],
            "satisfied"
        );
    }
}

#[test]
fn a_verified_delete_still_names_an_unresolved_operation_in_coverage() {
    let row = datastore_check(
        DELETES_BY_ID,
        "other.ts",
        "export function purge(client: any) { client.user.delete({ where: { id: 1 } }); }",
        &[],
    );
    assert_eq!(row["value"], "satisfied");
    assert!(
        row["coverage"]["statement"]
            .as_str()
            .unwrap()
            .contains("unresolved ORM")
    );
}

#[test]
fn a_stored_run_from_before_gap_tracking_is_not_evaluated_until_reanalysis() {
    let (_platform, repository, folder) = shop(USER, "export function handleErasure() {}");
    // Previous builds wrote the same run schema but could silently omit a delete.
    let db = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
    db.execute(
        "UPDATE analysis_run SET analyser_fingerprint = ?1",
        ["appintel-extractor-ts/0.1.24/old-inputs"],
    )
    .unwrap();
    db.execute("UPDATE run_input SET input_version = '0.1.24/old-inputs' WHERE kind = 'extractor' AND input_key = 'appintel-extractor-ts'", []).unwrap();
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    let (status, _, stderr) = run(&folder, &["export"]);
    assert_eq!(status, ExitCode::FAILURE);
    assert!(stderr.contains("analyze --deterministic-only"), "{stderr}");
    let (status, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert_eq!(value(&folder, DATASTORES), "violated");
}

/// A read or a create deletes nothing, whatever its client or model.
#[test]
fn an_unresolved_read_or_create_does_not_block_a_negative_erasure_finding() {
    let check = datastore_check(
        "import { prisma } from './db'; export function handleErasure(db: any) { db.user.findMany(); db.user.create({}); prisma.notAModel.findMany(); }",
        "unused.ts",
        "",
        &[],
    );
    assert_eq!(check["value"], "violated", "{check:#}");
}

#[test]
fn an_unresolved_delete_without_a_declared_identifier_asks_for_it() {
    let (_p, repository, folder) = shop(
        USER,
        "export function handleErasure(db: any, id: number) { db.user.delete({ where: { id } }); }",
    );
    declare_and_approve(&folder, repository.path(), TRIGGER);
    assert_eq!(value(&folder, DATASTORES), "unknown");
    assert_eq!(
        asked(&folder, "gdpr:subject_identifier"),
        ["data_container:prisma/User"]
    );
}

/// An unresolved operation is a gap of its own: the statement blames
/// extraction only when a file was not read.
#[test]
fn an_unresolved_operation_is_not_called_incomplete_extraction() {
    let delete = "export const purge = (db: any) => db.user.delete({ where: { id: 1 } });";
    let row = |exclude: &[&str]| {
        let check = datastore_check(
            "export function handleErasure() {}",
            "s.ts",
            delete,
            exclude,
        );
        assert_eq!(check["value"], "needs review");
        check["coverage"]["statement"].as_str().unwrap().to_owned()
    };
    let complete = row(&[]);
    assert!(!complete.contains("incomplete extraction"), "{complete}");
    assert!(
        complete.contains("some operations are unresolved"),
        "{complete}"
    );
    let partial = row(&["--exclude", "^sender\\.ts$"]);
    assert!(partial.contains("incomplete extraction"), "{partial}");
}

#[test]
fn a_file_excluded_by_trusted_scope_prevents_a_negative_erasure_finding() {
    for (path, contents) in [
        ("old/cleanup.ts", "export const clean = true;"),
        ("old/schema.prisma", ""),
    ] {
        let check = datastore_check(
            "export function handleErasure() {}",
            path,
            contents,
            &["--exclude", "^old/"],
        );
        assert_gap(check, path);
    }
}

/// `deleteMany` is MongoDB's name too: without a Prisma model it is none of
/// Prisma's.
#[test]
fn a_prisma_method_name_without_prisma_models_does_not_block_a_finding() {
    let check = drizzle_check(
        "export const users = pgTable('users', { id: text('id'), email: text('email') });",
        "export function handleErasure(collection: any) { collection.deleteMany({}); }",
    );
    assert_eq!(check["value"], "violated", "{check:#}");
}

#[test]
fn a_file_the_extractor_excludes_prevents_a_negative_erasure_finding() {
    let check = datastore_check(
        "export function handleErasure() {}",
        "pages/api/delete.ts",
        "import { prisma } from '../../db'; export default (id: number) => prisma.user.delete({ where: { id } });",
        &[],
    );
    assert_gap(check, "pages/api/delete.ts");
}

#[test]
fn a_deletion_in_an_esm_or_commonjs_typescript_file_reaches_the_subject() {
    for (file, import) in [("purge.mts", "./purge.mjs"), ("purge.cts", "./purge.cjs")] {
        let check = datastore_check(
            &format!(
                "import {{ purge }} from '{import}'; export async function handleErasure(id: number) {{ await purge(id); }}"
            ),
            file,
            "import { prisma } from './db'; export async function purge(id: number) { await prisma.user.delete({ where: { id } }); }",
            &[],
        );
        assert_eq!(check["value"], "satisfied", "{file}: {check:#}");
    }
}

#[test]
fn a_parse_error_prevents_a_negative_erasure_finding() {
    let check = datastore_check(
        "export function handleErasure() {}",
        "broken.ts",
        "export const =",
        &[],
    );
    assert_gap(check, "not parsed");
}

#[test]
fn a_driver_query_leaves_datastore_erasure_open() {
    let check = datastore_check(
        "export function handleErasure() {}",
        "sql.ts",
        "import { Pool } from 'pg'; const pool = new Pool(); pool.query('delete from users');",
        &[],
    );
    assert_gap(check, "raw on unresolved");
}

#[test]
fn an_unidentified_drizzle_deletion_leaves_datastore_erasure_open() {
    let check = datastore_check(
        "export function handleErasure() {}",
        "delete.ts",
        "import { eq } from 'drizzle-orm'; export function purge(db: any, table: any) { db.delete(table); }",
        &[],
    );
    assert_gap(check, "unresolved");
}

#[test]
fn a_nested_prisma_delete_prevents_a_negative_erasure_finding() {
    let erase = |call: &str| {
        let (_platform, repository, folder) = shop(
            "model User {\n  id Int @id\n  email String\n  ownerId Int?\n  owner User? @relation(\"Members\", fields: [ownerId], references: [id])\n  members User[] @relation(\"Members\")\n}\n",
            &format!(
                "import {{ prisma }} from './db';\nexport async function handleErasure(email: string, id: number, tx: any) {{ const users = tx.user; await {call}; }}"
            ),
        );
        declare_and_approve(
            &folder,
            repository.path(),
            &format!("{TRIGGER}{IDENTIFIER}"),
        );
        check(&folder, DATASTORES)
    };
    for call in [
        "prisma.user.update({ where: { email }, data: { members: CHANGE } })",
        "prisma.user.upsert({ where: { email }, create: { email }, update: { members: CHANGE } })",
        "users.upsert({ where: { email }, create: { email }, update: { members: CHANGE } })",
    ] {
        let connect = erase(&call.replace("CHANGE", "{ connect: { id } }"));
        assert_eq!(connect["value"], "violated", "{call}");
        let delete = erase(&call.replace("CHANGE", "{ deleteMany: { id } }"));
        assert_gap(delete, "Unresolved operations");
    }
}

fn assert_gap(check: serde_json::Value, gap: &str) {
    assert_eq!(check["value"], "needs review");
    assert!(
        check["coverage"]["statement"]
            .as_str()
            .unwrap()
            .contains(gap),
        "{check:#}"
    );
}

#[test]
fn a_reachable_delete_on_an_unresolved_client_needs_review() {
    let check = datastore_check(
        DELETES_BY_ID,
        "db.ts",
        "export const prisma = makeClient();",
        &[],
    );
    assert_gap(check, "unresolved ORM");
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
    let requirement = (evaluated.official.requirements.iter())
        .find(|r| r.requirement == "gdpr-9")
        .unwrap();
    let check = (requirement.facets["technical"].children.iter())
        .find(|c| c.label == DATASTORES)
        .unwrap();
    check.value.clone()
}

/// Data from before each run's own index was kept (#169) decides nothing: a
/// store an older version wrote refuses to evaluate its latest run and says to
/// analyse again, and analysing again decides requirement 9's reach.
#[test]
fn a_run_resting_on_a_legacy_index_is_not_evaluated_until_analysed_again() {
    let (_p, repository, folder) = shop(USER, DELETES_BY_ID);
    declare_and_approve(
        &folder,
        repository.path(),
        &format!("{TRIGGER}{IDENTIFIER}"),
    );
    assert_eq!(
        datastore_reach_of(&folder, &latest_run(&folder)),
        "satisfied"
    );

    // The store as version 15 held it, every index row legacy. The results kept
    // above are dropped, so the last check reads the index written again, and
    // the run is dated ahead, as by a wrong clock.
    rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3"))
        .unwrap()
        .execute_batch(
            "ALTER TABLE index_entry ADD COLUMN legacy INTEGER NOT NULL DEFAULT 1;
            UPDATE analysis_run SET started_at = '2999-01-01T00:00:00Z';
            DELETE FROM requirement_result;
            DELETE FROM evaluation_basis;
            PRAGMA user_version = 15;",
        )
        .unwrap();
    let analyse_again = "run `appintel analyze --deterministic-only` again";
    let out = tempfile::tempdir().unwrap();
    let report = out.path().join("report.html");
    for command in [
        &["report", report.to_str().unwrap()][..],
        &["export"],
        &["questions"],
    ] {
        let (status, _, stderr) = run(&folder, command);
        assert_eq!(status, ExitCode::FAILURE, "{command:?}");
        assert!(stderr.contains(analyse_again), "{command:?}: {stderr}");
    }
    let (status, stdout, stderr) = run(&folder, &["context", "status"]);
    assert_eq!(status, ExitCode::SUCCESS, "{stderr}");
    assert!(stdout.contains("Not evaluated: "), "{stdout}");
    assert!(stdout.contains(analyse_again), "{stdout}");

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
