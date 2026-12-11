//! The personal-data classifier through the CLI (#148): a name signal makes
//! "holds personal data" true, no match leaves it unknown, a declared
//! category makes it true, and an approved manual verification sets a signal
//! aside.

use super::*;
use crate::cli_tests::run;
use crate::context_tests::{declarations_path, section, version};
use crate::decisions_tests::{record, record_hash};

const GDPR3: &str = "## gdpr\\-3";
const ITEM: &str = "decided by datastore:";

/// A repository whose one datastore has a model `Note` with the given fields.
fn repository_with(root: &Path, fields: &str) {
    crate::analysis::tests::source(
        root,
        "package.json",
        r#"{"name":"app","dependencies":{"@prisma/client":"*"}}"#,
    );
    crate::analysis::tests::source(
        root,
        "prisma/schema.prisma",
        &format!(
            "datasource db {{\n  provider = \"postgresql\"\n  url = env(\"DATABASE_URL\")\n}}\nmodel Note {{\n  id Int @id\n{fields}}}\n"
        ),
    );
}

fn analyse(platform: &Path, repository: &Path) -> DataFolder {
    let folder = DataFolder::open_in(platform, repository).unwrap();
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    folder
}

/// The report's requirement 3 section, without Markdown escapes.
fn gdpr3(folder: &DataFolder, out: &Path) -> String {
    let (report, _) = crate::report_tests::report(folder, out);
    section(&report, GDPR3).replace('\\', "")
}

/// The line of the datastore item in a section.
fn item(section: &str) -> &str {
    section.lines().find(|l| l.contains(ITEM)).unwrap()
}

/// Trusted configuration as the user writes it.
fn trust(folder: &DataFolder, repository: &Path, lines: &str) {
    let config = format!(
        "[repositories.\"{}\"]\n{lines}\n",
        repository.canonicalize().unwrap().display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

/// The data field `Note.<path>`, as a decision record names it.
fn field(folder: &DataFolder, path: &str) -> String {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    format!(
        "data_field:{}/prisma/Note/$.{path}",
        document.run.snapshot.repository
    )
}

#[test]
fn an_email_field_is_signalled_by_name_and_the_report_says_so() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  email String\n");
    let folder = analyse(platform.path(), repository.path());
    let section = gdpr3(&folder, &platform.path().join("report.md"));
    assert!(
        section.contains(
            "Coverage complete: by name signal, at most medium confidence: \
             prisma/Note/$.email (user.contact.email); no retention period declared"
        ),
        "{section}"
    );
}

#[test]
fn an_unmatched_field_leaves_eligibility_unknown_and_never_not_personal() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    let section = gdpr3(&folder, &platform.path().join("report.md"));
    assert!(
        item(&section).contains(
            ": unknown. Coverage incomplete: no data category declared and no name signal \
             among 2 data fields; question: does it hold personal data?"
        ),
        "{section}"
    );
    assert!(!section.contains("by name signal"), "{section}");
    assert!(!section.contains("not applicable"), "{section}");
}

#[test]
fn a_declared_category_makes_a_field_personal_once_approved() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    let declarations = declarations_path(&folder);
    std::fs::create_dir_all(declarations.parent().unwrap()).unwrap();
    std::fs::write(
        &declarations,
        "data_categories:\n  - field: prisma/Note/$.title\n    category: user.job_title\n",
    )
    .unwrap();
    let out = platform.path().join("report.md");

    // A declaration counts only once approved.
    let before = gdpr3(&folder, &out);
    assert!(
        before.contains("no name signal among 2 data fields"),
        "{before}"
    );

    let hash = version(&folder);
    trust(
        &folder,
        repository.path(),
        &format!("approved_context_hash = \"{hash}\""),
    );
    let after = gdpr3(&folder, &out);
    assert!(
        item(&after).contains(
            "Coverage complete: declared data categories: prisma/Note/$.title (user.job_title)"
        ),
        "{after}"
    );
    assert!(!after.contains("by name signal"), "{after}");
}

/// A blank category names no category: the declarations file is refused, so
/// it cannot make a field, or the system, process personal data. Blank is
/// any Unicode white space, a thin space included.
#[test]
fn a_blank_declared_category_is_refused() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    let declarations = declarations_path(&folder);
    std::fs::create_dir_all(declarations.parent().unwrap()).unwrap();
    for blank in [" ", "\u{2009}", "\u{3000}\u{00a0}"] {
        std::fs::write(
            &declarations,
            format!(
                "data_categories:\n  - field: prisma/Note/$.title\n    category: \"{blank}\"\n"
            ),
        )
        .unwrap();
        let (code, _, stderr) = run(&folder, &["context", "status"]);
        assert_eq!(code, ExitCode::FAILURE, "{blank:?}: {stderr}");
        assert!(stderr.contains("declarations file"), "{stderr}");
    }
}

/// A version approved and stored before blank text was refused still holds
/// it; evaluation reads no blank declared text, so its blank category makes
/// no field personal.
#[test]
fn a_stored_approved_version_with_a_blank_category_declares_nothing() {
    use crate::context::canonical;
    use appintel_model::content_sha256;
    use appintel_store::KnowledgeStore;
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    // Positive control: a category stored the same way counts once approved.
    for (category, declared) in [("user.job_title", true), (" ", false), ("\u{2009}", false)] {
        let content = serde_json::json!({
            "group": "data_categories",
            "item": { "field": "prisma/Note/$.title", "category": category },
        });
        let item = content_sha256(canonical(&content).as_bytes());
        let hash = content_sha256(serde_json::to_string(&[&item]).unwrap().as_bytes());
        let mut store = appintel_store::SqliteStore::open(folder.path().unwrap()).unwrap();
        let key = crate::repository::key(folder.repository()).unwrap();
        store
            .record_context_version(&key, &hash, &[(item, canonical(&content))])
            .unwrap();
        drop(store);
        trust(
            &folder,
            repository.path(),
            &format!("approved_context_hash = \"{hash}\""),
        );
        let section = gdpr3(&folder, &out);
        assert_eq!(
            section.contains("declared data categories: prisma/Note/$.title"),
            declared,
            "{category:?}: {section}"
        );
    }
}

#[test]
fn an_approved_manual_verification_sets_a_signalled_field_aside() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  email String\n");
    let folder = analyse(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    let subject = field(&folder, "email");
    record(
        &folder,
        "email.yaml",
        &format!(
            "kind: manual_verification\nclaim_type: personal_data_signal\nsubject: \"{subject}\"\n\
             established: holds no personal data\nmethod: read the column's writers\n\
             by: Dana Reviewer\ndate: 2026-12-11\n\
             rationale: The column stores a team mailbox only.\nevidence: [prisma/schema.prisma]\n"
        ),
    );
    let hash = record_hash(&folder, "email.yaml");

    // A record that is not approved changes nothing.
    assert!(gdpr3(&folder, &out).contains("by name signal"));

    trust(
        &folder,
        repository.path(),
        &format!("approved_decision_hashes = [\"{hash}\"]"),
    );
    let section = gdpr3(&folder, &out);
    assert!(!section.contains("by name signal"), "{section}");
    assert!(
        item(&section).contains(
            ": unknown. Coverage incomplete: no data category declared and no name signal \
             among 2 data fields; verified by hand to hold no personal data: prisma/Note/$.email;"
        ),
        "{section}"
    );
}

/// The export as JSON.
fn export(folder: &DataFolder) -> serde_json::Value {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    serde_json::from_str(&json).unwrap()
}

/// Every requirement's `processes_personal_data` leaf, as (value, coverage
/// statement), and every applicability outcome.
fn processes(folder: &DataFolder) -> (Vec<(String, String)>, Vec<String>) {
    let document = export(folder);
    let requirements = document["evaluation"]["requirements"].as_array().unwrap();
    assert_eq!(requirements.len(), 5);
    let mut leaves = Vec::new();
    let mut outcomes = Vec::new();
    for requirement in requirements {
        let applicability = &requirement["applicability"];
        outcomes.push(applicability["value"].as_str().unwrap().to_owned());
        let leaf = (applicability["children"].as_array().unwrap().iter())
            .find(|c| c["label"] == "processes_personal_data")
            .unwrap();
        leaves.push((
            leaf["value"].as_str().unwrap().to_owned(),
            leaf["coverage"]["statement"].as_str().unwrap().to_owned(),
        ));
    }
    (leaves, outcomes)
}

/// The system's natural key, the subject of a system-wide verification.
fn system(folder: &DataFolder) -> String {
    let document = export(folder);
    format!(
        "system:{}",
        document["run"]["snapshot"]["repository"].as_str().unwrap()
    )
}

/// Record and approve a manual verification that the system holds no
/// personal data.
fn verify_system_not_personal(folder: &DataFolder, repository: &Path) {
    let subject = system(folder);
    record(
        folder,
        "system.yaml",
        &format!(
            "kind: manual_verification\nclaim_type: personal_data_signal\nsubject: \"{subject}\"\n\
             established: holds no personal data\nmethod: read every model and its writers\n\
             by: Dana Reviewer\ndate: 2026-12-11\n\
             rationale: The system stores note titles only.\nevidence: [prisma/schema.prisma]\n"
        ),
    );
    let hash = record_hash(folder, "system.yaml");
    // A record that is not approved changes nothing.
    let (before, _) = processes(folder);
    assert!(
        before.iter().all(|(value, _)| value != "false"),
        "{before:?}"
    );
    trust(
        folder,
        repository,
        &format!("approved_decision_hashes = [\"{hash}\"]"),
    );
}

#[test]
fn a_name_signal_makes_the_system_process_personal_data_by_name_signal() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  email String\n");
    let folder = analyse(platform.path(), repository.path());
    let (leaves, _) = processes(&folder);
    for (value, statement) in leaves {
        assert_eq!(value, "true", "{statement}");
        assert_eq!(
            statement,
            "by name signal, at most medium confidence: prisma/Note/$.email (user.contact.email)"
        );
    }
    let section = gdpr3(&folder, &platform.path().join("report.md"));
    assert!(
        section.contains("processes_personal_data: by name signal, at most medium confidence"),
        "{section}"
    );
}

#[test]
fn with_no_signal_or_declared_category_the_system_leaf_is_unknown_with_a_question() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    let (leaves, outcomes) = processes(&folder);
    for (value, statement) in leaves {
        assert_eq!(value, "unknown", "{statement}");
        assert!(
            statement.starts_with(
                "no data category declared and no name signal among 2 data fields; question:"
            ),
            "{statement}"
        );
    }
    assert!(outcomes.iter().all(|o| o == "unknown"), "{outcomes:?}");
    // Questions as (claim type, subject).
    let asked: Vec<(String, String)> = (export(&folder)["evaluation"]["questions"].as_array())
        .unwrap()
        .iter()
        .map(|q| {
            let text = |field: &str| q[field].as_str().unwrap().to_owned();
            (text("claim_type"), text("subject"))
        })
        .collect();
    let system = ("gdpr:data_category".to_owned(), system(&folder));
    assert!(asked.contains(&system), "{system:?} not among {asked:#?}");
    assert!(
        !asked
            .iter()
            .any(|(claim_type, _)| claim_type == "processes_personal_data"),
        "{asked:#?}"
    );
}

#[test]
fn an_approved_manual_verification_of_the_system_makes_the_leaf_false() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  title String\n");
    let folder = analyse(platform.path(), repository.path());
    verify_system_not_personal(&folder, repository.path());
    let (leaves, outcomes) = processes(&folder);
    for (value, statement) in leaves {
        assert_eq!(value, "false", "{statement}");
        assert_eq!(statement, "verified by hand to hold no personal data");
    }
    assert!(
        outcomes.iter().all(|o| o == "not applicable"),
        "{outcomes:?}"
    );
}

#[test]
fn a_name_signal_outranks_a_verification_of_the_system() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    repository_with(repository.path(), "  email String\n");
    let folder = analyse(platform.path(), repository.path());
    verify_system_not_personal(&folder, repository.path());
    let (leaves, _) = processes(&folder);
    assert!(
        leaves.iter().all(|(value, _)| value == "true"),
        "{leaves:?}"
    );
}
