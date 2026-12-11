//! Business context (#145): the declarations file, approved versions and
//! the impact of proposed context changes (`business-context.md` sections
//! 2, 5 and 7; decision 0011).

use super::*;
use crate::cli_tests::run;
use std::collections::BTreeSet;

/// Every file under `root`, relative to it.
fn tree(root: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    found
}

/// `context status`'s standard output.
pub(crate) fn status(folder: &DataFolder) -> String {
    let (code, stdout, stderr) = run(folder, &["context", "status"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    stdout
}

/// The value after `label` on its line of `output`.
pub(crate) fn line_value(output: &str, label: &str) -> String {
    output
        .lines()
        .find_map(|line| line.strip_prefix(label))
        .unwrap_or_else(|| panic!("no `{label}` line in {output}"))
        .trim()
        .to_owned()
}

/// The declarations file `context status` names.
pub(crate) fn declarations_path(folder: &DataFolder) -> PathBuf {
    PathBuf::from(line_value(&status(folder), "Declarations file:"))
}

/// The version hash `context status` prints for the current declarations.
pub(crate) fn version(folder: &DataFolder) -> String {
    let output = status(folder);
    let line = line_value(&output, "Current version:");
    line.split(' ').next().unwrap().to_owned()
}

/// Write `declarations` where AppIntel looks for them by default.
pub(crate) fn declare(folder: &DataFolder, declarations: &str) {
    let path = declarations_path(folder);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, declarations).unwrap();
}

/// Approve `hash` as the user would: one line in trusted configuration.
pub(crate) fn approve(folder: &DataFolder, repository: &Path, hash: &str) {
    let config = format!(
        "[repositories.\"{}\"]\napproved_context_hash = \"{hash}\"\n",
        repository.canonicalize().unwrap().display()
    );
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

#[test]
fn context_status_prints_the_files_the_version_and_the_trusted_line_and_approves_nothing() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    crate::analysis::tests::source(repository.path(), "index.ts", "export {};\n");
    let before = tree(repository.path());
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();

    let output = status(&folder);
    let declarations = PathBuf::from(line_value(&output, "Declarations file:"));
    let proposals = PathBuf::from(line_value(&output, "Proposals file:"));
    // Both default to the repository's folder in the data folder.
    let data = folder.path().unwrap().to_path_buf();
    for (path, name) in [
        (&declarations, "context.yaml"),
        (&proposals, "context.proposed.yaml"),
    ] {
        assert!(path.starts_with(&data), "{}", path.display());
        assert_eq!(path.file_name().unwrap(), name);
    }
    assert_eq!(declarations.parent(), proposals.parent());
    assert!(output.contains("(no declarations file)"), "{output}");
    assert!(output.contains("Approved version: none"), "{output}");
    let empty = version(&folder);

    declare(
        &folder,
        "system:\n  name: Shop\n  repositories: [shop]\nscope:\n  applies: true\n",
    );
    let output = status(&folder);
    let current = version(&folder);
    assert_eq!(current.len(), 64, "{output}");
    assert_ne!(current, empty);
    assert!(output.contains("Current version: "), "{output}");
    assert!(
        output.contains(&format!(
            "[repositories.\"{}\"]\napproved_context_hash = \"{current}\"\n",
            repository.path().canonicalize().unwrap().display()
        )),
        "{output}"
    );
    // Stable for the same content, changed by an edit.
    assert_eq!(version(&folder), current);
    declare(
        &folder,
        "system:\n  name: Shop\n  repositories: [shop]\nscope:\n  applies: false\n",
    );
    assert_ne!(version(&folder), current);

    // Evaluated once there is an analysis.
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let output = status(&folder);
    assert!(
        output.contains("Evaluated 5 requirements on basis ") && output.contains("impact basis"),
        "{output}"
    );
    crate::report_tests::report(&folder, &platform.path().join("report.md"));

    // Never approving: trusted configuration is not written, and nothing
    // is written inside the analysed repository.
    assert!(!data.join("config.toml").exists());
    assert_eq!(tree(repository.path()), before);
}

#[test]
fn an_invalid_declarations_file_is_refused_with_its_schema_error() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = DataFolder::open_in(platform.path(), repository.path()).unwrap();
    declare(&folder, "scope:\n  applies: maybe\n");
    let (code, _, stderr) = run(&folder, &["context", "status"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(stderr.contains("declarations file"), "{stderr}");
}

/// The report's text from the heading that starts with `heading` to the
/// next heading of the same level.
pub(crate) fn section<'r>(report: &'r str, heading: &str) -> &'r str {
    let start = report
        .find(&format!("\n{heading}"))
        .unwrap_or_else(|| panic!("no `{heading}` in {report}"))
        + 1;
    let level = heading.split(' ').next().unwrap();
    let end = report[start + 1..]
        .find(&format!("\n{level} "))
        .map_or(report.len(), |end| start + 1 + end);
    &report[start..end]
}

pub(crate) const IMPACT: &str = "## Impact of proposed context changes";

/// A shop whose declarations state its scope, supply its privacy notice
/// and declare a retention period for its one datastore.
pub(crate) fn declared_shop(platform: &Path, repository: &Path) -> DataFolder {
    crate::report_tests::shop(repository);
    let folder = DataFolder::open_in(platform, repository).unwrap();
    let (code, _, stderr) = run(&folder, &["analyze", "--deterministic-only"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let notice = declarations_path(&folder).with_file_name("notice.md");
    std::fs::write(
        &notice,
        "# Privacy notice\n\nWe share data with Example Pay.\n",
    )
    .unwrap();
    declare(&folder, SHOP_DECLARATIONS);
    folder
}

pub(crate) const SHOP_DECLARATIONS: &str = "scope:\n  applies: true\n\
    documents:\n  - kind: privacy_notice\n    path: notice.md\n\
    retention:\n  - datastore: shop\n    period: P1Y\n";

#[test]
fn approval_changes_official_results_and_an_unapproved_edit_shows_only_in_the_impact_section() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");

    // Before the first approval: official documentation facets are unknown,
    // and the impact section shows what the declarations would settle.
    let (report, _) = crate::report_tests::report(&folder, &out);
    assert!(
        report.contains("Approved context version: none."),
        "{report}"
    );
    let gdpr6 = section(&report, "## gdpr\\-6");
    assert!(
        gdpr6.contains("- **documentation**: unknown, by privacy\\_notice\\_supplied."),
        "{gdpr6}"
    );
    let impact = section(&report, IMPACT);
    for change in [
        "**gdpr\\-6 documentation**: would be satisfied (now unknown)",
        "**gdpr\\-3 documentation**: would be satisfied (now unknown)",
    ] {
        assert!(impact.contains(change), "{change} not in {impact}");
    }

    // The user approves the current version: official results change and
    // nothing is proposed any more.
    let approved = version(&folder);
    approve(&folder, repository.path(), &approved);
    let (report, _) = crate::report_tests::report(&folder, &out);
    assert!(
        report.contains(&format!("Approved context version: {approved}.")),
        "{report}"
    );
    let gdpr6 = section(&report, "## gdpr\\-6");
    assert!(
        gdpr6.contains("- **documentation**: satisfied, by privacy\\_notice\\_supplied."),
        "{gdpr6}"
    );
    assert!(
        section(&report, IMPACT).contains("No proposed context changes."),
        "{report}"
    );

    // An unapproved edit records an exception: official results keep the
    // approved version, the impact section shows the exemption.
    declare(
        &folder,
        &format!("{SHOP_DECLARATIONS}exceptions:\n  - provision: 13(4)\n"),
    );
    let (edited, _) = crate::report_tests::report(&folder, &out);
    let before = section(&report, "## gdpr\\-6");
    let after = section(&edited, "## gdpr\\-6");
    assert_eq!(before, after);
    assert!(!after.contains("exempt"), "{after}");
    let impact = section(&edited, IMPACT);
    assert!(
        impact.contains("**gdpr\\-6 applicability**: would be exempt"),
        "{impact}"
    );
    assert!(!impact.contains("gdpr\\-3"), "{impact}");
}

#[test]
fn approving_a_version_whose_impact_was_evaluated_exports_its_declarations_as_verified() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    // `context status` evaluates and keeps the impact scope of version X.
    let current = version(&folder);
    // The user approves X: official results must not reuse the impact
    // scope's, whose declarations are only supported.
    approve(&folder, repository.path(), &current);
    let (code, json, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let declarations = document["evaluation"]["declarations"].as_array().unwrap();
    assert!(!declarations.is_empty(), "{document}");
    for claim in declarations {
        assert_eq!(claim["standing"], "verified", "{claim}");
    }
}

#[test]
fn an_approved_hash_without_stored_content_is_no_approved_version() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    let (unapproved, _) = crate::report_tests::report(&folder, &out);

    // A hash AppIntel never ingested: never guessed, stated in those words.
    let missing = "f".repeat(64);
    approve(&folder, repository.path(), &missing);
    let (report, _) = crate::report_tests::report(&folder, &out);
    assert!(
        report.contains(&format!(
            "**No approved version.** The approved context hash {missing} in trusted \
             configuration names content AppIntel does not hold (approved content \
             unavailable; cause unknown)."
        )),
        "{report}"
    );
    // Official results are as before the first approval; the impact section
    // still shows what the declarations would settle.
    for requirement in ["## gdpr\\-3", "## gdpr\\-6"] {
        assert_eq!(
            section(&report, requirement),
            section(&unapproved, requirement)
        );
    }
    assert!(
        section(&report, IMPACT).contains("**gdpr\\-6 documentation**: would be satisfied"),
        "{report}"
    );
    let output = status(&folder);
    assert!(
        output.contains(&format!(
            "Approved version: no approved version: {missing} (approved content unavailable; cause unknown)"
        )),
        "{output}"
    );
}

#[test]
fn redaction_canaries_in_declarations_never_reach_the_store_the_export_or_the_report() {
    let stripe = concat!("sk_", "live_51CanaryDeclarationAbc123XyZ9");
    let email = "dpo.canary@example.org";
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    declare(
        &folder,
        &format!(
            "scope:\n  applies: true\n  operator: Shop Ltd, {email}\n\
             retention:\n  - datastore: shop\n    period: P1Y\n    note: key {stripe}\n"
        ),
    );
    approve(&folder, repository.path(), &version(&folder));
    let out = platform.path().join("report.md");
    let (report, _) = crate::report_tests::report(&folder, &out);
    let (code, json, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");

    let mut store = Vec::new();
    for entry in std::fs::read_dir(folder.path().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() && path.to_string_lossy().contains("knowledge.sqlite3") {
            store.extend(std::fs::read(path).unwrap());
        }
    }
    let store = String::from_utf8_lossy(&store);
    // Positive control: the redacted items are stored, and the export
    // carries the approved version's declaration claims.
    assert!(
        store.contains("<redacted:email>"),
        "no redacted item stored"
    );
    assert!(store.contains("<redacted:stripe-access-token>"));
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let predicates: BTreeSet<&str> = document["evaluation"]["declarations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|claim| claim["predicate"].as_str().unwrap())
        .collect();
    assert_eq!(
        predicates,
        BTreeSet::from(["gdpr:scope", "gdpr:retention_period"])
    );
    for canary in [stripe, email] {
        for (name, persisted) in [("store", &*store), ("export", &json), ("report", &report)] {
            assert!(!persisted.contains(canary), "{canary} reached the {name}");
        }
    }
}

#[test]
fn declaration_and_document_locators_read_back() {
    use appintel_model::{DropReason, EvidenceLocator};
    use appintel_store::KnowledgeStore;
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    approve(&folder, repository.path(), &version(&folder));
    let (code, json, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let repository_key = &document.run.snapshot.repository;
    let notice_path = declarations_path(&folder).with_file_name("notice.md");

    let mut read = BTreeSet::new();
    for claim in &document.evaluation.declarations {
        let mut item = None;
        for evidence in &claim.evidence {
            match &evidence.locator {
                EvidenceLocator::Declaration(locator) => {
                    let manifest = store
                        .context_manifest(repository_key, &locator.context_version)
                        .unwrap();
                    let content = store
                        .declaration_item(repository_key, &locator.item_hash)
                        .unwrap();
                    let text = locator
                        .read_back(manifest.as_deref(), content.as_deref())
                        .unwrap();
                    item = Some(serde_json::from_str::<serde_json::Value>(&text).unwrap());
                    read.insert(claim.predicate.clone());
                }
                EvidenceLocator::Document(locator) => {
                    // The supplied file is found by the path its declaration
                    // item records, next to the declarations file.
                    let item = item.as_ref().expect("the declaration evidence comes first");
                    assert_eq!(item["item"]["sha256"], locator.document_sha256.as_str());
                    let path = notice_path.with_file_name(item["item"]["path"].as_str().unwrap());
                    let bytes = std::fs::read(&path).unwrap();
                    assert_eq!(
                        locator.read_back(Some(&bytes)).unwrap(),
                        "# Privacy notice\n\nWe share data with Example Pay.\n"
                    );
                    // An edited notice no longer reads back.
                    assert_eq!(
                        locator.read_back(Some(b"# Privacy notice\n\nEdited.\n")),
                        Err(DropReason::HashMismatch)
                    );
                    read.insert("document".into());
                }
                EvidenceLocator::Code(_) | EvidenceLocator::Catalogue(_) => {
                    panic!("{evidence:?}")
                }
            }
        }
    }
    assert_eq!(
        read,
        BTreeSet::from([
            "document".to_owned(),
            "gdpr:privacy_notice".to_owned(),
            "gdpr:retention_period".to_owned(),
            "gdpr:scope".to_owned(),
        ])
    );
    // A version the store does not hold reads back as unavailable.
    let claim = &document.evaluation.declarations[0];
    let EvidenceLocator::Declaration(locator) = &claim.evidence[0].locator else {
        panic!("{claim:?}")
    };
    let manifest = store
        .context_manifest(repository_key, &"0".repeat(64))
        .unwrap();
    assert_eq!(
        locator.read_back(manifest.as_deref(), None),
        Err(DropReason::SourceUnavailable)
    );
}

#[test]
fn an_approved_hash_supplied_by_the_repository_is_ignored_and_reported() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    let (unapproved, _) = crate::report_tests::report(&folder, &out);
    let current = version(&folder);
    std::fs::write(
        repository.path().join(".appintel.toml"),
        format!("approved_context_hash = \"{current}\"\n"),
    )
    .unwrap();

    for args in [
        vec!["context", "status"],
        vec!["report", out.to_str().unwrap()],
    ] {
        let (code, stdout, stderr) = run(&folder, &args);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
        assert!(
            stderr.contains("warning: ignored repository setting approved_context_hash"),
            "{stderr}"
        );
        assert!(!stderr.contains(&current), "{stderr}");
        if args[0] == "context" {
            assert!(stdout.contains("Approved version: none"), "{stdout}");
        }
    }
    let report = std::fs::read_to_string(&out).unwrap();
    assert!(
        report.contains("Approved context version: none."),
        "{report}"
    );
    assert_eq!(
        section(&report, "## gdpr\\-6"),
        section(&unapproved, "## gdpr\\-6")
    );
}

/// The retention declarations of `shop`, twice with different periods.
const CONFLICTING_RETENTION: &str = "scope:\n  applies: true\n\
    retention:\n  - datastore: shop\n    period: P1Y\n  - datastore: shop\n    period: P2Y\n";

#[test]
fn stated_against_stated_is_unknown_with_a_question_and_only_in_a_basis_that_includes_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    declare(&folder, CONFLICTING_RETENTION);
    let out = platform.path().join("report.md");

    // Unapproved: the official results hold no declarations, so no
    // contradiction; the impact section is where the declarations show.
    let (report, _) = crate::report_tests::report(&folder, &out);
    let gdpr3 = section(&report, "## gdpr\\-3");
    assert!(!gdpr3.contains("contradiction"), "{gdpr3}");

    approve(&folder, repository.path(), &version(&folder));
    let (report, _) = crate::report_tests::report(&folder, &out);
    // The report escapes punctuation; compare the words.
    let gdpr3 = section(&report, "## gdpr\\-3").replace('\\', "");
    assert!(gdpr3.contains("- **documentation**: unknown."), "{gdpr3}");
    assert!(
        gdpr3.contains("contradiction: gdpr:retention_period of")
            && gdpr3.contains("P1Y (stated) against P2Y (stated); confidence low"),
        "{gdpr3}"
    );
    assert!(
        gdpr3.contains("question: which statement holds?"),
        "{gdpr3}"
    );
}

#[test]
fn an_unresolved_contradiction_exports_and_reports_its_high_confidence_sides_at_low() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    declare(&folder, CONFLICTING_RETENTION);
    approve(&folder, repository.path(), &version(&folder));

    let (code, json, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    // Each side is stored at high confidence: only the cap makes it low.
    let sides: Vec<&serde_json::Value> = (document["evaluation"]["declarations"].as_array())
        .unwrap()
        .iter()
        .filter(|claim| claim["predicate"] == "gdpr:retention_period")
        .collect();
    assert_eq!(sides.len(), 2, "{sides:?}");
    assert!(sides.iter().all(|claim| claim["confidence"] == "high"));
    let gdpr3 = (document["evaluation"]["requirements"]
        .as_array()
        .unwrap()
        .iter())
    .find(|r| r["requirement"] == "gdpr-3")
    .unwrap();
    let contradictions = gdpr3["facets"]["documentation"]["contradictions"]
        .as_array()
        .unwrap();
    assert_eq!(contradictions.len(), 1, "{gdpr3}");
    let exported = contradictions[0].as_str().unwrap();
    assert!(
        exported.contains("P1Y (stated) against P2Y (stated)")
            && exported.ends_with("; confidence low"),
        "{exported}"
    );

    let (report, _) = crate::report_tests::report(&folder, &platform.path().join("report.md"));
    let reported = section(&report, "## gdpr\\-3").replace('\\', "");
    assert!(reported.contains(exported), "{reported}");
}

#[test]
fn a_declaration_contradicting_an_observation_keeps_the_stated_side_flagged_in_the_documentation_facet()
 {
    use appintel_model::{Origin, content_sha256};
    use appintel_store::{Claim, ClaimTarget, Evidence, KnowledgeStore, Snapshot};
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let config = folder.configuration().unwrap();
    let mut store = SqliteStore::open(folder.path().unwrap()).unwrap();
    let key = repository::key(folder.repository()).unwrap();
    let mut run = store.latest_run(&key).unwrap().unwrap();
    // No producer yet observes a retention period: an observation of one
    // stands in for the facts later tickets add.
    let datastore = run
        .entities
        .iter()
        .find(|(_, kind)| kind.as_str() == "datastore")
        .map(|(key, _)| key.clone())
        .unwrap();
    run.claims.push(Claim {
        subject: datastore,
        predicate: "gdpr:retention_period".into(),
        target: ClaimTarget::Value("P90D".into()),
        scope: "code".into(),
        standing: "supported".into(),
        confidence: "high".into(),
        units: Default::default(),
        inputs: Default::default(),
        evidence: vec![Evidence {
            origin: Origin::StaticObservation,
            role: "ttl".into(),
            source: Snapshot {
                repository: key.clone(),
                revision: "r".into(),
            },
            locator: appintel_model::Locator {
                path: "a.ts".into(),
                start_byte: 0,
                end_byte: 1,
                sl: 1,
                sc: 1,
                el: 1,
                ec: 2,
                content_sha256: content_sha256(b"x"),
            }
            .into(),
        }],
        verification: vec![],
    });
    let context = Context::load(&folder, &config.trusted, &mut store, &key).unwrap();
    let catalogue = Catalogue::load(None).unwrap();
    let evaluated = evaluation::current(
        &config.trusted,
        &mut store,
        &run,
        &context,
        &catalogue,
        Date::of(std::time::SystemTime::now()),
    )
    .unwrap();
    let documentation = |evaluation: &appintel_store::Evaluation| {
        evaluation
            .requirements
            .iter()
            .find(|r| r.requirement == "gdpr-3")
            .unwrap()
            .facets["documentation"]
            .clone()
    };
    // The official basis holds no declarations: nothing to contradict.
    assert!(documentation(&evaluated.official).contradictions.is_empty());
    // The impact basis includes them: the stated side is kept and flagged,
    // the observed one is not what the documentation facet reports.
    let impact = documentation(&evaluated.impact);
    assert_eq!(impact.contradictions.len(), 1, "{impact:?}");
    let statement = &impact.coverage.statement;
    assert!(
        statement.contains("recorded; contradicted by observation"),
        "{statement}"
    );
    let items: Vec<&str> = (impact.children.iter())
        .map(|child| child.coverage.statement.as_str())
        .collect();
    assert!(
        items
            .iter()
            .any(|item| item.contains("retention period declared: P1Y")),
        "{items:?}"
    );
    assert!(items.iter().all(|item| !item.contains("P90D")), "{items:?}");
}
