//! Local persistence and graph projection of the knowledge model.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

mod evaluation;
mod index;
mod manifest;
mod projection;
mod records;
mod run;
pub use projection::*;
pub use records::*;

use appintel_model::FunctionKey;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};

/// A commit or working state in one repository.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub repository: String,
    pub revision: String,
}

/// Repository-relative unit paths and their content hashes.
pub type Manifest = BTreeMap<String, String>;

pub trait KnowledgeStore {
    /// Append a completed run and its records in one transaction.
    fn record_run(&mut self, run: &Run) -> Result<(), StoreError>;
    fn run(&self, id: &str) -> Result<Option<Run>, StoreError>;
    /// The repository's run with the latest start time.
    fn latest_run(&self, repository: &str) -> Result<Option<Run>, StoreError>;

    /// Pass the first parent's revision to store a delta, or None for a checkpoint.
    fn write_manifest(
        &mut self,
        snapshot: &Snapshot,
        units: &Manifest,
        base: Option<&str>,
    ) -> Result<(), StoreError>;
    fn manifest(&self, snapshot: &Snapshot) -> Result<Option<Manifest>, StoreError>;

    /// Record input versions computed for, or selected by, the snapshot's basis, such as
    /// an engine input set (model section 6). Each replaces the version the basis held
    /// for the same kind and key: the basis holds the one computed last (#118), so
    /// claims resting on a replaced version stop being visible there. Kinds and keys
    /// not passed keep their versions; recording the same version again changes nothing.
    fn record_basis_inputs(
        &mut self,
        snapshot: &Snapshot,
        inputs: &BTreeSet<InputVersion>,
    ) -> Result<(), StoreError>;
    /// The input versions the snapshot's basis holds.
    fn basis_inputs(&self, snapshot: &Snapshot) -> Result<BTreeSet<InputVersion>, StoreError>;
    /// Append a completed run with the input versions it was computed with,
    /// in one transaction: the run's own inputs, which another run of its
    /// snapshot cannot replace, and its snapshot's basis inputs, replaced as
    /// `record_basis_inputs` replaces them. No reader sees the run without
    /// its inputs.
    fn record_run_with_inputs(
        &mut self,
        run: &Run,
        inputs: &BTreeSet<InputVersion>,
    ) -> Result<(), StoreError>;
    /// The input versions recorded for the run; empty for a run recorded
    /// before they were kept (or with `record_run`).
    fn run_inputs(&self, run_id: &str) -> Result<BTreeSet<InputVersion>, StoreError>;

    /// Keep an evaluation's results under its basis, in one transaction,
    /// replacing any kept for the same basis. The snapshot's manifest must exist.
    fn record_evaluation(&mut self, evaluation: &Evaluation) -> Result<(), StoreError>;
    /// The results kept for `basis`, if it was evaluated.
    fn evaluation(&self, basis: &Basis) -> Result<Option<Evaluation>, StoreError>;

    /// Keep one ingested business-context version (`business-context.md`
    /// section 5), in one transaction: each item's redacted content under its
    /// item hash, and the version's item hashes, in the given order, under
    /// `version`. Recording a version or an item again changes nothing.
    fn record_context_version(
        &mut self,
        repository: &str,
        version: &str,
        items: &[(String, String)],
    ) -> Result<(), StoreError>;
    /// The item hashes of a kept context version, if it is held.
    fn context_manifest(
        &self,
        repository: &str,
        version: &str,
    ) -> Result<Option<Vec<String>>, StoreError>;
    /// A kept declaration item's redacted content, if it is held.
    fn declaration_item(
        &self,
        repository: &str,
        item_hash: &str,
    ) -> Result<Option<String>, StoreError>;
    /// Keep decision records' redacted content under their hashes, in one
    /// transaction. A record already kept is unchanged.
    fn record_decision_records(
        &mut self,
        repository: &str,
        records: &[(String, String)],
    ) -> Result<(), StoreError>;
    /// A kept decision record's redacted content, if it is held.
    fn decision_record(
        &self,
        repository: &str,
        record_hash: &str,
    ) -> Result<Option<String>, StoreError>;

    /// The result kept under `input_fingerprint`, the hash of everything it read.
    fn cached(
        &self,
        repository: &str,
        input_fingerprint: &str,
    ) -> Result<Option<String>, StoreError>;
    /// Keep results by input fingerprint, in one transaction. A result
    /// already kept under the same fingerprint is replaced.
    fn cache(&mut self, repository: &str, results: &[(String, String)]) -> Result<(), StoreError>;

    /// Replace the structural index (model section 5) of the snapshot under
    /// the extractor input set with `entries`, in one transaction. The
    /// snapshot's manifest must exist; the index is kept as long as it is.
    /// Pass only redacted extractor output.
    fn write_index(&mut self, index: IndexOf, entries: &[IndexEntry]) -> Result<(), StoreError>;
    /// Whether the index holds rows from before it was kept per input set
    /// (migration 013): legacy data, which may be another run's.
    fn index_is_legacy(&self, index: IndexOf) -> Result<bool, StoreError>;
    /// The definitions whose dotted symbol path is `symbol`, in any file.
    fn index_symbol(&self, index: IndexOf, symbol: &str) -> Result<Vec<IndexEntry>, StoreError>;
    /// Every entry located in the repository-relative file `path`.
    fn index_file(&self, index: IndexOf, path: &str) -> Result<Vec<IndexEntry>, StoreError>;
    /// The calls whose target is `function`. A call the extractor could not
    /// resolve names no target, so it is nobody's caller.
    fn callers(
        &self,
        index: IndexOf,
        function: &FunctionKey,
    ) -> Result<Vec<IndexEntry>, StoreError>;
    /// The calls made inside `function`, outside any function nested in it.
    fn callees(
        &self,
        index: IndexOf,
        function: &FunctionKey,
    ) -> Result<Vec<IndexEntry>, StoreError>;

    /// Whether `to` is reachable from `from` through resolved calls, searching
    /// breadth first through calls whose target names a function in the
    /// repository. Calls the extractor could not resolve are not followed: the
    /// ones in the functions searched are reported, since any of them may hide
    /// a path. The search stops at the first path, so the calls of functions
    /// beyond it stay unread. No path with no unresolved call is a decided no;
    /// with one it is undecided.
    fn reachable(
        &self,
        index: IndexOf,
        from: &FunctionKey,
        to: &FunctionKey,
    ) -> Result<Reachability, StoreError> {
        let name = |function: &FunctionKey| format!("repo:{}#{}", function.path, function.symbol);
        let goal = name(to);
        let mut seen = BTreeSet::from([name(from)]);
        let mut queue = std::collections::VecDeque::from([(from.clone(), Vec::new())]);
        let mut unresolved = Vec::new();
        while let Some((function, path)) = queue.pop_front() {
            if name(&function) == goal {
                return Ok(Reachability {
                    path: Some(path),
                    unresolved,
                });
            }
            for entry in self.callees(index, &function)? {
                let IndexEntry::Call { target, .. } = &entry else {
                    continue;
                };
                if target == "unresolved" {
                    unresolved.push(entry);
                } else if let Some((file, symbol)) = target
                    .strip_prefix("repo:")
                    .and_then(|rest| rest.split_once('#'))
                    && seen.insert(target.clone())
                {
                    let next_function = FunctionKey {
                        repo: function.repo.clone(),
                        path: file.into(),
                        symbol: symbol.into(),
                    };
                    let mut next = path.clone();
                    next.push(entry);
                    queue.push_back((next_function, next));
                }
            }
        }
        Ok(Reachability {
            path: None,
            unresolved,
        })
    }
}

/// Which structural index: a snapshot's, as one extractor input set (the
/// extraction cache key, which holds the analysis scope) indexed it. Runs of
/// one snapshot under different scopes index different files.
#[derive(Debug, Clone, Copy)]
pub struct IndexOf<'a> {
    pub snapshot: &'a Snapshot,
    pub input_set: &'a str,
}

/// The answer to [`KnowledgeStore::reachable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reachability {
    /// The calls from the start to the target, in order. `None` when the
    /// target is not reachable through resolved calls.
    pub path: Option<Vec<IndexEntry>>,
    /// The unresolved calls in the functions searched, in search order.
    pub unresolved: Vec<IndexEntry>,
}

impl KnowledgeStore for SqliteStore {
    fn record_run(&mut self, run: &Run) -> Result<(), StoreError> {
        run::write(&mut self.connection, run)
    }

    fn run(&self, id: &str) -> Result<Option<Run>, StoreError> {
        run::read(&self.connection, id)
    }

    fn latest_run(&self, repository: &str) -> Result<Option<Run>, StoreError> {
        run::latest(&self.connection, repository)
    }

    fn write_manifest(
        &mut self,
        snapshot: &Snapshot,
        units: &Manifest,
        base: Option<&str>,
    ) -> Result<(), StoreError> {
        manifest::write(&mut self.connection, snapshot, units, base)
    }

    fn manifest(&self, snapshot: &Snapshot) -> Result<Option<Manifest>, StoreError> {
        manifest::read(&self.connection, snapshot)
    }

    fn record_basis_inputs(
        &mut self,
        snapshot: &Snapshot,
        inputs: &BTreeSet<InputVersion>,
    ) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        replace_basis_inputs(&tx, snapshot, inputs)?;
        tx.commit()?;
        Ok(())
    }

    fn basis_inputs(&self, snapshot: &Snapshot) -> Result<BTreeSet<InputVersion>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT kind, input_key, input_version FROM basis_input
            WHERE repository = $1 AND snapshot = $2",
        )?;
        let inputs = statement
            .query_map([&snapshot.repository, &snapshot.revision], |r| {
                Ok(InputVersion {
                    kind: r.get(0)?,
                    key: r.get(1)?,
                    version: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(inputs)
    }

    fn record_run_with_inputs(
        &mut self,
        run: &Run,
        inputs: &BTreeSet<InputVersion>,
    ) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        run::write_in(&tx, run)?;
        for input in inputs {
            tx.prepare_cached(
                "INSERT OR IGNORE INTO run_input (run_id, kind, input_key, input_version)
                VALUES ($1, $2, $3, $4)",
            )?
            .execute([&run.id, &input.kind, &input.key, &input.version])?;
        }
        replace_basis_inputs(&tx, &run.snapshot, inputs)?;
        tx.commit()?;
        Ok(())
    }

    fn run_inputs(&self, run_id: &str) -> Result<BTreeSet<InputVersion>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT kind, input_key, input_version FROM run_input WHERE run_id = $1",
        )?;
        let inputs = statement
            .query_map([run_id], |r| {
                Ok(InputVersion {
                    kind: r.get(0)?,
                    key: r.get(1)?,
                    version: r.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(inputs)
    }

    fn record_evaluation(&mut self, evaluation: &Evaluation) -> Result<(), StoreError> {
        evaluation::write(&mut self.connection, evaluation)
    }

    fn evaluation(&self, basis: &Basis) -> Result<Option<Evaluation>, StoreError> {
        evaluation::read(&self.connection, basis)
    }

    fn record_context_version(
        &mut self,
        repository: &str,
        version: &str,
        items: &[(String, String)],
    ) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        for (hash, content) in items {
            tx.prepare_cached(
                "INSERT OR IGNORE INTO declaration_item (repository, item_hash, content)
                VALUES ($1, $2, $3)",
            )?
            .execute([repository, hash, content])?;
        }
        let hashes: Vec<&String> = items.iter().map(|(hash, _)| hash).collect();
        tx.execute(
            "INSERT OR IGNORE INTO context_version (repository, version_hash, items)
            VALUES ($1, $2, $3)",
            [repository, version, &serde_json::to_string(&hashes)?],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn context_manifest(
        &self,
        repository: &str,
        version: &str,
    ) -> Result<Option<Vec<String>>, StoreError> {
        let items: Option<String> = self
            .connection
            .query_row(
                "SELECT items FROM context_version WHERE repository = $1 AND version_hash = $2",
                [repository, version],
                |r| r.get(0),
            )
            .optional()?;
        items
            .map(|text| {
                serde_json::from_str(&text)
                    .map_err(|e| StoreError::InvalidData(format!("context version: {e}")))
            })
            .transpose()
    }

    fn declaration_item(
        &self,
        repository: &str,
        item_hash: &str,
    ) -> Result<Option<String>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT content FROM declaration_item WHERE repository = $1 AND item_hash = $2",
                [repository, item_hash],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn record_decision_records(
        &mut self,
        repository: &str,
        records: &[(String, String)],
    ) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        for (hash, content) in records {
            tx.prepare_cached(
                "INSERT OR IGNORE INTO decision_record (repository, record_hash, content)
                VALUES ($1, $2, $3)",
            )?
            .execute([repository, hash, content])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn decision_record(
        &self,
        repository: &str,
        record_hash: &str,
    ) -> Result<Option<String>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT content FROM decision_record WHERE repository = $1 AND record_hash = $2",
                [repository, record_hash],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn cached(
        &self,
        repository: &str,
        input_fingerprint: &str,
    ) -> Result<Option<String>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT result FROM cached_result WHERE repository = $1 AND input_fingerprint = $2",
                [repository, input_fingerprint],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn cache(&mut self, repository: &str, results: &[(String, String)]) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        for (fingerprint, result) in results {
            tx.prepare_cached(
                "INSERT OR REPLACE INTO cached_result (repository, input_fingerprint, result)
                VALUES ($1, $2, $3)",
            )?
            .execute([repository, fingerprint, result])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn write_index(&mut self, index: IndexOf, entries: &[IndexEntry]) -> Result<(), StoreError> {
        index::write(&mut self.connection, index, entries)
    }

    fn index_is_legacy(&self, index: IndexOf) -> Result<bool, StoreError> {
        index::is_legacy(&self.connection, index)
    }

    fn index_symbol(&self, index: IndexOf, symbol: &str) -> Result<Vec<IndexEntry>, StoreError> {
        index::select(
            &self.connection,
            index,
            "entry = 'definition' AND symbol = $4",
            &[symbol],
        )
    }

    fn index_file(&self, index: IndexOf, path: &str) -> Result<Vec<IndexEntry>, StoreError> {
        index::select(&self.connection, index, "path = $4", &[path])
    }

    fn callers(
        &self,
        index: IndexOf,
        function: &FunctionKey,
    ) -> Result<Vec<IndexEntry>, StoreError> {
        if function.repo != index.snapshot.repository {
            return Ok(Vec::new());
        }
        let target = format!("repo:{}#{}", function.path, function.symbol);
        index::select(
            &self.connection,
            index,
            "entry = 'call' AND target = $4",
            &[&target],
        )
    }

    fn callees(
        &self,
        index: IndexOf,
        function: &FunctionKey,
    ) -> Result<Vec<IndexEntry>, StoreError> {
        if function.repo != index.snapshot.repository {
            return Ok(Vec::new());
        }
        index::select(
            &self.connection,
            index,
            "entry = 'call' AND path = $4 AND symbol = $5",
            &[&function.path, &function.symbol],
        )
    }
}

/// Replace the snapshot's basis inputs inside `tx`, which the caller commits.
fn replace_basis_inputs(
    tx: &rusqlite::Transaction,
    snapshot: &Snapshot,
    inputs: &BTreeSet<InputVersion>,
) -> Result<(), StoreError> {
    for input in inputs {
        tx.prepare_cached(
            "DELETE FROM basis_input WHERE repository = $1 AND snapshot = $2
                AND kind = $3 AND input_key = $4",
        )?
        .execute([
            &snapshot.repository,
            &snapshot.revision,
            &input.kind,
            &input.key,
        ])?;
    }
    for input in inputs {
        tx.prepare_cached(
            "INSERT OR IGNORE INTO basis_input
                (repository, snapshot, kind, input_key, input_version)
            VALUES ($1, $2, $3, $4, $5)",
        )?
        .execute([
            &snapshot.repository,
            &snapshot.revision,
            &input.kind,
            &input.key,
            &input.version,
        ])?;
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Database(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("invalid evidence locator: {0}")]
    Locator(#[from] serde_json::Error),
    #[error("{0}")]
    InvalidData(String),
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(Box::new(error))
    }
}

pub struct SqliteStore {
    connection: Connection,
}

impl SqliteStore {
    /// Open the database in the private directory returned by `DataFolder::path()`.
    pub fn open(data_folder: &Path) -> Result<Self, StoreError> {
        let flags = OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        let mut connection =
            Connection::open_with_flags(data_folder.join("knowledge.sqlite3"), flags)?;
        let mode: String = connection.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        if mode != "wal" {
            return Err(StoreError::InvalidData(format!(
                "WAL unavailable: journal mode is {mode}"
            )));
        }
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut connection, data_folder)?;
        Ok(Self { connection })
    }
}

/// M1 keyed every record by the repository's absolute path; a repository's
/// natural key (model section 1) never starts with `/`. Such a store is
/// refused, not migrated: its records predate the redaction pass, so
/// re-keying them would carry their unredacted keys into new exports.
/// `migrate` checks before it commits, so a refused store keeps M1's schema
/// version and the M1 build can still open it.
fn refuse_m1_records(db: &Connection, data_folder: &Path) -> Result<(), StoreError> {
    let m1: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM manifest WHERE substr(repository, 1, 1) = '/')
            OR EXISTS (SELECT 1 FROM cached_result WHERE substr(repository, 1, 1) = '/')",
        [],
        |r| r.get(0),
    )?;
    if m1 {
        return Err(StoreError::InvalidData(format!(
            "this store was written by AppIntel M1, which keyed repositories by their \
             absolute path; delete {} (with its -wal and -shm files) and analyze again",
            data_folder.join("knowledge.sqlite3").display()
        )));
    }
    Ok(())
}

const MIGRATIONS: &[&str] = &[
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
    include_str!("../migrations/014_derived_claims.sql"),
    include_str!("../migrations/015_flow_end_roles.sql"),
];

fn migrate(db: &mut Connection, data_folder: &Path) -> Result<(), StoreError> {
    let current: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current as usize == MIGRATIONS.len() {
        return refuse_m1_records(db, data_folder);
    }
    // Serialize the version read with the DDL, including concurrent first opens.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        return Err(StoreError::InvalidData(format!(
            "unsupported store schema version {version}"
        )));
    }
    for (index, ddl) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        tx.execute_batch(ddl)?;
        tx.pragma_update(None, "user_version", index as u32 + 1)?;
    }
    // A refusal drops `tx`, which rolls the migrations back.
    refuse_m1_records(&tx, data_folder)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_open_uses_wal_full_sync_and_foreign_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        for _ in 0..2 {
            let db = SqliteStore::open(&path).unwrap().connection;
            assert_eq!(
                db.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
                    .unwrap(),
                "wal"
            );
            assert_eq!(
                db.pragma_query_value(None, "synchronous", |r| r.get::<_, i32>(0))
                    .unwrap(),
                2
            );
            assert!(
                db.pragma_query_value(None, "foreign_keys", |r| r.get::<_, bool>(0))
                    .unwrap()
            );
        }
    }
}

#[cfg(test)]
mod recovery_tests;
