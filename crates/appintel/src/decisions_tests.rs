//! Decision records (#146): judgements, risk acceptances and manual
//! technical verifications count only when their hash is in trusted
//! configuration (`verification.md` section 5, threat model section 3).

use super::*;
use crate::cli_tests::run;
use crate::context_tests::{declarations_path, declared_shop, section, status, version};

/// Write the decision record `name` into the decisions folder beside the
/// declarations file.
pub(crate) fn record(folder: &DataFolder, name: &str, content: &str) -> PathBuf {
    let dir = declarations_path(folder).with_file_name("decisions");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

/// The hash `context status` prints for the record in file `name`.
pub(crate) fn record_hash(folder: &DataFolder, name: &str) -> String {
    let output = status(folder);
    let line = output
        .lines()
        .find_map(|line| line.strip_prefix(&format!("  {name}: ")))
        .unwrap_or_else(|| panic!("no record {name} in {output}"));
    let at = line.find("record ").expect("a record hash") + "record ".len();
    line[at..at + 64].to_owned()
}

/// Trusted configuration as the user writes it: the approved context
/// version, if any, and the approved decision records.
fn trust(folder: &DataFolder, repository: &Path, context: Option<&str>, decisions: &[&str]) {
    let mut config = format!(
        "[repositories.\"{}\"]\napproved_decision_hashes = {decisions:?}\n",
        repository.canonicalize().unwrap().display()
    );
    if let Some(hash) = context {
        config.push_str(&format!("approved_context_hash = \"{hash}\"\n"));
    }
    std::fs::write(folder.path().unwrap().join("config.toml"), config).unwrap();
}

fn report(folder: &DataFolder, out: &Path) -> String {
    crate::report_tests::report(folder, out).0
}

pub(crate) const JUDGEMENT: &str = "kind: judgement\nrequirement: gdpr-12\n\
    check: security_appropriateness_judgement\nvalue: satisfied\n\
    by: Dana Reviewer\ndate: 2026-12-11\n\
    rationale: The measures suit a small shop's risk.\n\
    evidence: [transport and access review of 2026-12-10]\n";

const GDPR12: &str = "## gdpr\\-12";
const RECORDS: &str = "## Decision records";

#[test]
fn a_judgement_settles_the_legal_facet_only_while_approved_and_revocation_restores_it() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");

    // No automated run decides a legal point.
    let before = report(&folder, &out);
    let legal = "- **legal**: needs review, by security\\_appropriateness\\_judgement.";
    assert!(section(&before, GDPR12).contains(legal), "{before}");

    // A drafted judgement changes nothing and is reported as unapproved.
    record(&folder, "security.yaml", JUDGEMENT);
    let hash = record_hash(&folder, "security.yaml");
    let drafted = report(&folder, &out);
    assert_eq!(section(&drafted, GDPR12), section(&before, GDPR12));
    let records = section(&drafted, RECORDS);
    assert!(
        records.contains(&format!(
            "**Unapproved**: judgement security\\.yaml, record {hash}"
        )),
        "{records}"
    );

    // Approved, it settles the facet, shown as the user's judgement.
    trust(&folder, repository.path(), None, &[&hash]);
    let judged = report(&folder, &out);
    let gdpr12 = section(&judged, GDPR12);
    assert!(
        gdpr12.contains("- **legal**: satisfied, by security\\_appropriateness\\_judgement."),
        "{gdpr12}"
    );
    assert!(
        gdpr12.contains("by the user&#39;s judgement\\: Dana Reviewer"),
        "{gdpr12}"
    );
    assert!(
        section(&judged, RECORDS).contains(&format!(
            "Approved: judgement security\\.yaml, record {hash}"
        )),
        "{judged}"
    );

    // Revoking the hash re-evaluates without it.
    trust(&folder, repository.path(), None, &[]);
    let revoked = report(&folder, &out);
    assert_eq!(section(&revoked, GDPR12), section(&before, GDPR12));
}

fn risk_acceptance(requirement: &str, expires: &str) -> String {
    format!(
        "kind: risk_acceptance\nrequirement: {requirement}\nfacet: technical\n\
         owner: Ops lead\nexpires: {expires}\nby: Dana Reviewer\ndate: 2026-12-11\n\
         rationale: Internal network only until the migration.\n\
         evidence: [network diagram of 2026-12-01]\n"
    )
}

/// The exported results of `requirement`.
fn exported(folder: &DataFolder, requirement: &str) -> (serde_json::Value, serde_json::Value) {
    let (code, json, stderr) = run(folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let evaluation = document["evaluation"].clone();
    let result = (evaluation["requirements"].as_array().unwrap().iter())
        .find(|r| r["requirement"] == requirement)
        .unwrap()
        .clone();
    (evaluation, result)
}

#[test]
fn a_risk_acceptance_annotates_a_result_without_changing_its_value() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    let before = report(&folder, &out);
    let technical = |report: &str| {
        let gdpr12 = section(report, GDPR12);
        (gdpr12.lines())
            .find(|line| line.starts_with("- **technical**: "))
            .unwrap_or_else(|| panic!("{gdpr12}"))
            .to_owned()
    };
    // The shop's plaintext call leaves the facet short of satisfied.
    assert!(!technical(&before).contains("satisfied"), "{before}");

    record(
        &folder,
        "transport.yaml",
        &risk_acceptance("gdpr-12", "2999-12-31"),
    );
    let accepted = record_hash(&folder, "transport.yaml");
    // Requirement 3 allows no risk acceptance, and an expired one annotates
    // nothing.
    record(
        &folder,
        "retention.yaml",
        &risk_acceptance("gdpr-3", "2999-12-31"),
    );
    let refused = record_hash(&folder, "retention.yaml");
    record(
        &folder,
        "old.yaml",
        &risk_acceptance("gdpr-12", "2020-01-31"),
    );
    let expired = record_hash(&folder, "old.yaml");
    trust(
        &folder,
        repository.path(),
        None,
        &[&accepted, &refused, &expired],
    );

    let annotated = report(&folder, &out);
    assert_eq!(technical(&annotated), technical(&before));
    let gdpr12 = section(&annotated, GDPR12);
    let note = format!(
        "  - risk accepted by Ops lead until 2999\\-12\\-31, record {accepted}: Internal network"
    );
    assert!(gdpr12.contains(&note), "{gdpr12}");
    assert!(!gdpr12.contains(&expired), "{gdpr12}");
    assert!(!section(&annotated, "## gdpr\\-3").contains("risk accepted"));
    let records = section(&annotated, RECORDS);
    for expected in [
        format!("- Approved: risk acceptance transport\\.yaml, record {accepted}."),
        format!(
            "- **Refused**: risk acceptance retention\\.yaml, record {refused}: requirement \
             gdpr\\-3 allows no risk acceptance."
        ),
        format!("- **Expired**: risk acceptance old\\.yaml, record {expired}."),
    ] {
        assert!(records.contains(&expected), "{expected} not in {records}");
    }

    // The export carries the annotation beside the unchanged value, and the
    // basis names only the record that counts.
    let (evaluation, gdpr12) = exported(&folder, "gdpr-12");
    let annotations = &gdpr12["facets"]["technical"]["risk_acceptances"];
    assert_eq!(annotations.as_array().unwrap().len(), 1, "{annotations}");
    assert_eq!(annotations[0]["record"], accepted.as_str());
    assert_eq!(annotations[0]["owner"], "Ops lead");
    assert_eq!(
        evaluation["basis"]["approved_decision_hashes"],
        serde_json::json!([accepted])
    );
}

fn manual_verification(claim_type: &str) -> String {
    format!(
        "kind: manual_verification\nclaim_type: {claim_type}\n\
         subject: data_field:shop/User.email\nestablished: holds no personal data\n\
         method: read the column's writers\nby: Dana Reviewer\ndate: 2026-12-11\n\
         rationale: The column stores a team mailbox only.\n\
         evidence: [prisma/schema.prisma]\n"
    )
}

#[test]
fn a_manual_verification_of_a_claim_type_that_does_not_opt_in_is_refused_and_reported() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    record(
        &folder,
        "guard.yaml",
        &manual_verification("endpoint_guarded"),
    );
    let refused = record_hash(&folder, "guard.yaml");
    record(
        &folder,
        "email.yaml",
        &manual_verification("personal_data_signal"),
    );
    let allowed = record_hash(&folder, "email.yaml");
    trust(&folder, repository.path(), None, &[&refused, &allowed]);

    let output = status(&folder);
    assert!(
        output.contains(&format!(
            "  guard.yaml: manual_verification, record {refused}, refused: manual technical \
             verification of claim type endpoint_guarded, which does not opt in to it"
        )),
        "{output}"
    );
    assert!(
        output.contains(&format!(
            "  email.yaml: manual_verification, record {allowed}, approved"
        )),
        "{output}"
    );
    // The line that would approve the records leaves the refused one out.
    assert!(
        output.contains(&format!("approved_decision_hashes = [\"{allowed}\"]")),
        "{output}"
    );
    let records = section(&report(&folder, &out), RECORDS).to_owned();
    assert!(
        records.contains(&format!(
            "- **Refused**: manual verification guard\\.yaml, record {refused}: manual \
             technical verification of claim type endpoint\\_guarded\\, which does not opt in"
        )),
        "{records}"
    );
    // Only the opt-in claim type's verification enters the basis.
    let (evaluation, _) = exported(&folder, "gdpr-12");
    assert_eq!(
        evaluation["basis"]["approved_decision_hashes"],
        serde_json::json!([allowed])
    );
}

/// Who decided, why and on what evidence must be written (`verification.md`
/// section 5): text that is only white space, a thin space included, makes
/// the record invalid, so it has no hash and can never be approved.
#[test]
fn a_record_with_blank_reviewer_rationale_or_evidence_is_invalid() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let blanks = [
        ("by.yaml", "by: Dana Reviewer", "by: \" \""),
        (
            "rationale.yaml",
            "rationale: The measures suit a small shop's risk.",
            "rationale: \"\\u2009\"",
        ),
        (
            "evidence.yaml",
            "evidence: [transport and access review of 2026-12-10]",
            "evidence: [\"\\t\"]",
        ),
    ];
    for (file, from, to) in blanks {
        assert!(JUDGEMENT.contains(from), "{from}");
        record(&folder, file, &JUDGEMENT.replace(from, to));
    }
    let output = status(&folder);
    for (file, _, _) in blanks {
        assert!(output.contains(&format!("  {file}: invalid: ")), "{output}");
    }
}

#[test]
fn a_refused_record_reaches_the_terminal_without_control_characters() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    record(
        &folder,
        "escape.yaml",
        &JUDGEMENT.replace("gdpr-12", "\"gdpr-99\\e[31m\""),
    );
    let output = status(&folder);
    assert!(!output.contains('\u{1b}'), "{output:?}");
    assert!(
        output.contains("refused: the pack has no requirement gdpr-99[31m"),
        "{output}"
    );
}

#[test]
fn security_16_a_context_version_and_each_decision_record_count_only_while_their_hash_is_trusted() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let out = platform.path().join("report.md");
    let gdpr6 = "## gdpr\\-6";
    let unapproved = report(&folder, &out);

    // A context version: unlisted, the declarations change no official
    // result; approved, they do; edited after approval, the edit does not.
    let approved_context = version(&folder);
    assert!(section(&unapproved, gdpr6).contains("- **documentation**: unknown"));
    trust(&folder, repository.path(), Some(&approved_context), &[]);
    let approved = report(&folder, &out);
    assert!(section(&approved, gdpr6).contains("- **documentation**: satisfied"));
    let declarations = declarations_path(&folder);
    std::fs::write(&declarations, "scope:\n  applies: true\n").unwrap();
    let edited = report(&folder, &out);
    assert_eq!(section(&edited, gdpr6), section(&approved, gdpr6));

    // Each kind of decision record: listed, it counts; edited after
    // approval, it changes no result and is reported as unapproved, its
    // listed hash as missing.
    let kinds = [
        ("judgement.yaml", JUDGEMENT.to_owned()),
        ("acceptance.yaml", risk_acceptance("gdpr-12", "2999-12-31")),
        (
            "verification.yaml",
            manual_verification("personal_data_signal"),
        ),
    ];
    let mut hashes = Vec::new();
    for (name, content) in &kinds {
        record(&folder, name, content);
        hashes.push(record_hash(&folder, name));
    }
    let listed: Vec<&str> = hashes.iter().map(String::as_str).collect();
    let none = section(&report(&folder, &out), GDPR12).to_owned();
    trust(&folder, repository.path(), Some(&approved_context), &listed);
    let counted = report(&folder, &out);
    let gdpr12 = section(&counted, GDPR12);
    assert!(gdpr12.contains("- **legal**: satisfied"), "{gdpr12}");
    assert!(gdpr12.contains("risk accepted by Ops lead"), "{gdpr12}");
    let (evaluation, _) = exported(&folder, "gdpr-12");
    let mut sorted = hashes.clone();
    sorted.sort();
    assert_eq!(
        evaluation["basis"]["approved_decision_hashes"],
        serde_json::json!(sorted)
    );

    for (name, content) in &kinds {
        record(&folder, name, &content.replace("by: Dana", "by: Mallory"));
    }
    let tampered = report(&folder, &out);
    assert_eq!(section(&tampered, GDPR12), none);
    let records = section(&tampered, RECORDS);
    for ((name, _), old) in kinds.iter().zip(&hashes) {
        let new = record_hash(&folder, name);
        let name = name.replace('.', "\\.");
        assert!(
            records.contains(&format!("{name}, record {new}. Its hash is not in trusted")),
            "{name} not unapproved in {records}"
        );
        assert!(
            records.contains(&format!("**Missing**: the approved hash {old} in trusted")),
            "{old} not missing in {records}"
        );
    }
    let (evaluation, _) = exported(&folder, "gdpr-12");
    assert_eq!(
        evaluation["basis"]["approved_decision_hashes"],
        serde_json::json!([])
    );

    // A repository cannot approve a record: its setting is ignored and
    // reported.
    let new = record_hash(&folder, "judgement.yaml");
    std::fs::write(
        repository.path().join(".appintel.toml"),
        format!("approved_decision_hashes = [\"{new}\"]\n"),
    )
    .unwrap();
    let (code, _, stderr) = run(&folder, &["report", out.to_str().unwrap()]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    assert!(
        stderr.contains("warning: ignored repository setting approved_decision_hashes"),
        "{stderr}"
    );
    let ignored = std::fs::read_to_string(&out).unwrap();
    assert_eq!(section(&ignored, GDPR12), none);
}

#[test]
fn every_ingested_record_is_stored_redacted_under_its_hash_and_outlives_an_edit() {
    use appintel_store::KnowledgeStore;
    let stripe = concat!("sk_", "live_51CanaryDecisionAbc123XyZ9");
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let content = JUDGEMENT.replace(
        "rationale: The measures",
        &format!("rationale: Key {stripe} rotated. The measures"),
    );
    record(&folder, "security.yaml", &content);
    let hash = record_hash(&folder, "security.yaml");
    // Edited afterwards: the first version stays held under its hash.
    record(&folder, "security.yaml", JUDGEMENT);
    let edited = record_hash(&folder, "security.yaml");

    let (code, json, stderr) = run(&folder, &["export"]);
    assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
    let document: appintel_export::Document = serde_json::from_str(&json).unwrap();
    let key = &document.run.snapshot.repository;
    let store = SqliteStore::open(folder.path().unwrap()).unwrap();
    for hash in [&hash, &edited] {
        let stored = store.decision_record(key, hash).unwrap().expect("stored");
        assert_eq!(&appintel_model::content_sha256(stored.as_bytes()), hash);
        assert!(!stored.contains(stripe), "{stored}");
    }
    let stored = store.decision_record(key, &hash).unwrap().unwrap();
    assert!(
        stored.contains("<redacted:stripe-access-token>"),
        "{stored}"
    );
}

/// The owner's condition for the store migration of #178 (014, then 015):
/// a store from before it keeps its approved context version and its
/// decision records. Its kept results are evaluated again, with the approved
/// version (held only by the store once its file is edited) and every
/// approved judgement, risk acceptance and manual verification still
/// applied, and the approval state unchanged.
#[test]
fn a_store_from_before_migration_014_keeps_approved_context_and_human_decisions() {
    let platform = tempfile::tempdir().unwrap();
    let repository = tempfile::tempdir().unwrap();
    let folder = declared_shop(platform.path(), repository.path());
    let approved_context = version(&folder);
    let mut hashes = Vec::new();
    for (name, content) in [
        ("judgement.yaml", JUDGEMENT.to_owned()),
        ("acceptance.yaml", risk_acceptance("gdpr-12", "2999-12-31")),
        (
            "verification.yaml",
            manual_verification("personal_data_signal"),
        ),
    ] {
        record(&folder, name, &content);
        hashes.push(record_hash(&folder, name));
    }
    let listed: Vec<&str> = hashes.iter().map(String::as_str).collect();
    trust(&folder, repository.path(), Some(&approved_context), &listed);
    std::fs::write(declarations_path(&folder), "scope:\n  applies: true\n").unwrap();

    let export = || {
        let (code, json, stderr) = run(&folder, &["export"]);
        assert_eq!(code, ExitCode::SUCCESS, "{stderr}");
        json
    };
    let before = export();
    let kept_status = status(&folder);
    assert!(kept_status.contains("(reused)"), "{kept_status}");
    let db = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
    let held = |db: &rusqlite::Connection| -> Vec<String> {
        let mut rows = Vec::new();
        for table in ["context_version", "declaration_item", "decision_record"] {
            let mut query = db
                .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
                .unwrap();
            let columns = query.column_count();
            let found = query
                .query_map([], |row| {
                    (0..columns)
                        .map(|i| row.get::<_, String>(i))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap();
            for row in found {
                rows.push(format!("{table}: {}", row.unwrap().join(" | ")));
            }
        }
        rows
    };
    let stored = held(&db);
    assert_eq!(
        stored
            .iter()
            .filter(|r| r.starts_with("decision_record"))
            .count(),
        3,
        "{stored:#?}"
    );
    // The store as M3 left it: schema version 13, no derived claims.
    db.execute_batch(
        "ALTER TABLE evaluation_basis DROP COLUMN derived;
        ALTER TABLE index_entry ADD COLUMN legacy INTEGER NOT NULL DEFAULT 0;
        PRAGMA user_version = 13;",
    )
    .unwrap();
    drop(db);

    // Opened by this build, before anything ingests the files again: every
    // version, item and record is still held.
    drop(SqliteStore::open(folder.path().unwrap()).unwrap());
    let db = rusqlite::Connection::open(folder.path().unwrap().join("knowledge.sqlite3")).unwrap();
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert!(version > 13, "not migrated: {version}");
    assert_eq!(held(&db), stored);
    // Evaluated again, the approval state as it was.
    let migrated = status(&folder);
    assert_eq!(migrated, kept_status.replace("(reused)", "(evaluated)"));
    assert_eq!(held(&db), stored);
    let after = export();
    assert_eq!(after, before);
    let (evaluation, gdpr_12) = exported(&folder, "gdpr-12");
    assert_eq!(
        evaluation["basis"]["approved_context_hash"],
        approved_context
    );
    hashes.sort();
    assert_eq!(
        evaluation["basis"]["approved_decision_hashes"],
        serde_json::json!(hashes)
    );
    let legal = &gdpr_12["facets"]["legal"];
    assert_eq!(legal["value"], "satisfied", "{legal:#}");
    assert!(
        (legal["coverage"]["statement"].as_str().unwrap()).contains("by the user's judgement"),
        "{legal:#}"
    );
    let technical = &gdpr_12["facets"]["technical"];
    assert_eq!(
        technical["risk_acceptances"][0]["owner"], "Ops lead",
        "{technical:#}"
    );
    let (_, gdpr_6) = exported(&folder, "gdpr-6");
    assert_eq!(
        gdpr_6["facets"]["documentation"]["value"], "satisfied",
        "the approved context version is applied: {gdpr_6:#}"
    );
}
