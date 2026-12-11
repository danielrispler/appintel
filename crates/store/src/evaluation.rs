//! Requirement results per basis (migration 007), with the claims derived
//! for them (migration 014).

use super::{Basis, Evaluation, RequirementResult, StoreError};
use rusqlite::{Connection, OptionalExtension};

pub(crate) fn write(db: &mut Connection, evaluation: &Evaluation) -> Result<(), StoreError> {
    let basis = &evaluation.basis;
    if evaluation.basis_id != basis.id() {
        return Err(StoreError::InvalidData(
            "an evaluation's basis id is not its basis's hash".into(),
        ));
    }
    let repository = &basis.snapshot.repository;
    let tx = db.transaction()?;
    tx.execute(
        "DELETE FROM requirement_result WHERE repository = $1 AND basis_id = $2",
        [repository, &evaluation.basis_id],
    )?;
    tx.execute(
        "DELETE FROM evaluation_basis WHERE repository = $1 AND basis_id = $2",
        [repository, &evaluation.basis_id],
    )?;
    tx.execute(
        "INSERT INTO evaluation_basis (repository, basis_id, snapshot, basis, declarations,
            questions, derived)
        VALUES ($1, $2, $3, $4, $5, $6, $7)",
        [
            repository,
            &evaluation.basis_id,
            &basis.snapshot.revision,
            &serde_json::to_string(basis)?,
            &serde_json::to_string(&evaluation.declarations)?,
            &serde_json::to_string(&evaluation.questions)?,
            &serde_json::to_string(&evaluation.derived)?,
        ],
    )?;
    for (ordinal, result) in evaluation.requirements.iter().enumerate() {
        tx.prepare_cached(
            "INSERT INTO requirement_result (repository, basis_id, ordinal, requirement, result)
            VALUES ($1, $2, $3, $4, $5)",
        )?
        .execute(rusqlite::params![
            repository,
            evaluation.basis_id,
            ordinal as i64,
            result.requirement,
            serde_json::to_string(result)?,
        ])?;
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn read(db: &Connection, basis: &Basis) -> Result<Option<Evaluation>, StoreError> {
    let repository = &basis.snapshot.repository;
    let basis_id = basis.id();
    let kept: Option<(String, String, String, Option<String>)> = db
        .query_row(
            "SELECT basis, declarations, questions, derived FROM evaluation_basis
            WHERE repository = $1 AND basis_id = $2",
            [repository, &basis_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    // Results kept before migration 014 lack the claims they rest on: they
    // are evaluated again rather than reused.
    let Some((kept, declarations, questions, Some(derived))) = kept else {
        return Ok(None);
    };
    let mut statement = db.prepare_cached(
        "SELECT result FROM requirement_result WHERE repository = $1 AND basis_id = $2
        ORDER BY ordinal",
    )?;
    let requirements = statement
        .query_map([repository, &basis_id], |r| r.get::<_, String>(0))?
        .map(|text| parse::<RequirementResult>(&text?))
        .collect::<Result<_, StoreError>>()?;
    Ok(Some(Evaluation {
        basis_id,
        basis: parse(&kept)?,
        requirements,
        declarations: parse(&declarations)?,
        questions: parse(&questions)?,
        derived: parse(&derived)?,
    }))
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, StoreError> {
    serde_json::from_str(text).map_err(|e| StoreError::InvalidData(format!("stored result: {e}")))
}
