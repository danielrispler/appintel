use super::{Manifest, Snapshot, StoreError};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

/// Defines `entries(unit_path, content_hash)`, the manifest of snapshot `$2` in repository `$1`.
/// The nearest edit to each path wins. Tombstones are kept until after ranking.
pub(crate) const ENTRIES: &str = "
    WITH RECURSIVE lineage(snapshot, base_snapshot, depth) AS (
        SELECT snapshot, base_snapshot, 0 FROM manifest WHERE repository = $1 AND snapshot = $2
        UNION ALL
        SELECT m.snapshot, m.base_snapshot, l.depth + 1
        FROM lineage l JOIN manifest m ON m.repository = $1 AND m.snapshot = l.base_snapshot
    ), edits AS (
        SELECT e.unit_path, e.content_hash,
               ROW_NUMBER() OVER (PARTITION BY e.unit_path ORDER BY l.depth) AS precedence
        FROM lineage l JOIN manifest_entry e ON e.repository = $1 AND e.snapshot = l.snapshot
    ), entries AS (
        SELECT unit_path, content_hash FROM edits WHERE precedence = 1 AND content_hash IS NOT NULL
    )";

pub(crate) fn read(db: &Connection, snapshot: &Snapshot) -> Result<Option<Manifest>, StoreError> {
    let args = [&snapshot.repository, &snapshot.revision];
    if db
        .query_row(
            "SELECT 1 FROM manifest WHERE repository = $1 AND snapshot = $2",
            args,
            |_| Ok(()),
        )
        .optional()?
        .is_none()
    {
        return Ok(None);
    }
    let mut query = db.prepare_cached(&format!(
        "{ENTRIES} SELECT unit_path, content_hash FROM entries"
    ))?;
    let entries = query
        .query_map(args, |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Manifest>>()?;
    Ok(Some(entries))
}

pub(crate) fn write(
    db: &mut Connection,
    snapshot: &Snapshot,
    units: &Manifest,
    base: Option<&str>,
) -> Result<(), StoreError> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(stored) = read(&tx, snapshot)? {
        return if stored == *units {
            Ok(())
        } else {
            Err(StoreError::InvalidData(
                "snapshot already has a different manifest".into(),
            ))
        };
    }
    let repo = &snapshot.repository;
    let previous = match base {
        None => Manifest::new(),
        Some(revision) => read(
            &tx,
            &Snapshot {
                repository: repo.clone(),
                revision: revision.into(),
            },
        )?
        .ok_or_else(|| StoreError::InvalidData(format!("missing base manifest {revision}")))?,
    };
    tx.execute(
        "INSERT INTO manifest (repository, snapshot, base_snapshot) VALUES ($1, $2, $3)",
        params![repo, snapshot.revision, base],
    )?;
    {
        let mut version = tx.prepare_cached(
            "INSERT INTO unit_version (repository, unit_path, content_hash)
            VALUES ($1, $2, $3) ON CONFLICT (repository, unit_path, content_hash) DO NOTHING",
        )?;
        let mut entry = tx.prepare_cached(
            "INSERT INTO manifest_entry (repository, snapshot, unit_path, content_hash)
            VALUES ($1, $2, $3, $4)",
        )?;
        for (path, hash) in units {
            if previous.get(path) != Some(hash) {
                version.execute(params![repo, path, hash])?;
                entry.execute(params![repo, snapshot.revision, path, hash])?;
            }
        }
        for path in previous.keys().filter(|p| !units.contains_key(*p)) {
            entry.execute(params![
                repo,
                snapshot.revision,
                path,
                Option::<String>::None
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}
