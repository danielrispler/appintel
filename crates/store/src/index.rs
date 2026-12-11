//! The structural index's rows (migration 006).
use super::{IndexEntry, IndexOf, StoreError};
use rusqlite::{Connection, Row, params};

pub(crate) fn write(
    db: &mut Connection,
    index: IndexOf,
    entries: &[IndexEntry],
) -> Result<(), StoreError> {
    let snapshot = index.snapshot;
    let tx = db.transaction()?;
    tx.execute(
        "DELETE FROM index_entry WHERE repository = $1 AND snapshot = $2 AND input_set = $3",
        [&snapshot.repository, &snapshot.revision, index.input_set],
    )?;
    for (ordinal, entry) in entries.iter().enumerate() {
        let (kind, symbol, definition_kind, target, at) = match entry {
            IndexEntry::Definition { symbol, kind, at } => {
                ("definition", Some(symbol), Some(kind), None, at)
            }
            IndexEntry::Import { scope, target, at } => {
                ("import", scope.as_ref(), None, Some(target), at)
            }
            IndexEntry::Call { scope, target, at } => {
                ("call", scope.as_ref(), None, Some(target), at)
            }
        };
        tx.prepare_cached(
            "INSERT INTO index_entry (repository, snapshot, input_set, ordinal, entry, path,
                                      symbol, definition_kind, target, locator)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )?
        .execute(params![
            snapshot.repository,
            snapshot.revision,
            index.input_set,
            ordinal as i64,
            kind,
            at.path,
            symbol,
            definition_kind,
            target,
            serde_json::to_string(at)?,
        ])?;
    }
    tx.commit()?;
    Ok(())
}

/// Whether any of the index's rows is legacy data (migration 013).
pub(crate) fn is_legacy(db: &Connection, index: IndexOf) -> Result<bool, StoreError> {
    Ok(db.query_row(
        "SELECT EXISTS (SELECT 1 FROM index_entry
            WHERE repository = $1 AND snapshot = $2 AND input_set = $3 AND legacy = 1)",
        [
            &index.snapshot.repository,
            &index.snapshot.revision,
            index.input_set,
        ],
        |row| row.get(0),
    )?)
}

/// The index's entries matching `condition`, an SQL expression over the
/// row with parameters from `$4`, in the order they were written.
pub(crate) fn select(
    db: &Connection,
    index: IndexOf,
    condition: &str,
    args: &[&str],
) -> Result<Vec<IndexEntry>, StoreError> {
    let sql = format!(
        "SELECT entry, symbol, definition_kind, target, locator FROM index_entry
        WHERE repository = $1 AND snapshot = $2 AND input_set = $3 AND ({condition})
        ORDER BY ordinal"
    );
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![
        &index.snapshot.repository,
        &index.snapshot.revision,
        &index.input_set,
    ];
    params.extend(args.iter().map(|arg| arg as &dyn rusqlite::ToSql));
    db.prepare_cached(&sql)?
        .query_map(params.as_slice(), entry)?
        .collect::<rusqlite::Result<_>>()
        .map_err(Into::into)
}

fn entry(row: &Row<'_>) -> rusqlite::Result<IndexEntry> {
    let at = serde_json::from_str(row.get_ref(4)?.as_str()?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let kind: String = row.get(0)?;
    Ok(match kind.as_str() {
        "definition" => IndexEntry::Definition {
            symbol: row.get(1)?,
            kind: row.get(2)?,
            at,
        },
        "import" => IndexEntry::Import {
            scope: row.get(1)?,
            target: row.get(3)?,
            at,
        },
        _ => IndexEntry::Call {
            scope: row.get(1)?,
            target: row.get(3)?,
            at,
        },
    })
}
