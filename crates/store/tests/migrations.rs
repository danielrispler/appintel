use appintel_model::Locator;
use appintel_store::{IndexEntry, KnowledgeStore, Snapshot, SqliteStore};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use tempfile::tempdir;

#[test]
fn opening_an_empty_database_migrates_once_and_preserves_records() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    drop(SqliteStore::open(&path).unwrap());
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let version: u32 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 16);
    db.execute(
        "INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'abc')",
        [],
    )
    .unwrap();
    drop(db);
    drop(SqliteStore::open(&path).unwrap());
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let snapshot: String = db
        .query_row("SELECT snapshot FROM manifest", [], |r| r.get(0))
        .unwrap();
    assert_eq!(snapshot, "abc");
}

#[test]
fn a_newer_schema_is_refused_without_downgrading_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    db.execute_batch("PRAGMA user_version = 42").unwrap();
    let error = SqliteStore::open(&path)
        .err()
        .expect("refuse a future schema");
    assert!(error.to_string().contains("42"), "{error}");
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
            .unwrap(),
        42
    );
}

#[test]
fn failed_migration_rolls_back_ddl_and_schema_version() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    // Simulate a DDL failure after the first CREATE TABLE has succeeded.
    db.execute_batch("CREATE TABLE unit_version (existing TEXT)")
        .unwrap();
    assert!(SqliteStore::open(&path).is_err());
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 0);
    assert!(db.prepare("SELECT * FROM manifest").is_err());
    assert!(db.prepare("SELECT existing FROM unit_version").is_ok());
}

#[test]
#[cfg(target_os = "macos")]
fn an_open_store_has_no_tcp_socket() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let _store = SqliteStore::open(&path).unwrap();
    let files = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-p", &std::process::id().to_string(), "-Ftn"])
        .output()
        .unwrap();
    assert!(
        files.status.success(),
        "{}",
        String::from_utf8_lossy(&files.stderr)
    );
    let entries = String::from_utf8(files.stdout).unwrap();
    // Positive control: lsof could actually inspect this process and its open store.
    let database = format!("n{}", path.join("knowledge.sqlite3").display());
    assert!(entries.lines().any(|entry| entry == database));
    assert!(
        !entries
            .lines()
            .any(|entry| matches!(entry, "tIPv4" | "tIPv6"))
    );
}

#[test]
fn a_reader_can_open_a_current_schema_while_another_connection_is_writing() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    drop(SqliteStore::open(&path).unwrap());
    let writer = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE; INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'pending');").unwrap();
    SqliteStore::open(&path).unwrap();
}

/// A real M1 store: schema version 3, every record keyed by the repository's
/// absolute path (#122). It is refused with instructions to delete it, never
/// re-keyed, and the message names the store file.
#[test]
fn a_store_written_by_m1_is_refused_with_instructions() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    write_m1_store(&path);

    let error = SqliteStore::open(&path)
        .err()
        .expect("an M1 store is refused");
    let message = error.to_string();
    assert!(
        message.contains("written by AppIntel M1")
            && message.contains(&path.join("knowledge.sqlite3").display().to_string())
            && message.contains("analyze again"),
        "{message}"
    );
    assert!(!message.contains("/Users/someone/shop"), "{message}");
}

/// The M1 build must still open a store this build refused: refusal leaves
/// the file exactly as M1 wrote it, at schema version 3.
#[test]
fn a_refused_m1_store_is_left_as_m1_wrote_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    write_m1_store(&path);
    let before = std::fs::read(path.join("knowledge.sqlite3")).unwrap();

    assert!(SqliteStore::open(&path).is_err());

    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 3);
    assert!(db.prepare("SELECT * FROM basis_input").is_err());
    drop(db);
    assert!(std::fs::read(path.join("knowledge.sqlite3")).unwrap() == before);
}

/// Writes a store as M1 left it: WAL mode, schema version 3, and records
/// keyed by the repository's absolute path.
fn write_m1_store(path: &std::path::Path) {
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    db.query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0))
        .unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 3;
        INSERT INTO manifest (repository, snapshot) VALUES ('/Users/someone/shop', 'working:abc');
        INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
            VALUES ('m1-run', '/Users/someone/shop', 'working:abc', '2026-12-10T10:00:00Z',
                'appintel-extractor-ts/0.1.1');
        INSERT INTO cached_result (repository, input_fingerprint, result)
            VALUES ('/Users/someone/shop', 'f', '[]');",
    )
    .unwrap();
}

/// Migration 005 (#121): a store at version 4, keyed by natural keys as M2
/// writes them, gains support levels, and its runs' coverage reads back with
/// none.
#[test]
fn a_version_4_store_gains_support_levels_and_its_coverage_reads_back() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 4;
        INSERT INTO manifest (repository, snapshot) VALUES ('local:shop-0123456789abcdef', 'working:abc');
        INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
            VALUES ('m2-run', 'local:shop-0123456789abcdef', 'working:abc', '2026-12-10T10:00:00Z',
                'appintel-extractor-ts/0.1.2');
        INSERT INTO coverage (run_id, component, status, detail)
            VALUES ('m2-run', 'extractor', 'completed', '');
        INSERT INTO coverage_unit (run_id, component, status, unit_path)
            VALUES ('m2-run', 'extractor', 'parsed', 'app/route.ts');
        INSERT INTO coverage_count (run_id, component, name, value)
            VALUES ('m2-run', 'extractor', 'facts', 7);",
    )
    .unwrap();
    drop(db);

    let store = SqliteStore::open(&path).unwrap();
    let run = store.run("m2-run").unwrap().expect("the run reads back");
    let coverage = &run.coverage["extractor"];
    assert_eq!(coverage.status, "completed");
    assert_eq!(
        coverage.units,
        BTreeMap::from([("parsed".into(), BTreeSet::from(["app/route.ts".into()]))])
    );
    assert_eq!(coverage.counts, BTreeMap::from([("facts".into(), 7)]));
    assert!(coverage.support.is_empty());
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 16);
}

/// Migration 006 (#127): a store at version 5 gains the structural index, and
/// its existing snapshot can be indexed and queried.
#[test]
fn a_version_5_store_gains_the_structural_index() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 5;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');",
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    let snapshot = Snapshot {
        repository: "shop".into(),
        revision: "working:abc".into(),
    };
    let entry = IndexEntry::Definition {
        symbol: "saveUser".into(),
        kind: "function".into(),
        at: Locator::from_source("users.ts", "function saveUser() {}", 9..17).unwrap(),
    };
    let index = appintel_store::IndexOf {
        snapshot: &snapshot,
        input_set: "x",
    };
    store
        .write_index(index, std::slice::from_ref(&entry))
        .unwrap();
    assert_eq!(store.index_symbol(index, "saveUser").unwrap(), [entry]);
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 16);
    // The schema refuses an entry that is neither a definition, an import nor a call.
    assert!(
        db.execute(
            "INSERT INTO index_entry (repository, snapshot, ordinal, entry, path, target, locator)
            VALUES ('shop', 'working:abc', 9, 'claim', 'users.ts', 'x', '{}')",
            [],
        )
        .is_err()
    );
}

/// Migration 007 (#142): a store at version 6 gains results per basis for
/// its existing snapshot.
#[test]
fn a_version_6_store_gains_results_per_basis() {
    use appintel_store::{Basis, Evaluation};

    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 6;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');",
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    let basis = Basis {
        snapshot: Snapshot {
            repository: "shop".into(),
            revision: "working:abc".into(),
        },
        analysis_inputs: BTreeSet::new(),
        approved_context_hash: None,
        scope: appintel_store::EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0.1.0+abc".into(),
        evaluation_code: "code".into(),
        catalogue_hash: "cat".into(),
        stale_catalogue_entries: BTreeSet::new(),
    };
    let evaluation = Evaluation {
        basis_id: basis.id(),
        basis: basis.clone(),
        requirements: vec![],
        declarations: vec![],
        questions: vec![],
        derived: vec![],
    };
    store.record_evaluation(&evaluation).unwrap();
    assert_eq!(store.evaluation(&basis).unwrap(), Some(evaluation));
}

/// Migration 008 (#145): a store at version 7 opens and gains
/// business-context versions. Its kept results have no derived claims, so
/// since migration 014 (#178) they are evaluated again, not read back.
#[test]
fn a_version_7_store_keeps_its_results_and_gains_context_versions() {
    use appintel_store::Basis;

    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let basis = Basis {
        snapshot: Snapshot {
            repository: "shop".into(),
            revision: "working:abc".into(),
        },
        analysis_inputs: BTreeSet::new(),
        approved_context_hash: None,
        scope: appintel_store::EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0.1.0+abc".into(),
        evaluation_code: "code".into(),
        catalogue_hash: "cat".into(),
        stale_catalogue_entries: BTreeSet::new(),
    };
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 7;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');",
    )
    .unwrap();
    db.execute(
        "INSERT INTO evaluation_basis (repository, basis_id, snapshot, basis)
        VALUES ('shop', ?1, 'working:abc', ?2)",
        [basis.id(), serde_json::to_string(&basis).unwrap()],
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.evaluation(&basis).unwrap(), None);
    store
        .record_context_version("shop", "v1", &[("i1".into(), "{}".into())])
        .unwrap();
    assert_eq!(
        store.context_manifest("shop", "v1").unwrap(),
        Some(vec!["i1".to_owned()])
    );
}

#[test]
fn a_version_8_store_keeps_its_context_versions_and_gains_decision_records() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
        include_str!("../migrations/008_business_context.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 8;
        INSERT INTO declaration_item (repository, item_hash, content) VALUES ('shop', 'i1', '{}');
        INSERT INTO context_version (repository, version_hash, items) VALUES ('shop', 'v1', '[\"i1\"]');",
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    assert_eq!(
        store.context_manifest("shop", "v1").unwrap(),
        Some(vec!["i1".to_owned()])
    );
    assert_eq!(
        store.declaration_item("shop", "i1").unwrap().as_deref(),
        Some("{}")
    );
    assert_eq!(store.decision_record("shop", "d1").unwrap(), None);
    store
        .record_decision_records("shop", &[("d1".into(), "{}".into())])
        .unwrap();
    assert_eq!(
        store.decision_record("shop", "d1").unwrap().as_deref(),
        Some("{}")
    );
}

/// Migration 016 (#169): a broad run interrupted under version 11 left its
/// index in place of the completed scoped run's, and migration 012 gives those
/// rows the scoped run's input set. They are dropped, and the scoped run no
/// longer counts as having its own inputs, so it is analysed again.
#[test]
fn a_version_11_stores_index_and_the_runs_resting_on_it_are_dropped() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
        include_str!("../migrations/008_business_context.sql"),
        include_str!("../migrations/009_decision_records.sql"),
        include_str!("../migrations/010_question_identity.sql"),
        include_str!("../migrations/011_run_inputs.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    let at = Locator::from_source("users.ts", "function saveUser() {}", 9..17).unwrap();
    db.execute_batch(
        "PRAGMA user_version = 11;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');
        INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
            VALUES ('scoped', 'shop', 'working:abc', '2026-12-10T10:00:00Z', 'x');
        INSERT INTO run_input (run_id, kind, input_key, input_version)
            VALUES ('scoped', 'extractor_input_set', 'appintel-extractor-ts', 'X1');
        INSERT INTO basis_input (repository, snapshot, kind, input_key, input_version)
            VALUES ('shop', 'working:abc', 'extractor_input_set', 'appintel-extractor-ts', 'X1');",
    )
    .unwrap();
    db.execute(
        "INSERT INTO index_entry (repository, snapshot, ordinal, entry, path, symbol,
            definition_kind, target, locator)
        VALUES ('shop', 'working:abc', 0, 'definition', 'users.ts', 'saveUser', 'function',
            NULL, ?1)",
        [serde_json::to_string(&at).unwrap()],
    )
    .unwrap();
    drop(db);

    let store = SqliteStore::open(&path).unwrap();
    let snapshot = Snapshot {
        repository: "shop".into(),
        revision: "working:abc".into(),
    };
    let index = appintel_store::IndexOf {
        snapshot: &snapshot,
        input_set: "X1",
    };
    assert_eq!(store.index_symbol(index, "saveUser").unwrap(), []);
    assert!(store.run_inputs("scoped").unwrap().is_empty());
    assert!(store.run("scoped").unwrap().is_some());
}

/// Migration 016 (#169): of a version 13 store's runs, the one whose index an
/// analysis wrote since migration 013 keeps it and its inputs. The ones whose
/// index is legacy, or was replaced before migration 012, lose both.
#[test]
fn a_version_13_store_keeps_only_the_indexes_written_since_and_their_runs_inputs() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
        include_str!("../migrations/008_business_context.sql"),
        include_str!("../migrations/009_decision_records.sql"),
        include_str!("../migrations/010_question_identity.sql"),
        include_str!("../migrations/011_run_inputs.sql"),
        include_str!("../migrations/012_index_per_input_set.sql"),
        include_str!("../migrations/013_legacy_index.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    let at = Locator::from_source("users.ts", "function saveUser() {}", 9..17).unwrap();
    db.execute_batch(
        "PRAGMA user_version = 13;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');",
    )
    .unwrap();
    for (run, input_set) in [("legacy", "X1"), ("current", "X2"), ("replaced", "X3")] {
        db.execute(
            "INSERT INTO analysis_run (run_id, repository, snapshot, started_at,
                analyser_fingerprint)
            VALUES (?1, 'shop', 'working:abc', '2026-12-10T10:00:00Z', 'x')",
            [run],
        )
        .unwrap();
        for (kind, version) in [("extractor_input_set", input_set), ("engine", "2.1.0")] {
            db.execute(
                "INSERT INTO run_input (run_id, kind, input_key, input_version)
                VALUES (?1, ?2, 'key', ?3)",
                [run, kind, version],
            )
            .unwrap();
        }
    }
    for (input_set, legacy) in [("X1", "1"), ("X2", "0")] {
        db.execute(
            "INSERT INTO index_entry (repository, snapshot, input_set, ordinal, entry, path,
                symbol, definition_kind, target, locator, legacy)
            VALUES ('shop', 'working:abc', ?1, 0, 'definition', 'users.ts', 'saveUser',
                'function', NULL, ?2, CAST(?3 AS INTEGER))",
            [input_set, &serde_json::to_string(&at).unwrap(), legacy],
        )
        .unwrap();
    }
    drop(db);

    let store = SqliteStore::open(&path).unwrap();
    let snapshot = Snapshot {
        repository: "shop".into(),
        revision: "working:abc".into(),
    };
    let kept = |run: &str, input_set: &str| {
        let index = appintel_store::IndexOf {
            snapshot: &snapshot,
            input_set,
        };
        (
            store.run_inputs(run).unwrap().len(),
            store.index_symbol(index, "saveUser").unwrap().len(),
        )
    };
    assert_eq!(kept("legacy", "X1"), (0, 0));
    assert_eq!(kept("current", "X2"), (2, 1));
    assert_eq!(kept("replaced", "X3"), (0, 0));
}

/// Migration 010 (#161): an open question an M2 store holds (schema version
/// 6, raised for an unconfirmed flow) still reads, with its run-independent
/// identity, the kind M2 raised and that kind's answer schema.
#[test]
fn an_m2_stores_open_questions_read_with_identity_kind_and_answer_schema() {
    use appintel_store::{AnswerSchema, QuestionKind};

    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 6;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');
        INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
            VALUES ('m2-run', 'shop', 'working:abc', '2026-12-10T10:00:00Z', 'x');
        INSERT INTO entity (run_id, natural_key, kind) VALUES ('m2-run', 'flow:a|b|c', 'flow');
        INSERT INTO open_question (run_id, claim_type, subject, scope, reason)
            VALUES ('m2-run', 'data_reaches', 'flow:a|b|c', 'code', 'engine_incomplete');",
    )
    .unwrap();
    drop(db);

    let store = SqliteStore::open(&path).unwrap();
    let run = store.run("m2-run").unwrap().expect("the run reads back");
    let question = run.questions.first().expect("the question reads back");
    assert_eq!(question.id(), "question:data_reaches/flow:a|b|c@code");
    assert_eq!(question.reason, "engine_incomplete");
    assert_eq!(question.kind, QuestionKind::UnconfirmedFlow);
    assert_eq!(question.answer, AnswerSchema::YesNoWithReference);
    assert!(question.ordering.risk.is_empty());
    assert!(question.ordering.dependent_requirements.is_empty());
    assert_eq!(question.ordering.development_impact, 0);
    assert_eq!(question.ordering.blocked_decisions, 0);
}

/// Migration 014 (#178): results an M3 store (version 13) kept have no
/// derived claims, so they are not read back as kept and are evaluated
/// again; an evaluation recorded after it keeps the claims it derived, with
/// their evidence and its origin.
#[test]
fn an_m3_stores_results_are_evaluated_again_and_new_ones_keep_their_derived_claims() {
    use appintel_model::Origin;
    use appintel_store::{Basis, Claim, ClaimTarget, Evaluation, Evidence};

    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let snapshot = Snapshot {
        repository: "shop".into(),
        revision: "working:abc".into(),
    };
    let basis = |code: &str| Basis {
        snapshot: snapshot.clone(),
        analysis_inputs: BTreeSet::new(),
        approved_context_hash: None,
        scope: appintel_store::EvaluationScope::Official,
        approved_decision_hashes: BTreeSet::new(),
        pack_version: "0.1.0+abc".into(),
        evaluation_code: code.into(),
        catalogue_hash: "cat".into(),
        stale_catalogue_entries: BTreeSet::new(),
    };
    let m3 = basis("m3");
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
        include_str!("../migrations/008_business_context.sql"),
        include_str!("../migrations/009_decision_records.sql"),
        include_str!("../migrations/010_question_identity.sql"),
        include_str!("../migrations/011_run_inputs.sql"),
        include_str!("../migrations/012_index_per_input_set.sql"),
        include_str!("../migrations/013_legacy_index.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    db.execute_batch(
        "PRAGMA user_version = 13;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');",
    )
    .unwrap();
    db.execute(
        "INSERT INTO evaluation_basis (repository, basis_id, snapshot, basis, declarations,
            questions)
        VALUES ('shop', ?1, 'working:abc', ?2, '[]', '[]')",
        [m3.id(), serde_json::to_string(&m3).unwrap()],
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.evaluation(&m3).unwrap(), None);

    let current = basis("current");
    let at = Locator::from_source("prisma/schema.prisma", "email String", 0..5).unwrap();
    let evaluation = Evaluation {
        basis_id: current.id(),
        basis: current.clone(),
        requirements: vec![],
        declarations: vec![],
        questions: vec![],
        derived: vec![Claim {
            subject: "data_field:shop/prisma/User/$.email".into(),
            predicate: "personal_data_signal".into(),
            target: ClaimTarget::Value("user.contact.email".into()),
            scope: "code".into(),
            standing: "supported".into(),
            confidence: "medium".into(),
            units: BTreeSet::new(),
            inputs: BTreeSet::new(),
            evidence: vec![Evidence {
                origin: Origin::StaticObservation,
                role: "supports".into(),
                source: snapshot.clone(),
                locator: at.into(),
            }],
            verification: vec![],
        }],
    };
    store.record_evaluation(&evaluation).unwrap();
    assert_eq!(store.evaluation(&current).unwrap(), Some(evaluation));
}

/// Migration 015 (#182): flow evidence may hold the roles `source` and
/// `sink`. A version 13 store (migrations 014 and 015 run on open) keeps its
/// evidence rows and their "supports" role, and a run with the new roles
/// records and reads back.
#[test]
fn a_version_13_store_keeps_its_evidence_and_accepts_flow_end_roles() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    for ddl in [
        include_str!("../migrations/001_knowledge.sql"),
        include_str!("../migrations/002_coverage_and_questions.sql"),
        include_str!("../migrations/003_cached_results.sql"),
        include_str!("../migrations/004_basis_inputs.sql"),
        include_str!("../migrations/005_coverage_support.sql"),
        include_str!("../migrations/006_structural_index.sql"),
        include_str!("../migrations/007_results_per_basis.sql"),
        include_str!("../migrations/008_business_context.sql"),
        include_str!("../migrations/009_decision_records.sql"),
        include_str!("../migrations/010_question_identity.sql"),
        include_str!("../migrations/011_run_inputs.sql"),
        include_str!("../migrations/012_index_per_input_set.sql"),
        include_str!("../migrations/013_legacy_index.sql"),
    ] {
        db.execute_batch(ddl).unwrap();
    }
    let at = Locator::from_source("app/route.ts", "export function POST() {}", 16..20).unwrap();
    db.execute_batch(
        "PRAGMA user_version = 13;
        INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'working:abc');
        INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
            VALUES ('m3-run', 'shop', 'working:abc', '2026-12-10T10:00:00Z', 'x');
        INSERT INTO entity (run_id, natural_key, kind) VALUES ('m3-run', 'flow:a|b|c', 'flow');
        INSERT INTO entity (run_id, natural_key, kind) VALUES ('m3-run', 'sink:c', 'sink_site');
        INSERT INTO claim (run_id, claim_no, subject, predicate, object_key, scope, standing,
            confidence)
            VALUES ('m3-run', 0, 'flow:a|b|c', 'data_reaches', 'sink:c', 'code', 'supported',
                'medium');",
    )
    .unwrap();
    db.execute(
        "INSERT INTO evidence (run_id, claim_no, ordinal, origin, role, repository, snapshot,
            locator)
        VALUES ('m3-run', 0, 0, 'static_observation', 'supports', 'shop', 'working:abc', ?1)",
        [serde_json::to_string(&appintel_model::EvidenceLocator::from(at)).unwrap()],
    )
    .unwrap();
    drop(db);

    let mut store = SqliteStore::open(&path).unwrap();
    let old = store.run("m3-run").unwrap().expect("the run reads back");
    let roles = |run: &appintel_store::Run| -> Vec<String> {
        run.claims[0]
            .evidence
            .iter()
            .map(|e| e.role.clone())
            .collect()
    };
    assert_eq!(roles(&old), ["supports"]);
    let mut new = old.clone();
    new.id = "m0-run".into();
    let step = new.claims[0].evidence[0].clone();
    new.claims[0].evidence = ["source", "supports", "sink"]
        .map(|role| appintel_store::Evidence {
            role: role.into(),
            ..step.clone()
        })
        .to_vec();
    store.record_run(&new).unwrap();
    assert_eq!(
        roles(&store.run("m0-run").unwrap().unwrap()),
        ["source", "supports", "sink"]
    );
}
