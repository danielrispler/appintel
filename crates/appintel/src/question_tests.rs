//! The questions command (#162): ordering, typed answers as stubs in the
//! proposals file, and the path from an answer to official results
//! (`business-context.md` sections 4 and 5).

use super::*;
use crate::analysis::tests::source;
use crate::cli_tests::run;
use crate::context_tests::{approve, version};

const CANARY: &str = concat!("sk_", "live_51CanaryQuestionAbc123XyZ9");

/// A repository with one Prisma datastore, analysed.
fn fixture() -> (tempfile::TempDir, tempfile::TempDir, DataFolder) {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(
        repository.path(),
        "package.json",
        r#"{"name":"app","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        repository.path(),
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel Note {\n  id Int @id\n  email String\n}\n",
    );
    source(
        repository.path(),
        "lib/db.ts",
        "import { PrismaClient } from \"@prisma/client\";\nexport const prisma = new PrismaClient();\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    analyse(&folder);
    (platform, repository, folder)
}

fn analyse(folder: &DataFolder) {
    let (code, _, stderr) = run(folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
}

fn list(folder: &DataFolder, args: &[&str]) -> String {
    let mut all = vec!["questions"];
    all.extend(args);
    let (code, stdout, stderr) = run(folder, &all);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    stdout
}

/// The id of the first listed question about `claim_type`.
fn id_of(listing: &str, claim_type: &str) -> String {
    let prefix = format!("question:{claim_type}/");
    listing
        .lines()
        .filter_map(|line| line.split_once(". ").map(|(_, rest)| rest))
        .find(|rest| rest.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no {claim_type} question in {listing}"))
        .to_owned()
}

/// The lines of the listing from the question `id` to the next one.
fn entry<'a>(listing: &'a str, id: &str) -> &'a str {
    let start = listing
        .find(id)
        .unwrap_or_else(|| panic!("no {id} in {listing}"));
    let rest = &listing[start..];
    let end = rest
        .lines()
        .skip(1)
        .scan(rest.lines().next().unwrap().len() + 1, |at, line| {
            let here = *at;
            *at += line.len() + 1;
            Some((here, line))
        })
        .find(|(_, line)| !line.starts_with("   "))
        .map_or(rest.len(), |(at, _)| at);
    &rest[..end]
}

fn requirements(folder: &DataFolder) -> serde_json::Value {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    document["evaluation"]["requirements"].clone()
}

fn answer(folder: &DataFolder, id: &str, value: &str) -> (ExitCode, String, String) {
    run(folder, &["questions", "answer", id, value])
}

#[test]
fn an_answer_is_a_stub_that_closes_the_question_only_after_accept_and_approval() {
    let (platform, repository, folder) = fixture();
    let _ = &platform;
    let listing = list(&folder, &[]);
    let id = id_of(&listing, "gdpr:scope");
    assert!(entry(&listing, &id).contains("status: open"), "{listing}");
    let official = requirements(&folder);

    // Answering writes a stub into the proposals file and nothing else.
    let (code, stdout, stderr) = answer(&folder, &id, "yes:counsel memo 2026-12");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(stdout.contains("context accept scope"), "{stdout}");
    let proposals =
        crate::context_tests::declarations_path(&folder).with_file_name("context.proposed.yaml");
    let text = std::fs::read_to_string(&proposals).unwrap();
    assert!(
        text.contains("counsel memo 2026-12") && text.contains(&id),
        "{text}"
    );
    assert!(!crate::context_tests::declarations_path(&folder).exists());
    let listing = list(&folder, &[]);
    assert!(
        entry(&listing, &id).contains("answered as a proposal"),
        "{listing}"
    );
    assert_eq!(requirements(&folder), official);

    // Accepting puts it in the declarations file: it would close, but
    // official results do not change.
    let (code, _, stderr) = run(&folder, &["context", "accept", "scope"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let listing = list(&folder, &[]);
    assert!(
        entry(&listing, &id).contains("closes once that version is approved"),
        "{listing}"
    );
    assert_eq!(requirements(&folder), official);

    // Approval closes it and changes the official results.
    approve(&folder, repository.path(), &version(&folder));
    let listing = list(&folder, &[]);
    assert!(!listing.contains(&id), "{listing}");
    assert_ne!(requirements(&folder), official);
}

#[test]
fn an_invalid_typed_value_is_refused_and_writes_nothing() {
    let (_platform, _repository, folder) = fixture();
    let listing = list(&folder, &[]);
    let retention = id_of(&listing, "gdpr:retention_period");
    let scope = id_of(&listing, "gdpr:scope");
    let proposals =
        crate::context_tests::declarations_path(&folder).with_file_name("context.proposed.yaml");
    let before = std::fs::read_to_string(&proposals).ok();

    for (id, value, why) in [
        (&retention, "thirty days", "ISO 8601 duration"),
        (&retention, "P", "ISO 8601 duration"),
        (&scope, "yes", "reference"),
        (&scope, "maybe:counsel", "yes:<reference>"),
        (&scope, "yes:", "reference"),
    ] {
        let (code, stdout, stderr) = answer(&folder, id, value);
        assert_eq!(code, ExitCode::FAILURE, "{value}: {stdout}");
        assert!(
            stderr.contains("is not a valid answer") && stderr.contains(why),
            "{stderr}"
        );
    }
    let (code, _, stderr) = answer(&folder, "question:gdpr:nothing/x@declarations", "yes:y");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("no open question"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&proposals).ok(), before);

    // A valid period is taken, and a second answer replaces the first.
    let (code, _, stderr) = answer(&folder, &retention, "P30D");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let (code, _, stderr) = answer(&folder, &retention, "P1Y");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let text = std::fs::read_to_string(&proposals).unwrap();
    assert!(text.contains("P1Y") && !text.contains("P30D"), "{text}");
}

#[test]
fn an_enum_answer_must_be_one_of_the_options_and_a_transfer_question_comes_first() {
    let (_platform, _repository, folder) = crate::transfer_tests::fixture("");
    analyse(&folder);
    let listing = list(&folder, &[]);
    let first = listing
        .lines()
        .skip_while(|line| !line.starts_with("1. "))
        .collect::<Vec<_>>();
    assert!(first[1].contains("risk: transfers"), "{listing}");

    let id = id_of(&listing, "gdpr:transfer_mechanism");
    let (code, _, stderr) = answer(&folder, &id, "art99");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("not one of art46_safeguard"), "{stderr}");
    let (code, _, stderr) = answer(&folder, &id, "art46_safeguard");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let (code, _, stderr) = run(&folder, &["context", "accept", "transfers"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
}

#[test]
fn ten_questions_are_listed_in_full_by_default_and_the_rest_by_id() {
    let (_platform, _repository, folder) = crate::transfer_tests::fixture("");
    analyse(&folder);
    let all = list(&folder, &["--top", "100"]);
    let total = all.lines().filter(|l| l.contains(". question:")).count();
    assert!(total > 1, "{all}");
    let one = list(&folder, &["--top", "1"]);
    assert_eq!(one.lines().filter(|l| l.contains(". question:")).count(), 1);
    assert!(
        one.contains(&format!("Further questions ({}):", total - 1)),
        "{one}"
    );
    assert_eq!(
        one.lines().filter(|l| l.starts_with("- question:")).count(),
        total - 1
    );
}

#[test]
fn the_report_shows_the_top_questions() {
    let (platform, _repository, folder) = fixture();
    let out = platform.path().join("report.md");
    let (code, _, stderr) = run(&folder, &["report", out.to_str().unwrap()]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let report = std::fs::read_to_string(&out).unwrap();
    let section = report.split("## Top questions").nth(1).expect("a section");
    assert!(
        section.contains("gdpr\\:scope") && section.contains("Answer with yes"),
        "{report}"
    );
    assert!(report.find("## Top questions") < report.find("## Impact of proposed context changes"));
}

#[test]
fn a_canary_in_an_answer_reaches_no_store_export_or_report() {
    let (platform, repository, folder) = fixture();
    let listing = list(&folder, &[]);
    let scope = id_of(&listing, "gdpr:scope");
    let retention = id_of(&listing, "gdpr:retention_period");

    // A refused value is not echoed either.
    let (code, stdout, stderr) = answer(&folder, &retention, CANARY);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        !stdout.contains(CANARY) && !stderr.contains(CANARY),
        "{stderr}"
    );

    let (code, stdout, stderr) = answer(&folder, &scope, &format!("yes:memo {CANARY}"));
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(!stdout.contains(CANARY));
    let (code, _, stderr) = run(&folder, &["context", "accept", "scope"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    // The note arrived, redacted: the memo's words are kept, the secret not.
    let declarations =
        std::fs::read_to_string(crate::context_tests::declarations_path(&folder)).unwrap();
    assert!(
        declarations.contains("note:") && declarations.contains("memo"),
        "{declarations}"
    );
    let approved = version(&folder);
    approve(&folder, repository.path(), &approved);
    analyse(&folder);

    let out = platform.path().join("report.md");
    let (code, _, stderr) = run(&folder, &["report", out.to_str().unwrap()]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let report = std::fs::read_to_string(&out).unwrap();
    let (code, export, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let listing = list(&folder, &[]);
    // Each output reflects the answered and approved version, so each check
    // below reads an output the answer reached. None renders the note itself,
    // so the folder walk below is what a missing redaction trips.
    assert!(
        report.contains(&format!("Approved context version: {approved}.")),
        "{report}"
    );
    let document: serde_json::Value = serde_json::from_str(&export).unwrap();
    assert!(
        (document["evaluation"]["declarations"]
            .as_array()
            .unwrap()
            .iter())
        .any(|claim| claim["predicate"] == "gdpr:scope"),
        "the approved scope is not in the export"
    );
    // The scope question is closed, while the listing, in the same format,
    // still shows the open retention question by its id and state.
    assert!(!listing.contains(&scope), "{listing}");
    assert_eq!(id_of(&listing, "gdpr:retention_period"), retention);
    let open = entry(&listing, &retention);
    assert!(
        open.contains("kind: documentation_gap")
            && open.contains("answer: an ISO 8601 duration")
            && open.contains("status: open"),
        "{open}"
    );
    for (name, output) in [
        ("declarations file", &declarations),
        ("report", &report),
        ("export", &export),
        ("listing", &listing),
    ] {
        assert!(!output.trim().is_empty(), "{name} is empty");
        assert!(!output.contains(CANARY), "{name} holds the canary");
    }
    // The store, the cache and every file the folder keeps.
    let mut pending = vec![folder.path().unwrap().to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                assert!(
                    !bytes.windows(CANARY.len()).any(|w| w == CANARY.as_bytes()),
                    "{} holds the canary",
                    path.display()
                );
            }
        }
    }
}

/// The first listed question whose id starts with `prefix`.
fn id_starting(listing: &str, prefix: &str) -> String {
    listing
        .lines()
        .filter_map(|line| line.split_once(". ").map(|(_, rest)| rest))
        .find(|rest| rest.starts_with(prefix))
        .unwrap_or_else(|| panic!("no {prefix} question in {listing}"))
        .to_owned()
}

/// Requirement 9's subject identifier and a datastore's data category are
/// answered through the CLI, as user story 42 asks: each answer becomes its
/// declaration stub, and the question closes once accepted and approved.
/// The system's own data-category question has no declaration of its own:
/// the refusal says which declarations settle it, and they close it.
#[test]
fn subject_identifier_and_data_category_answers_become_declarations() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(
        repository.path(),
        "package.json",
        r#"{"name":"app","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        repository.path(),
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel Note {\n  id Int @id\n  title String\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    analyse(&folder);
    let listing = list(&folder, &["--top", "100"]);
    let identifier = id_of(&listing, "gdpr:subject_identifier");
    let category = id_starting(&listing, "question:gdpr:data_category/datastore:");
    let system = id_starting(&listing, "question:gdpr:data_category/system:");

    let (code, stdout, stderr) = answer(&folder, &identifier, "prisma/Note/$.id");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stdout.contains("context accept subject_identifiers"),
        "{stdout}"
    );
    let (code, _, stderr) = answer(&folder, &category, "no:not personal");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("verify it by hand"), "{stderr}");
    let (code, stdout, stderr) = answer(&folder, &category, "yes:user.content");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stdout.contains("context accept data_categories"),
        "{stdout}"
    );
    let (code, _, stderr) = answer(&folder, &system, "yes:user.content");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("data field or a datastore"), "{stderr}");

    for group in ["subject_identifiers", "data_categories"] {
        let (code, _, stderr) = run(&folder, &["context", "accept", group]);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    }
    approve(&folder, repository.path(), &version(&folder));
    let listing = list(&folder, &["--top", "100"]);
    for id in [&identifier, &category, &system] {
        assert!(!listing.contains(id.as_str()), "{id} in {listing}");
    }
}

/// With no datastore and no name signal, only the system's data-category
/// question is asked. It is answered through the CLI too (user story 42): a
/// `yes:<data field>=<category>` answer becomes a data_categories stub that
/// names the field, and it closes the question once accepted and approved.
#[test]
fn the_systems_data_category_question_takes_a_field_and_its_category() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(repository.path(), "package.json", r#"{"name":"app"}"#);
    source(
        repository.path(),
        "app/api/notes/route.ts",
        "export async function GET() {\n  return Response.json({});\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    analyse(&folder);
    let listing = list(&folder, &["--top", "100"]);
    let system = id_starting(&listing, "question:gdpr:data_category/system:");
    assert!(
        !listing.contains("question:gdpr:data_category/datastore:"),
        "{listing}"
    );

    let (code, _, stderr) = answer(&folder, &system, "yes:user.contact.email");
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("<data field>=<category>"), "{stderr}");
    let (code, stdout, stderr) = answer(
        &folder,
        &system,
        "yes:crm/Contact/$.email=user.contact.email",
    );
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stdout.contains("context accept data_categories"),
        "{stdout}"
    );
    let (code, _, stderr) = run(&folder, &["context", "accept", "data_categories"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let declarations =
        std::fs::read_to_string(crate::context_tests::declarations_path(&folder)).unwrap();
    assert!(
        declarations.contains("crm/Contact/$.email") && declarations.contains("user.contact.email"),
        "{declarations}"
    );
    approve(&folder, repository.path(), &version(&folder));
    let listing = list(&folder, &["--top", "100"]);
    assert!(!listing.contains(system.as_str()), "{listing}");
}

/// Answering which field identifies the subject in a container replaces the
/// skeleton's other candidates for it (`id`, proposed because `email` is a
/// name signal), at once and in every later skeleton, so accepting the group
/// declares only the answer.
#[test]
fn a_subject_identifier_answer_replaces_the_other_candidates_for_its_container() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(
        repository.path(),
        "package.json",
        r#"{"name":"app","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        repository.path(),
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel Note {\n  id Int @id\n  email String\n  userId Int\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    analyse(&folder);
    let proposals =
        crate::context_tests::declarations_path(&folder).with_file_name("context.proposed.yaml");
    let proposed = std::fs::read_to_string(&proposals).unwrap();
    assert!(
        proposed.contains("prisma/Note/$.id\"") && proposed.contains("prisma/Note/$.userId\""),
        "{proposed}"
    );
    let listing = list(&folder, &["--top", "100"]);
    let identifier = id_of(&listing, "gdpr:subject_identifier");
    let (code, _, stderr) = answer(&folder, &identifier, "prisma/Note/$.userId");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let proposed = std::fs::read_to_string(&proposals).unwrap();
    assert!(!proposed.contains("prisma/Note/$.id\""), "{proposed}");

    analyse(&folder);
    let proposed = std::fs::read_to_string(&proposals).unwrap();
    assert!(!proposed.contains("prisma/Note/$.id\""), "{proposed}");
    let (code, _, stderr) = run(&folder, &["context", "accept", "subject_identifiers"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let declarations =
        std::fs::read_to_string(crate::context_tests::declarations_path(&folder)).unwrap();
    assert!(
        declarations.contains("prisma/Note/$.userId")
            && !declarations.contains("prisma/Note/$.id\""),
        "{declarations}"
    );
    // Once declared, it still keeps the other candidates out.
    analyse(&folder);
    let proposed = std::fs::read_to_string(&proposals).unwrap();
    assert!(!proposed.contains("prisma/Note/$.id\""), "{proposed}");
}

/// An answer the user gave is kept when `analyze` writes the skeleton again:
/// a subject identifier the skeleton does not propose survives a re-run and
/// is still there to accept.
#[test]
fn an_answered_proposal_survives_a_new_analysis() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    source(
        repository.path(),
        "package.json",
        r#"{"name":"app","dependencies":{"@prisma/client":"*"}}"#,
    );
    source(
        repository.path(),
        "prisma/schema.prisma",
        "datasource db {\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}\nmodel Note {\n  id Int @id\n  title String\n}\n",
    );
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    analyse(&folder);
    let listing = list(&folder, &["--top", "100"]);
    let identifier = id_of(&listing, "gdpr:subject_identifier");
    let (code, _, stderr) = answer(&folder, &identifier, "prisma/Note/$.title");
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");

    analyse(&folder);
    let (code, _, stderr) = run(&folder, &["context", "accept", "subject_identifiers"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let declarations =
        std::fs::read_to_string(crate::context_tests::declarations_path(&folder)).unwrap();
    assert!(
        declarations.contains("prisma/Note/$.title"),
        "{declarations}"
    );
}
