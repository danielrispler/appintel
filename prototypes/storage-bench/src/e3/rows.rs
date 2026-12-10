//! Whole-write oracle (P8) and table digests (P11): every row a commit write touches, rendered
//! as text from the store and from the submitted payload, compared by content.

use super::*;
use crate::backends::{render_bytes, render_f, render_i, render_null, render_opt_i, SEP};

fn row(fields: &[String]) -> String {
    fields.join(&SEP.to_string())
}

/// Per table: (query over `{ids}`, ids, expected rows, exclusive). Every table is exclusive: the
/// full row set selected by the commit's own ids must equal the expected rows, so an unexpected
/// extra row fails.
fn spec(c: &CommitWrite) -> Vec<(&'static str, String, Vec<Id>, Vec<String>, bool)> {
    let s = |x: &str| x.to_string();
    // every link, requirement association and status-history row a commit writes is keyed by
    // one of the commit's own (new) claims, so selecting by those claims gives the full row set
    let claims: Vec<Id> = c.claims.iter().map(|x| x.id).collect();
    let mut v = vec![];
    v.push(("commits", s("SELECT id, repo_id, sha, fp_depth, checkpoint_id FROM commits WHERE id IN {ids}"), vec![c.commit.id], vec![row(&[render_i(c.commit.id), render_i(c.commit.repo_id), c.commit.sha.clone(), render_i(c.fp_depth), render_i(c.checkpoint_id)])], true));
    v.push(("commit_parent", s("SELECT commit_id, parent_id, ord FROM commit_parent WHERE commit_id IN {ids}"), vec![c.commit.id], c.parents.iter().map(|p| row(&[render_i(p.commit_id), render_i(p.parent_id), render_i(p.ord as i64)])).collect(), true));
    let r = &c.run;
    v.push(("run", s("SELECT id, repo_id, commit_id, started_at, tool_versions FROM run WHERE id IN {ids}"), vec![r.id], vec![row(&[render_i(r.id), render_i(r.repo_id), render_i(r.commit_id), render_i(r.started_at), r.tool_versions.clone()])], true));
    v.push(("llm_call", s("SELECT id, run_id, model, tokens_in, tokens_out, cost, ms FROM llm_call WHERE run_id IN {ids}"), vec![r.id], c.llm_calls.iter().map(|l| row(&[render_i(l.id), render_i(l.run_id), l.model.to_string(), render_i(l.tokens_in), render_i(l.tokens_out), render_i(l.cost), render_i(l.ms)])).collect(), true));
    v.push(("blob", s("SELECT id, bytes FROM blob WHERE id IN {ids}"), c.blobs.iter().map(|b| b.id).collect(), c.blobs.iter().map(|b| row(&[render_i(b.id), render_bytes(&b.bytes())])).collect(), true));
    v.push(("unit_version", s("SELECT id, unit_id, content_hash FROM unit_version WHERE id IN {ids}"), c.unit_versions.iter().map(|u| u.id).collect(), c.unit_versions.iter().map(|u| row(&[render_i(u.id), render_i(u.unit_id), render_i(u.content_hash)])).collect(), true));
    v.push((
        "claim",
        s("SELECT id, key, unit_version_id, run_id, subject_id, predicate, object_id, value, status, confidence FROM claim WHERE id IN {ids}"),
        c.claims.iter().map(|x| x.id).collect(),
        c.claims
            .iter()
            .map(|x| row(&[render_i(x.id), render_i(x.key), render_opt_i(x.unit_version_id), render_i(x.run_id), render_i(x.subject_id), x.predicate.clone(), render_opt_i(x.object_id), x.value.clone().unwrap_or_else(render_null), x.status.as_str().into(), render_f(x.confidence)]))
            .collect(),
        true,
    ));
    v.push(("evidence", s("SELECT id, claim_id, kind, path, line_start, line_end, blob_id FROM evidence WHERE id IN {ids}"), c.evidence.iter().map(|e| e.id).collect(), c.evidence.iter().map(|e| row(&[render_i(e.id), render_i(e.claim_id), e.kind.to_string(), e.path.clone(), render_i(e.line_start as i64), render_i(e.line_end as i64), render_opt_i(e.blob_id)])).collect(), true));
    v.push(("claim_link", s("SELECT src_claim_id, kind, dst_claim_id FROM claim_link WHERE src_claim_id IN {ids}"), claims.clone(), c.links.iter().map(|l| row(&[render_i(l.src_claim_id), l.kind.to_string(), render_i(l.dst_claim_id)])).collect(), true));
    v.push(("requirement_claim", s("SELECT requirement_id, claim_id, role FROM requirement_claim WHERE claim_id IN {ids}"), claims.clone(), c.req_claims.iter().map(|x| row(&[render_i(x.requirement_id), render_i(x.claim_id), x.role.to_string()])).collect(), true));
    v.push(("claim_status_history", s("SELECT claim_id, at, old_status, new_status, actor FROM claim_status_history WHERE claim_id IN {ids}"), claims.clone(), c.status_hist.iter().map(|h| row(&[render_i(h.claim_id), render_i(h.at), h.old_status.as_str().into(), h.new_status.as_str().into(), h.actor.clone()])).collect(), true));
    if c.is_checkpoint() {
        v.push(("manifest_full", s("SELECT commit_id, unit_id, unit_version_id FROM manifest_full WHERE commit_id IN {ids}"), vec![c.commit.id], c.manifest.iter().map(|(u, uv)| row(&[render_i(c.commit.id), render_i(*u), render_i(*uv)])).collect(), true));
    } else {
        v.push(("manifest_delta", s("SELECT commit_id, unit_id, unit_version_id FROM manifest_delta WHERE commit_id IN {ids}"), vec![c.commit.id], c.delta.iter().map(|(u, uv)| row(&[render_i(c.commit.id), render_i(*u), render_opt_i(*uv)])).collect(), true));
    }
    v
}

/// Whether the commit is wholly present, wholly absent or partial, comparing contents.
pub fn commit_state<R: RecordStore>(rec: &mut R, c: &CommitWrite) -> Result<(String, Value)> {
    let mut all_whole = true;
    let mut all_absent = true;
    let mut detail = serde_json::Map::new();
    for (table, sql, ids, mut want, exclusive) in spec(c) {
        if want.is_empty() && ids.is_empty() {
            continue;
        }
        let mut got = if ids.is_empty() { vec![] } else { rec.rows_text(&sql, Some(&ids))? };
        if !exclusive {
            let w: HashSet<&String> = want.iter().collect();
            got.retain(|r| w.contains(r));
        }
        got.sort();
        want.sort();
        let whole = got == want;
        all_whole &= whole;
        all_absent &= got.is_empty();
        if !whole {
            detail.insert(table.into(), json!({"want_rows": want.len(), "got_rows": got.len()}));
        }
    }
    let state = if all_whole { "whole" } else if all_absent { "absent" } else { "partial" };
    Ok((state.into(), Value::Object(detail)))
}

/// Order-independent digest of a whole table: (row count, wrapping sum of row hashes).
pub fn table_digest<R: RecordStore>(rec: &mut R, table: &str) -> Result<(u64, u64)> {
    let rows = rec.rows_text(&format!("SELECT * FROM {table}"), None)?;
    let mut sum = 0u64;
    for r in &rows {
        let h = blake3::hash(r.as_bytes());
        sum = sum.wrapping_add(u64::from_le_bytes(h.as_bytes()[..8].try_into().unwrap()));
    }
    Ok((rows.len() as u64, sum))
}
