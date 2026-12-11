//! The skeleton and grouped acceptance (#160): what `analyze` proposes,
//! with its evidence, and `context accept <group>`.

use super::*;
use crate::cli_tests::run;
use crate::context_tests::{IMPACT, declarations_path, section};
use crate::recipient_tests::repository;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

const MANIFEST: &str =
    r#"{"dependencies":{"@prisma/client":"*","cloudstore-sdk":"*","mailer-sdk":"*"}}"#;

const SCHEMA: &str = "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\n\
    model User {\n  id Int @id\n  email String\n}\n\
    model Post {\n  id Int @id\n  title String\n}\n";

/// A route deleting users, one deleting posts, and a mailer call.
const ROUTE: &str = "import { PrismaClient } from '@prisma/client';\n\
    import Mailer from 'mailer-sdk';\n\
    const prisma = new PrismaClient();\n\
    const mailer = new Mailer('key');\n\
    export async function DELETE(req: Request) {\n\
    \x20 const body = await req.json();\n\
    \x20 mailer.messages.create(body.email);\n\
    \x20 return prisma.user.delete({ where: { id: body.id } });\n}\n";

const OTHER_ROUTE: &str = "import { PrismaClient } from '@prisma/client';\n\
    const prisma = new PrismaClient();\n\
    export async function DELETE(req: Request) {\n\
    \x20 return prisma.post.delete({ where: { id: (await req.json()).id } });\n}\n";

/// An analysed repository with a user model, a mailer and two delete routes.
fn analysed() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    DataFolder,
    Map<String, Value>,
) {
    let (platform, repository, folder) = repository(&[
        ("package.json", MANIFEST),
        ("prisma/schema.prisma", SCHEMA),
        ("app/api/users/route.ts", ROUTE),
        ("app/api/posts/route.ts", OTHER_ROUTE),
    ]);
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let proposals = proposals(&folder);
    (platform, repository, folder, proposals)
}

/// The proposals file as groups.
fn proposals(folder: &DataFolder) -> Map<String, Value> {
    let path = declarations_path(folder).with_file_name("context.proposed.yaml");
    let text = std::fs::read_to_string(&path).unwrap();
    match crate::context::yaml_document(&text).unwrap() {
        Value::Object(groups) => groups,
        other => panic!("{other}"),
    }
}

/// The items proposed in `group`.
fn items<'a>(proposals: &'a Map<String, Value>, group: &str) -> Vec<&'a Value> {
    (proposals.get(group).and_then(Value::as_array))
        .unwrap_or_else(|| panic!("no proposals for {group}: {proposals:?}"))
        .iter()
        .map(|entry| &entry["proposed"])
        .collect()
}

/// The official results as `export` prints them.
fn official(folder: &DataFolder) -> Value {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    serde_json::from_str(&json).unwrap()
}

#[test]
fn the_skeleton_lists_each_group_with_evidence() {
    let (_platform, _repository, _folder, proposals) = analysed();
    for (group, count) in [
        ("datastores", 1),
        ("endpoints", 2),
        ("recipients", 1),
        ("processing_activities", 1),
        ("erasure_triggers", 1),
        ("subject_identifiers", 1),
    ] {
        let entries = proposals[group].as_array().unwrap();
        assert_eq!(entries.len(), count, "{group}: {proposals:?}");
        if group != "processing_activities" {
            for entry in entries {
                let evidence = entry["evidence"].as_array().unwrap();
                assert!(!evidence.is_empty(), "{group} has no evidence: {entry}");
                assert!(
                    evidence
                        .iter()
                        .all(|e| e["origin"].is_string() && e["locator"].is_object()),
                    "{entry}"
                );
            }
        }
    }
    // The default activity lists every recipient with its role empty.
    let [activity] = items(&proposals, "processing_activities")[..] else {
        panic!("one activity");
    };
    assert_eq!(activity["name"], "default");
    assert_eq!(
        activity["recipients"],
        json!([{ "recipient": "Mailer Inc.", "role": null }])
    );
    assert!(
        !proposals["processing_activities"][0]["evidence"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // The erasure trigger candidate is the route deleting a model with a
    // personal-data signal, not the one deleting posts; the identifier is
    // the user's id.
    assert_eq!(
        items(&proposals, "erasure_triggers"),
        [&json!({ "trigger": "function:app/api/users/route.ts#DELETE" })]
    );
    let identifier = items(&proposals, "subject_identifiers")[0]["field"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        identifier.contains("User") && identifier.ends_with(".id"),
        "{identifier}"
    );
    assert_eq!(
        items(&proposals, "recipients"),
        [&json!({ "organisation": "Mailer Inc." })]
    );
}

#[test]
fn accepting_a_group_changes_the_impact_section_and_not_the_official_results() {
    let (platform, _repository, folder, _) = analysed();
    let out = platform.path().join("report.md");
    let (before, _) = crate::report_tests::report(&folder, &out);
    assert!(
        section(&before, IMPACT).contains("No proposed context changes."),
        "{before}"
    );
    let results = official(&folder);

    for group in ["recipients", "processing_activities", "erasure_triggers"] {
        let (code, stdout, stderr) = run(&folder, &["context", "accept", group]);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
        assert!(
            stdout.contains(&format!("Accepted 1 of 1 proposed {group}")),
            "{stdout}"
        );
    }

    // Proposals counted for nothing; so does an unapproved acceptance.
    assert_eq!(official(&folder), results);
    let (after, _) = crate::report_tests::report(&folder, &out);
    let impact = section(&after, IMPACT);
    assert!(impact.contains("is not approved"), "{impact}");
    assert!(!impact.contains("No proposed context changes."), "{impact}");
    let declarations = std::fs::read_to_string(declarations_path(&folder)).unwrap();
    for text in ["Mailer Inc.", "processing_activities", "erasure_triggers"] {
        assert!(declarations.contains(text), "{declarations}");
    }
    // The status line shows the version that would be approved.
    let (code, stdout, _) = run(&folder, &["context", "status"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(stdout.contains("Current version:"), "{stdout}");
}

#[test]
fn proposals_never_enter_a_basis() {
    let (_platform, _repository, folder, proposals) = analysed();
    assert!(!proposals.is_empty());
    // The status line counts them, and no declaration came of them.
    let (_, stdout, _) = run(&folder, &["context", "status"]);
    assert!(stdout.contains("proposals."), "{stdout}");
    assert!(!declarations_path(&folder).exists());
    let exported = official(&folder);
    assert!(
        exported["evaluation"]["declarations"]
            .as_array()
            .is_none_or(Vec::is_empty),
        "{exported}"
    );
}

#[test]
fn a_rerun_keeps_the_users_edits_to_the_declarations_file() {
    let (_platform, _repository, folder, _) = analysed();
    let path = declarations_path(&folder);
    let edited = "# My notes, kept.\nscope:\n  applies: true\n\
        erasure_triggers:\n  # the one I use\n  - trigger: function:app/api/users/route.ts#DELETE\n    note: my edit\n";
    std::fs::write(&path, edited).unwrap();
    // Accepting a group into a group the file already has keeps its text.
    let (code, _, stderr) = run(&folder, &["context", "accept", "recipients"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let accepted = std::fs::read_to_string(&path).unwrap();
    assert!(accepted.starts_with(edited), "{accepted}");

    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), accepted);
    // What the file declares is not proposed again.
    let proposals = proposals(&folder);
    assert!(!proposals.contains_key("recipients"), "{proposals:?}");
    assert!(proposals.contains_key("datastores"), "{proposals:?}");
}

#[test]
fn accept_extends_a_group_the_file_already_writes_without_losing_its_comments() {
    let (_platform, _repository, folder, _) = analysed();
    let path = declarations_path(&folder);
    let edited = "scope:\n  applies: true\n\
        recipients:\n  # mine\n  - organisation: Example Pay\n\
        retention:\n  - datastore: shop\n    period: P1Y\n";
    std::fs::write(&path, edited).unwrap();
    let (code, _, stderr) = run(&folder, &["context", "accept", "recipients"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with(
            "scope:\n  applies: true\nrecipients:\n  # mine\n  - organisation: Example Pay\n  - organisation: \"Mailer Inc.\"\nretention:"
        ),
        "{text}"
    );
    // Accepting again adds nothing.
    let (code, stdout, _) = run(&folder, &["context", "accept", "recipients"]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(stdout.contains("Accepted 0 of 1"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// The item hashes of the current declarations file.
fn item_hashes(folder: &DataFolder) -> BTreeSet<String> {
    let config = folder.configuration().unwrap();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let key = repository::key(folder.repository()).unwrap();
    let context = Context::load(folder, &config.trusted, &mut store, &key).unwrap();
    (context.proposed().items.into_iter())
        .map(|item| item.hash)
        .collect()
}

#[test]
fn accepting_system_or_scope_appends_yaml_and_keeps_comments_and_item_hashes() {
    let (_platform, _repository, folder, _) = analysed();
    let path = declarations_path(&folder);
    let original =
        "# Shop declarations\nretention:\n  # a year\n  - datastore: shop\n    period: P1Y\n";
    std::fs::write(&path, original).unwrap();
    let proposals = path.with_file_name("context.proposed.yaml");
    let mut text = std::fs::read_to_string(&proposals).unwrap();
    text.push_str(
        "system:\n  - proposed:\n      name: Shop\n    evidence: []\n\
         scope:\n  - proposed:\n      applies: true\n    evidence: []\n",
    );
    std::fs::write(&proposals, text).unwrap();
    let before = item_hashes(&folder);

    for group in ["system", "scope"] {
        let (code, _, stderr) = run(&folder, &["context", "accept", group]);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    }
    let accepted = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        accepted,
        format!("{original}system:\n  name: \"Shop\"\nscope:\n  applies: true\n")
    );
    let after = item_hashes(&folder);
    assert!(after.is_superset(&before), "{before:?} {after:?}");
    assert_eq!(after.len(), before.len() + 2);
}

#[test]
fn accept_refuses_a_group_written_in_a_layout_it_cannot_extend_and_leaves_the_file() {
    let (_platform, _repository, folder, _) = analysed();
    let path = declarations_path(&folder);
    let original = "# mine\nrecipients: [{organisation: Example Pay}]\n";
    std::fs::write(&path, original).unwrap();
    let (code, _, stderr) = run(&folder, &["context", "accept", "recipients"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        stderr.contains("recipients") && stderr.contains("by hand"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn accepting_a_group_with_no_proposals_is_an_error() {
    let (_platform, _repository, folder, _) = analysed();
    let (code, stdout, stderr) = run(&folder, &["context", "accept", "scope"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("no proposals for group scope"), "{stderr}");
}

#[test]
fn an_approved_activity_and_trigger_become_declaration_claims() {
    let (_platform, repository, folder, _) = analysed();
    let path = declarations_path(&folder);
    std::fs::write(
        &path,
        "processing_activities:\n  - name: Order mail\n    recipients:\n      - recipient: Mailer Inc.\n        role: processor\n\
         erasure_triggers:\n  - trigger: function:app/api/users/route.ts#DELETE\n",
    )
    .unwrap();
    let hash = crate::context_tests::version(&folder);
    crate::context_tests::approve(&folder, repository.path(), &hash);
    let exported = official(&folder);
    let claims = exported["evaluation"]["declarations"].to_string();
    for text in [
        "gdpr:erasure_trigger",
        "function:app/api/users/route.ts#DELETE",
        "gdpr:recipient_role",
        "third_party:mailer=processor",
        "gdpr:processing_activity:",
    ] {
        assert!(claims.contains(text), "{text} not in {claims}");
    }
    // A bad role is refused by the schema.
    std::fs::write(
        &path,
        "processing_activities:\n  - name: x\n    recipients:\n      - recipient: y\n        role: boss\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&folder, &["context", "status"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("declarations file"), "{stderr}");
}
