use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params};

use super::{
    Claim, ClaimTarget, Evidence, InputVersion, Run, Snapshot, StoreError, UnitVersion,
    VerificationRecord,
};

pub(crate) fn write(db: &mut Connection, run: &Run) -> Result<(), StoreError> {
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO analysis_run (run_id, repository, snapshot, started_at, analyser_fingerprint)
        VALUES ($1, $2, $3, $4, $5)",
        params![
            run.id,
            run.snapshot.repository,
            run.snapshot.revision,
            run.started_at,
            run.analyser_fingerprint
        ],
    )?;
    for (key, kind) in &run.entities {
        tx.prepare_cached("INSERT INTO entity (run_id, natural_key, kind) VALUES ($1, $2, $3)")?
            .execute(params![run.id, key, kind])?;
    }
    for (ordinal, claim) in run.claims.iter().enumerate() {
        write_claim(&tx, &run.id, ordinal as i64, claim)?;
    }
    tx.commit()?;
    Ok(())
}

fn write_claim(
    tx: &Transaction<'_>,
    id: &str,
    claim_no: i64,
    claim: &Claim,
) -> Result<(), StoreError> {
    if claim.evidence.is_empty() {
        return Err(StoreError::InvalidData("claim requires evidence".into()));
    }
    let (object, value) = match &claim.target {
        ClaimTarget::Entity(key) => (Some(key), None),
        ClaimTarget::Value(value) => (None, Some(value)),
    };
    tx.prepare_cached(
        "INSERT INTO claim (run_id, claim_no, subject, predicate, object_key,
                            literal_value, scope, standing, confidence)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )?
    .execute(params![
        id,
        claim_no,
        claim.subject,
        claim.predicate,
        object,
        value,
        claim.scope,
        claim.standing,
        claim.confidence,
    ])?;
    for unit in &claim.units {
        tx.prepare_cached(
            "INSERT INTO claim_unit (run_id, claim_no, repository, unit_path, content_hash)
            VALUES ($1,$2,$3,$4,$5)",
        )?
        .execute(params![
            id,
            claim_no,
            unit.repository,
            unit.path,
            unit.content_hash
        ])?;
    }
    for input in &claim.inputs {
        tx.prepare_cached(
            "INSERT INTO claim_input (run_id, claim_no, kind, input_key, input_version)
            VALUES ($1,$2,$3,$4,$5)",
        )?
        .execute(params![id, claim_no, input.kind, input.key, input.version])?;
    }
    for (ordinal, item) in claim.evidence.iter().enumerate() {
        tx.prepare_cached(
            "INSERT INTO evidence (run_id, claim_no, ordinal, origin, role, repository,
                                   snapshot, locator) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )?
        .execute(params![
            id,
            claim_no,
            ordinal as i64,
            item.origin,
            item.role,
            item.source.repository,
            item.source.revision,
            serde_json::to_string(&item.locator)?,
        ])?;
    }
    for (ordinal, check) in claim.verification.iter().enumerate() {
        tx.prepare_cached(
            "INSERT INTO verification_record (run_id, claim_no, ordinal, criterion,
                 criterion_version, method, result, established) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )?
        .execute(params![
            id,
            claim_no,
            ordinal as i64,
            check.criterion,
            check.version,
            check.method,
            check.result,
            check.established,
        ])?;
    }
    Ok(())
}

fn collect_rows<T, C: FromIterator<T>>(
    db: &Connection,
    sql: &str,
    args: impl Params,
    decode: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<C> {
    db.prepare_cached(sql)?.query_map(args, decode)?.collect()
}

pub(crate) fn read(db: &Connection, id: &str) -> Result<Option<Run>, StoreError> {
    let run = db
        .query_row(
            "SELECT repository, snapshot, started_at, analyser_fingerprint
         FROM analysis_run WHERE run_id = $1",
            [id],
            |r| {
                Ok(Run {
                    id: id.into(),
                    snapshot: Snapshot {
                        repository: r.get(0)?,
                        revision: r.get(1)?,
                    },
                    started_at: r.get(2)?,
                    analyser_fingerprint: r.get(3)?,
                    entities: Default::default(),
                    claims: Vec::new(),
                })
            },
        )
        .optional()?;
    let Some(mut run) = run else { return Ok(None) };
    run.entities = collect_rows(
        db,
        "SELECT natural_key, kind FROM entity WHERE run_id = $1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    run.claims = collect_rows(db, "SELECT claim_no, subject, predicate, object_key, literal_value, scope, standing, confidence
        FROM claim WHERE run_id = $1 ORDER BY claim_no", [id], |r| read_claim(db, id, r))?;
    Ok(Some(run))
}

fn read_claim(db: &Connection, id: &str, row: &Row<'_>) -> rusqlite::Result<Claim> {
    let claim_no: i64 = row.get(0)?;
    let target = match row.get::<_, Option<String>>(3)? {
        Some(key) => ClaimTarget::Entity(key),
        None => ClaimTarget::Value(row.get(4)?),
    };
    let units = collect_rows(
        db,
        "SELECT repository, unit_path, content_hash FROM claim_unit WHERE run_id = $1 AND claim_no = $2",
        params![id, claim_no],
        |r| {
            Ok(UnitVersion {
                repository: r.get(0)?,
                path: r.get(1)?,
                content_hash: r.get(2)?,
            })
        },
    )?;
    let inputs = collect_rows(
        db,
        "SELECT kind, input_key, input_version FROM claim_input WHERE run_id = $1 AND claim_no = $2",
        params![id, claim_no],
        |r| {
            Ok(InputVersion {
                kind: r.get(0)?,
                key: r.get(1)?,
                version: r.get(2)?,
            })
        },
    )?;
    let evidence = collect_rows(
        db,
        "SELECT origin, role, repository, snapshot, locator FROM evidence WHERE run_id = $1 AND claim_no = $2 ORDER BY ordinal",
        params![id, claim_no],
        |r| {
            let locator = serde_json::from_str(r.get_ref(4)?.as_str()?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(Evidence {
                origin: r.get(0)?,
                role: r.get(1)?,
                source: Snapshot {
                    repository: r.get(2)?,
                    revision: r.get(3)?,
                },
                locator,
            })
        },
    )?;
    let verification = collect_rows(
        db,
        "SELECT criterion, criterion_version, method, result, established FROM verification_record
        WHERE run_id = $1 AND claim_no = $2 ORDER BY ordinal",
        params![id, claim_no],
        |r| {
            Ok(VerificationRecord {
                criterion: r.get(0)?,
                version: r.get(1)?,
                method: r.get(2)?,
                result: r.get(3)?,
                established: r.get(4)?,
            })
        },
    )?;
    Ok(Claim {
        subject: row.get(1)?,
        predicate: row.get(2)?,
        target,
        scope: row.get(5)?,
        standing: row.get(6)?,
        confidence: row.get(7)?,
        units,
        inputs,
        evidence,
        verification,
    })
}
