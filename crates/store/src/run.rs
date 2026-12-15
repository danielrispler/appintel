use appintel_model::{Capability, Origin, SupportLevel};
use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params};
use std::collections::BTreeMap;

use super::{
    Claim, ClaimTarget, Coverage, Evidence, InputVersion, OpenQuestion, QuestionOrdering, Run,
    Snapshot, StoreError, UnitVersion, VerificationRecord,
};

pub(crate) fn write(db: &mut Connection, run: &Run) -> Result<(), StoreError> {
    let tx = db.transaction()?;
    write_in(&tx, run)?;
    tx.commit()?;
    Ok(())
}

/// Write the run's rows inside `tx`, which the caller commits.
pub(crate) fn write_in(tx: &Transaction, run: &Run) -> Result<(), StoreError> {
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
        write_claim(tx, &run.id, ordinal as i64, claim)?;
    }
    for (component, coverage) in &run.coverage {
        write_coverage(tx, &run.id, component, coverage)?;
    }
    for question in &run.questions {
        let ordering = &question.ordering;
        tx.prepare_cached(
            "INSERT INTO open_question (run_id, claim_type, subject, scope, reason, kind,
                answer, risk, development_impact, blocked_decisions, dependent_requirements)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )?
        .execute(params![
            run.id,
            question.claim_type,
            question.subject,
            question.scope,
            question.reason,
            text(&question.kind)?,
            serde_json::to_string(&question.answer)?,
            serde_json::to_string(&ordering.risk)?,
            ordering.development_impact,
            ordering.blocked_decisions,
            serde_json::to_string(&ordering.dependent_requirements)?,
        ])?;
    }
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
            item.origin.as_str(),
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

fn write_coverage(
    tx: &Transaction<'_>,
    id: &str,
    component: &str,
    coverage: &Coverage,
) -> Result<(), StoreError> {
    tx.prepare_cached(
        "INSERT INTO coverage (run_id, component, status, detail) VALUES ($1,$2,$3,$4)",
    )?
    .execute(params![id, component, coverage.status, coverage.detail])?;
    for (status, paths) in &coverage.units {
        for path in paths {
            tx.prepare_cached(
                "INSERT INTO coverage_unit (run_id, component, status, unit_path)
                VALUES ($1,$2,$3,$4)",
            )?
            .execute(params![id, component, status, path])?;
        }
    }
    for (name, value) in &coverage.counts {
        tx.prepare_cached(
            "INSERT INTO coverage_count (run_id, component, name, value) VALUES ($1,$2,$3,$4)",
        )?
        .execute(params![id, component, name, value])?;
    }
    for (capability, level) in &coverage.support {
        let capability = text(capability)?;
        let (level, gaps) = match level {
            SupportLevel::Supported => ("supported", &[][..]),
            SupportLevel::Partial { gaps } => ("partial", &gaps[..]),
            SupportLevel::Unsupported => ("unsupported", &[][..]),
        };
        tx.prepare_cached(
            "INSERT INTO coverage_support (run_id, component, capability, level)
            VALUES ($1,$2,$3,$4)",
        )?
        .execute(params![id, component, capability, level])?;
        for (ordinal, gap) in gaps.iter().enumerate() {
            tx.prepare_cached(
                "INSERT INTO coverage_support_gap (run_id, component, capability, ordinal, gap)
                VALUES ($1,$2,$3,$4,$5)",
            )?
            .execute(params![id, component, capability, ordinal as i64, gap])?;
        }
    }
    Ok(())
}

/// A unit enum variant's serialised name.
fn text(value: &impl serde::Serialize) -> Result<String, StoreError> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(name) => Ok(name),
        other => Err(StoreError::InvalidData(format!("not a name: {other}"))),
    }
}

fn read_support(
    db: &Connection,
    id: &str,
    component: &str,
) -> Result<BTreeMap<Capability, SupportLevel>, StoreError> {
    let rows: Vec<(String, String)> = collect_rows(
        db,
        "SELECT capability, level FROM coverage_support WHERE run_id = $1 AND component = $2",
        params![id, component],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut support = BTreeMap::new();
    for (capability, level) in rows {
        let level = match level.as_str() {
            "supported" => SupportLevel::Supported,
            "unsupported" => SupportLevel::Unsupported,
            _ => SupportLevel::Partial {
                gaps: collect_rows(
                    db,
                    "SELECT gap FROM coverage_support_gap
                    WHERE run_id = $1 AND component = $2 AND capability = $3 ORDER BY ordinal",
                    params![id, component, capability],
                    |r| r.get(0),
                )?,
            },
        };
        let capability = serde_json::from_value(serde_json::Value::String(capability))?;
        support.insert(capability, level);
    }
    Ok(support)
}

/// A column holding JSON, or a unit enum variant's bare name when `name`.
fn json_column<T: serde::de::DeserializeOwned>(
    r: &Row<'_>,
    column: usize,
    name: bool,
) -> rusqlite::Result<T> {
    let raw = r.get_ref(column)?.as_str()?;
    match name {
        true => serde_json::from_value(serde_json::Value::String(raw.into())),
        false => serde_json::from_str(raw),
    }
    .map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(e))
    })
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
                    coverage: Default::default(),
                    questions: Default::default(),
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
    let components: Vec<(String, String, String)> = collect_rows(
        db,
        "SELECT component, status, detail FROM coverage WHERE run_id = $1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    for (component, status, detail) in components {
        let args = params![id, component];
        let mut coverage = Coverage {
            status,
            detail,
            units: Default::default(),
            counts: collect_rows(
                db,
                "SELECT name, value FROM coverage_count WHERE run_id = $1 AND component = $2",
                args,
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?,
            support: read_support(db, id, &component)?,
        };
        let units: Vec<(String, String)> = collect_rows(
            db,
            "SELECT status, unit_path FROM coverage_unit WHERE run_id = $1 AND component = $2",
            args,
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        for (status, path) in units {
            coverage.units.entry(status).or_default().insert(path);
        }
        run.coverage.insert(component, coverage);
    }
    run.questions = collect_rows(
        db,
        "SELECT claim_type, subject, scope, reason, kind, answer, risk, development_impact,
            blocked_decisions, dependent_requirements
        FROM open_question WHERE run_id = $1",
        [id],
        |r| {
            Ok(OpenQuestion {
                claim_type: r.get(0)?,
                subject: r.get(1)?,
                scope: r.get(2)?,
                reason: r.get(3)?,
                kind: json_column(r, 4, true)?,
                answer: json_column(r, 5, false)?,
                ordering: QuestionOrdering {
                    risk: json_column(r, 6, false)?,
                    development_impact: r.get(7)?,
                    blocked_decisions: r.get(8)?,
                    dependent_requirements: json_column(r, 9, false)?,
                },
            })
        },
    )?;
    Ok(Some(run))
}

/// The run started last. One without its own inputs (#169) gives way once a run
/// with them is recorded after it, whatever its clock said; `rowid` is the
/// order of recording.
pub(crate) fn latest(db: &Connection, repository: &str) -> Result<Option<Run>, StoreError> {
    let id: Option<String> = db
        .query_row(
            "SELECT run_id FROM analysis_run r WHERE repository = $1
                AND (run_id IN (SELECT run_id FROM run_input)
                    OR NOT EXISTS (SELECT 1 FROM analysis_run l
                        WHERE l.repository = r.repository AND l.rowid > r.rowid
                            AND l.run_id IN (SELECT run_id FROM run_input)))
            ORDER BY started_at DESC, run_id DESC LIMIT 1",
            [repository],
            |r| r.get(0),
        )
        .optional()?;
    match id {
        Some(id) => read(db, &id),
        None => Ok(None),
    }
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
            let invalid = |column, e: Box<dyn std::error::Error + Send + Sync>| {
                rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, e)
            };
            let origin =
                (r.get_ref(0)?.as_str()?.parse::<Origin>()).map_err(|e| invalid(0, Box::new(e)))?;
            // A row an M1 or M2 store holds is the bare code locator object.
            let locator = serde_json::from_str(r.get_ref(4)?.as_str()?)
                .map_err(|e| invalid(4, Box::new(e)))?;
            Ok(Evidence {
                origin,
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
