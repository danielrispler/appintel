//! Requirement 3, storage limitation (#157): the technical row's retention
//! mechanism per datastore holding personal data and the documentation row's
//! declared period, seen through `export` (`gdpr-pack.md` section 4.2).

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{declare, version};
use crate::decisions_tests::{record, record_hash};

const MANIFEST: &str =
    r#"{"name":"app","dependencies":{"@prisma/client":"*","node-cron":"*","ioredis":"*"}}"#;
const DB: &str =
    "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n";

fn schema(fields: &str) -> String {
    format!(
        "datasource db {{\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}}\nmodel Note {{\n  id Int @id\n{fields}}}\n"
    )
}

/// A repository with one Prisma datastore whose model has an `email` field,
/// and the given extra files.
fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
    repository_with_fields("  email String\n", files)
}

fn repository_with_fields(fields: &str, files: &[(&str, &str)]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    source(root.path(), "package.json", MANIFEST);
    source(root.path(), "prisma/schema.prisma", &schema(fields));
    source(root.path(), "lib/db.ts", DB);
    for (path, text) in files {
        source(root.path(), path, text);
    }
    root
}

fn folder(repository: &tempfile::TempDir) -> (tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    (platform, folder)
}

fn export(folder: &DataFolder) -> serde_json::Value {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    serde_json::from_str(&json).unwrap()
}

/// Requirement 3's facet object.
fn facet(document: &serde_json::Value, name: &str) -> serde_json::Value {
    document["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["requirement"] == "gdpr-3")
        .expect("requirement 3 is evaluated")["facets"][name]
        .clone()
}

fn technical(folder: &DataFolder) -> serde_json::Value {
    facet(&export(folder), "technical")
}

fn statement(value: &serde_json::Value) -> &str {
    value["coverage"]["statement"].as_str().unwrap()
}

/// The child of a facet whose label mentions `key`.
fn child<'a>(facet: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    facet["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"].as_str().is_some_and(|l| l.contains(key)))
        .unwrap_or_else(|| panic!("no child {key} in {facet:#}"))
}

fn asks(document: &serde_json::Value, claim_type: &str) -> bool {
    document["evaluation"]["questions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|q| q["claim_type"] == claim_type)
}

const CRON: &str = "import cron from \"node-cron\";\nimport { prisma } from \"./db\";\n";

#[test]
fn a_schedule_whose_handler_deletes_on_a_model_is_a_mechanism() {
    let repository = repository(&[(
        "lib/jobs.ts",
        &format!(
            "{CRON}cron.schedule(\"0 3 * * *\", async () => {{\n  await prisma.note.deleteMany({{ where: {{ id: {{ lt: 5 }} }} }});\n}});\n"
        ),
    )]);
    let (_platform, folder) = folder(&repository);
    let technical = technical(&folder);
    assert_eq!(technical["value"], "satisfied", "{technical:#}");
    let text = statement(&technical);
    assert!(text.contains("datastores found: 1 items"), "{text}");
    let item = child(&technical, "datastore:");
    assert!(
        statement(item).contains("`0 3 * * *`") && statement(item).contains("delete on Note"),
        "{item:#}"
    );
}

#[test]
fn a_schedule_reaching_a_delete_through_a_called_function_counts() {
    let repository = repository(&[
        (
            "lib/purge.ts",
            "import { prisma } from \"./db\";\nexport async function removeOld() {\n  await prisma.note.deleteMany();\n}\n",
        ),
        (
            "lib/jobs.ts",
            &format!(
                "{CRON}import {{ removeOld }} from \"./purge\";\nasync function purge() {{\n  await removeOld();\n}}\ncron.schedule(\"0 3 * * *\", purge);\n"
            ),
        ),
    ]);
    let (_platform, folder) = folder(&repository);
    let technical = technical(&folder);
    assert_eq!(technical["value"], "satisfied", "{technical:#}");
}

#[test]
fn a_schedule_whose_handler_reaches_no_delete_does_not_count() {
    let repository = repository(&[(
        "lib/jobs.ts",
        &format!(
            "{CRON}cron.schedule(\"0 3 * * *\", async () => {{\n  await prisma.note.findMany();\n  await prisma.note.update({{ where: {{ id: 1 }}, data: {{}} }});\n}});\n"
        ),
    )]);
    let (_platform, folder) = folder(&repository);
    let document = export(&folder);
    let technical = facet(&document, "technical");
    assert_eq!(technical["value"], "needs review", "{technical:#}");
    assert!(
        statement(&technical).contains(
            "not counted (no delete on a model with personal data reached): schedule `0 3 * * *`"
        ),
        "{technical:#}"
    );
    assert!(asks(&document, "retention_mechanism"));
}

#[test]
fn a_vercel_cron_counts_through_the_route_handler_it_requests() {
    let delete = "import { prisma } from \"@/lib/db\";\nexport async function GET() {\n  await prisma.note.deleteMany();\n  return Response.json({});\n}\n";
    let read = "import { prisma } from \"@/lib/db\";\nexport async function GET() {\n  await prisma.note.findMany();\n  return Response.json({});\n}\n";
    let crons =
        |path: &str| format!("{{\"crons\":[{{\"path\":\"{path}\",\"schedule\":\"0 0 * * *\"}}]}}");
    let with_delete = repository(&[
        ("vercel.json", &crons("/api/cron/purge")),
        ("app/api/cron/purge/route.ts", delete),
    ]);
    let (_platform, deleting) = folder(&with_delete);
    let technical = technical(&deleting);
    assert_eq!(technical["value"], "satisfied", "{technical:#}");
    assert!(
        statement(child(&technical, "datastore:")).contains("running /api/cron/purge"),
        "{technical:#}"
    );

    let reading = repository(&[
        ("vercel.json", &crons("/api/cron/purge")),
        ("app/api/cron/purge/route.ts", read),
    ]);
    let (_platform, reading) = folder(&reading);
    assert_eq!(technical_value(&reading), "needs review");

    // A cron whose path serves no route handler found does not count.
    let missing = repository(&[
        ("vercel.json", &crons("/api/cron/other")),
        ("app/api/cron/purge/route.ts", delete),
    ]);
    let (_platform, missing) = folder(&missing);
    assert_eq!(technical_value(&missing), "needs review");
}

fn technical_value(folder: &DataFolder) -> String {
    technical(folder)["value"].as_str().unwrap().to_owned()
}

#[test]
fn no_mechanism_found_is_needs_review_with_a_question_never_violated() {
    let repository = repository(&[]);
    let (_platform, folder) = folder(&repository);
    let document = export(&folder);
    let technical = facet(&document, "technical");
    assert_eq!(technical["value"], "needs review", "{technical:#}");
    assert!(
        statement(child(&technical, "datastore:")).contains("none found in the code; question:"),
        "{technical:#}"
    );
    assert!(asks(&document, "retention_mechanism"));
}

#[test]
fn a_redis_expiry_is_a_mechanism_for_a_key_value_datastore() {
    let compose = "services:\n  cache:\n    image: redis:7\n";
    let with = |set: &str| {
        repository(&[
            ("docker-compose.yml", compose),
            (
                "lib/cache.ts",
                &format!(
                    "import Redis from \"ioredis\";\nconst redis = new Redis();\nexport async function put() {{\n  {set}\n}}\n"
                ),
            ),
        ])
    };
    let expiring = with("await redis.set(\"k\", \"v\", \"EX\", 3600);");
    let (_platform, folder_with) = folder(&expiring);
    let technical = technical(&folder_with);
    let cache = child(&technical, "cache");
    assert_eq!(cache["value"], "satisfied", "{technical:#}");
    assert!(
        statement(cache).contains("ioredis set with expiry 3600s at function:lib/cache.ts#put"),
        "{cache:#}"
    );
    // The expiry belongs to the key-value datastore, not the database.
    assert_eq!(
        child(&technical, "DATABASE_URL")["value"],
        "needs review",
        "{technical:#}"
    );

    let plain = with("await redis.set(\"k\", \"v\");");
    let (_platform, folder_plain) = folder(&plain);
    let technical = self::technical(&folder_plain);
    assert_eq!(
        child(&technical, "cache")["value"],
        "needs review",
        "{technical:#}"
    );
}

#[test]
fn a_datastore_not_known_to_hold_personal_data_leaves_the_row_unknown() {
    let repository = repository_with_fields("  title String\n", &[]);
    let (_platform, folder) = folder(&repository);
    let technical = technical(&folder);
    assert_eq!(technical["value"], "unknown", "{technical:#}");
}

#[test]
fn a_datastore_verified_to_hold_no_personal_data_makes_both_rows_not_applicable() {
    let repository = repository_with_fields("  title String\n", &[]);
    let (_platform, folder) = folder(&repository);
    let datastore = export(&folder)["run"]["entities"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, kind)| *kind == "datastore")
        .map(|(key, _)| key.clone())
        .unwrap();
    record(
        &folder,
        "store.yaml",
        &format!(
            "kind: manual_verification\nclaim_type: personal_data_signal\nsubject: \"{datastore}\"\n\
             established: holds no personal data\nmethod: read the schema\n\
             by: Dana Reviewer\ndate: 2026-12-11\n\
             rationale: The model keeps titles of public pages only.\nevidence: [prisma/schema.prisma]\n"
        ),
    );
    let hash = record_hash(&folder, "store.yaml");
    std::fs::write(
        folder.path().unwrap().join("config.toml"),
        format!(
            "[repositories.\"{}\"]\napproved_decision_hashes = [\"{hash}\"]\n",
            repository.path().canonicalize().unwrap().display()
        ),
    )
    .unwrap();
    let document = export(&folder);
    for name in ["technical", "documentation"] {
        let facet = facet(&document, name);
        assert_eq!(facet["value"], "not applicable", "{name}: {facet:#}");
    }
}

#[test]
fn without_a_datastore_found_both_rows_need_review() {
    let repository = tempfile::tempdir().unwrap();
    source(repository.path(), "index.ts", "export {};\n");
    let (_platform, folder) = folder(&repository);
    let document = export(&folder);
    for name in ["technical", "documentation"] {
        let facet = facet(&document, name);
        assert_eq!(facet["value"], "needs review", "{name}: {facet:#}");
        assert!(statement(&facet).contains("0 items"), "{facet:#}");
    }
}

/// Approve the declarations as the user would, in trusted configuration.
fn approve_declarations(folder: &DataFolder, repository: &tempfile::TempDir, declarations: &str) {
    declare(folder, declarations);
    let hash = version(folder);
    crate::context_tests::approve(folder, repository.path(), &hash);
    let (code, _, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
}

#[test]
fn the_documentation_row_is_unknown_with_a_question_until_a_period_is_declared() {
    let repository = repository(&[]);
    let (_platform, folder) = folder(&repository);
    let document = export(&folder);
    let documentation = facet(&document, "documentation");
    assert_eq!(documentation["value"], "unknown", "{documentation:#}");
    assert!(
        statement(child(&documentation, "datastore:"))
            .contains("no retention period declared; question:"),
        "{documentation:#}"
    );
    assert!(asks(&document, "gdpr:retention_period"));
}

#[test]
fn a_period_declared_for_the_datastore_satisfies_the_documentation_row() {
    let repository = repository(&[]);
    let (_platform, folder) = folder(&repository);
    let name = export(&folder)["run"]["entities"]
        .as_object()
        .unwrap()
        .keys()
        .find(|key| key.starts_with("datastore:"))
        .unwrap()
        .clone();
    approve_declarations(
        &folder,
        &repository,
        &format!("retention:\n  - datastore: \"{name}\"\n    period: P1Y\n"),
    );
    let documentation = facet(&export(&folder), "documentation");
    assert_eq!(documentation["value"], "satisfied", "{documentation:#}");
    assert!(
        statement(child(&documentation, "datastore:")).contains("retention period declared: P1Y"),
        "{documentation:#}"
    );
}

#[test]
fn a_period_declared_for_a_category_the_datastore_holds_satisfies_it() {
    let repository = repository(&[]);
    let (_platform, folder) = folder(&repository);
    // The email field signals user.contact.email; its parent category counts.
    approve_declarations(
        &folder,
        &repository,
        "retention:\n  - category: user.contact\n    period: P2Y\n",
    );
    let documentation = facet(&export(&folder), "documentation");
    assert_eq!(documentation["value"], "satisfied", "{documentation:#}");
    assert!(
        statement(child(&documentation, "datastore:"))
            .contains("retention period declared: P2Y for category user.contact"),
        "{documentation:#}"
    );

    // A category the datastore does not hold does not.
    approve_declarations(
        &folder,
        &repository,
        "retention:\n  - category: user.financial\n    period: P2Y\n",
    );
    let documentation = facet(&export(&folder), "documentation");
    assert_eq!(documentation["value"], "unknown", "{documentation:#}");
}

/// A repository whose schema also has a `Topic` model without a personal
/// field, with a cron deleting from each model as asked.
fn two_models(topic_cron: bool, note_cron: bool) -> tempfile::TempDir {
    let root = repository(&[]);
    source(
        root.path(),
        "prisma/schema.prisma",
        &format!(
            "{}model Topic {{\n  id Int @id\n  label String\n}}\n",
            schema("  email String\n")
        ),
    );
    let job = |model: &str, hour: u8| {
        format!(
            "cron.schedule(\"0 {hour} * * *\", async () => {{\n  await prisma.{model}.deleteMany();\n}});\n"
        )
    };
    let mut jobs = CRON.to_owned();
    if topic_cron {
        jobs.push_str(&job("topic", 3));
    }
    if note_cron {
        jobs.push_str(&job("note", 4));
    }
    source(root.path(), "lib/jobs.ts", &jobs);
    root
}

#[test]
fn a_schedule_deleting_a_model_without_personal_data_does_not_count() {
    let repository = two_models(true, false);
    let (_platform, folder) = folder(&repository);
    let document = export(&folder);
    let technical = facet(&document, "technical");
    assert_eq!(technical["value"], "needs review", "{technical:#}");
    assert!(
        statement(&technical).contains("(no personal data in Topic)"),
        "{technical:#}"
    );
    assert!(asks(&document, "retention_mechanism"));
}

#[test]
fn a_schedule_deleting_a_model_with_an_email_field_counts_beside_one_that_does_not() {
    let repository = two_models(true, true);
    let (_platform, folder) = folder(&repository);
    let technical = technical(&folder);
    assert_eq!(technical["value"], "satisfied", "{technical:#}");
    let text = statement(&technical);
    assert!(
        text.contains("(no personal data in Topic)")
            && statement(child(&technical, "datastore:")).contains("reaches a delete on Note"),
        "{technical:#}"
    );
}
