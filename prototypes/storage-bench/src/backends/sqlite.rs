//! Candidate `sqlite`: SQLite through rusqlite (bundled). Graph queries are recursive CTEs.

use super::*;
use crate::model::*;
use crate::store::*;
use anyhow::{anyhow, Context, Result};
use rusqlite::types::Value;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

macro_rules! sqlf {
    ($n:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/sql/sqlite/", $n, ".sql"))
    };
}

pub const CACHE_KIB: i64 = 131_072; // 128 MiB, the same as PostgreSQL's default shared_buffers

pub struct SqliteStore {
    pub path: PathBuf,
    conn: Option<Connection>,
    manifest: Manifest,
    graph: String,
    deadline: Option<Duration>,
    name: String,
    /// None: the original benchmark's settings. Some(full): the E3 settings, with
    /// `synchronous=FULL` when true (the gated durability contract) or NORMAL (information only).
    e3_sync_full: Option<bool>,
}

/// E3 WAL size limit after a checkpoint (`journal_size_limit`).
pub const E3_JOURNAL_SIZE_LIMIT: i64 = 64 * 1024 * 1024;

fn arr(ids: &[Id]) -> Rc<Vec<Value>> {
    Rc::new(ids.iter().map(|x| Value::Integer(*x)).collect())
}

fn map_err(e: rusqlite::Error) -> anyhow::Error {
    if let rusqlite::Error::SqliteFailure(f, _) = &e {
        if f.code == rusqlite::ErrorCode::OperationInterrupted {
            return anyhow::Error::new(Timeout);
        }
    }
    anyhow::Error::new(e)
}

impl SqliteStore {
    pub fn open(path: PathBuf, manifest: Manifest, name: &str) -> Result<SqliteStore> {
        let mut s = SqliteStore { path, conn: None, manifest, graph: "cte".into(), deadline: None, name: name.to_string(), e3_sync_full: None };
        s.reopen()?;
        Ok(s)
    }

    /// E3 settings: WAL, `synchronous` FULL or NORMAL, `temp_store=MEMORY`, a WAL size limit,
    /// the `step` graph formulation.
    pub fn open_e3(path: PathBuf, manifest: Manifest, name: &str, sync_full: bool) -> Result<SqliteStore> {
        let mut s = SqliteStore { path, conn: None, manifest, graph: "step".into(), deadline: None, name: name.to_string(), e3_sync_full: Some(sync_full) };
        s.reopen()?;
        Ok(s)
    }

    pub fn graph_variant(&self) -> &str {
        &self.graph
    }

    /// E3 install trial: create the schema in a fresh store.
    pub fn exec_schema(&mut self) -> Result<()> {
        self.c().execute_batch(sqlf!("schema"))?;
        Ok(())
    }

    fn reopen(&mut self) -> Result<()> {
        let c = Connection::open(&self.path)?;
        c.pragma_update(None, "journal_mode", "WAL")?;
        match self.e3_sync_full {
            None => c.pragma_update(None, "synchronous", "NORMAL")?,
            Some(full) => {
                c.pragma_update(None, "synchronous", if full { "FULL" } else { "NORMAL" })?;
                c.pragma_update(None, "temp_store", "MEMORY")?;
                c.pragma_update(None, "journal_size_limit", E3_JOURNAL_SIZE_LIMIT)?;
            }
        }
        c.pragma_update(None, "cache_size", -CACHE_KIB)?;
        c.busy_timeout(Duration::from_millis(5000))?;
        c.set_prepared_statement_cache_capacity(128);
        rusqlite::vtab::array::load_module(&c)?;
        c.execute_batch(sqlf!("session"))?;
        self.conn = Some(c);
        Ok(())
    }

    fn c(&self) -> &Connection {
        self.conn.as_ref().expect("connection open")
    }

    fn q(&self, sql: &str) -> String {
        expand(sql, Engine::Sqlite, self.manifest, &self.graph)
    }

    /// Checkpoint+delta: materialise the manifest of `snap` into temp.snap_uv (or snap_uv_b).
    fn resolve(&self, snap: &[Id], b: bool) -> Result<()> {
        if self.manifest == Manifest::Flat {
            return Ok(());
        }
        let t = if b { "temp.snap_uv_b" } else { "temp.snap_uv" };
        self.c().execute(&format!("DELETE FROM {t}"), [])?;
        self.c().prepare_cached(&sqlf!("resolve").replace("{table}", t))?.execute(params![arr(snap)])?;
        Ok(())
    }

    fn fill_edges(&self, snap: &[Id]) -> Result<()> {
        self.c().execute("DELETE FROM temp.edges", [])?;
        let sql = expand(sqlf!("fill_edges"), Engine::Sqlite, self.manifest, "temp");
        self.c().prepare_cached(&sql)?.execute(params![arr(snap)])?;
        self.c().execute("ANALYZE temp.edges", [])?;
        Ok(())
    }

    /// Per-call setup for graph operations.
    fn graph_prep(&mut self, snap: &[Id]) -> Result<()> {
        self.resolve(snap, false)?;
        if self.graph == "temp" {
            self.fill_edges(snap)?;
        }
        self.arm_deadline()
    }

    fn arm_deadline(&mut self) -> Result<()> {
        if let Some(d) = self.deadline {
            let until = Instant::now() + d;
            self.conn.as_mut().unwrap().progress_handler(20_000, Some(move || Instant::now() > until))?;
        }
        Ok(())
    }
    fn disarm(&mut self) {
        if self.deadline.is_some() {
            let _ = self.conn.as_mut().unwrap().progress_handler(0, None::<fn() -> bool>);
        }
    }

    fn statuses(&self, ids: &[Id]) -> Result<HashMap<Id, Status>> {
        let mut st = self.c().prepare_cached(sqlf!("claim_status"))?;
        let rows = st.query_map(params![arr(ids)], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut m = HashMap::new();
        for r in rows {
            let (id, s) = r?;
            m.insert(id, Status::parse(&s));
        }
        Ok(m)
    }

    fn insert_commit(tx: &rusqlite::Transaction, c: &CommitWrite, manifest: Manifest, with_commit_row: bool) -> Result<u64> {
        let mut n = 0u64;
        if with_commit_row {
            tx.prepare_cached("INSERT INTO commits VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![c.commit.id, c.commit.repo_id, c.commit.sha, c.fp_depth, c.checkpoint_id])?;
            let mut st = tx.prepare_cached("INSERT INTO commit_parent VALUES (?1, ?2, ?3)")?;
            for p in &c.parents {
                st.execute(params![p.commit_id, p.parent_id, p.ord])?;
            }
            n += 1 + c.parents.len() as u64;
        }
        tx.prepare_cached("INSERT INTO run VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![c.run.id, c.run.repo_id, c.run.commit_id, c.run.started_at, c.run.tool_versions])?;
        let mut st = tx.prepare_cached("INSERT INTO llm_call VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        for l in &c.llm_calls {
            st.execute(params![l.id, l.run_id, l.model, l.tokens_in, l.tokens_out, l.cost, l.ms])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO blob VALUES (?1, ?2)")?;
        for b in &c.blobs {
            st.execute(params![b.id, b.bytes()])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO unit_version VALUES (?1, ?2, ?3)")?;
        for u in &c.unit_versions {
            st.execute(params![u.id, u.unit_id, u.content_hash])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO claim VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")?;
        for x in &c.claims {
            st.execute(params![x.id, x.key, x.unit_version_id, x.run_id, x.subject_id, x.predicate, x.object_id, x.value, x.status.as_str(), x.confidence])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO evidence VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        for e in &c.evidence {
            st.execute(params![e.id, e.claim_id, e.kind, e.path, e.line_start, e.line_end, e.blob_id])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO claim_link VALUES (?1, ?2, ?3)")?;
        for l in &c.links {
            st.execute(params![l.src_claim_id, l.kind, l.dst_claim_id])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO requirement_claim VALUES (?1, ?2, ?3)")?;
        for r in &c.req_claims {
            st.execute(params![r.requirement_id, r.claim_id, r.role])?;
        }
        let mut st = tx.prepare_cached("INSERT INTO claim_status_history VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for h in &c.status_hist {
            st.execute(params![h.claim_id, h.at, h.old_status.as_str(), h.new_status.as_str(), h.actor])?;
        }
        n += 1 + (c.llm_calls.len() + c.blobs.len() + c.unit_versions.len() + c.claims.len() + c.evidence.len() + c.links.len() + c.req_claims.len() + c.status_hist.len()) as u64;
        if with_commit_row {
            match manifest {
                Manifest::Flat => {
                    let mut st = tx.prepare_cached("INSERT INTO commit_unit VALUES (?1, ?2)")?;
                    for (_, uv) in &c.manifest {
                        st.execute(params![c.commit.id, uv])?;
                    }
                    n += c.manifest.len() as u64;
                }
                Manifest::Delta => {
                    if c.is_checkpoint() {
                        let mut st = tx.prepare_cached("INSERT INTO manifest_full VALUES (?1, ?2, ?3)")?;
                        for (u, uv) in &c.manifest {
                            st.execute(params![c.commit.id, u, uv])?;
                        }
                        n += c.manifest.len() as u64;
                    } else {
                        let mut st = tx.prepare_cached("INSERT INTO manifest_delta VALUES (?1, ?2, ?3)")?;
                        for (u, uv) in &c.delta {
                            st.execute(params![c.commit.id, u, uv])?;
                        }
                        n += c.delta.len() as u64;
                    }
                }
            }
        }
        Ok(n)
    }

    fn locators_rows(&self, sql: &str, p: Rc<Vec<Value>>) -> Result<Vec<(Id, Locator)>> {
        let mut st = self.c().prepare_cached(sql)?;
        let rows = st.query_map(params![p], |r| {
            Ok((r.get::<_, i64>(0)?, Locator { kind: r.get(1)?, path: r.get(2)?, line_start: r.get(3)?, line_end: r.get(4)? }))
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn claim_rows(&mut self, sql: &str, snap: &[Id], p2: rusqlite::types::Value) -> Result<Vec<ClaimRow>> {
        let mut out = Vec::new();
        {
            let mut st = self.c().prepare_cached(sql)?;
            let mut rows = st.query(params![arr(snap), p2]).map_err(map_err)?;
            while let Some(r) = rows.next().map_err(map_err)? {
                out.push(ClaimRow {
                    id: r.get(0)?,
                    key: r.get(1)?,
                    subject_id: r.get(2)?,
                    predicate: r.get(3)?,
                    object_id: r.get(4)?,
                    value: r.get(5)?,
                    status: Status::parse(&r.get::<_, String>(6)?),
                    evidence: vec![],
                });
            }
        }
        let ids: Vec<Id> = out.iter().map(|c| c.id).collect();
        let ev = self.evidence_for(&ids)?;
        for c in out.iter_mut() {
            c.evidence = ev.get(&c.id).cloned().unwrap_or_default();
        }
        Ok(out)
    }
}

impl Reads for SqliteStore {
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult> {
        self.graph_prep(snap)?;
        let sql = self.q(sqlf!("q1_paths"));
        let res: Result<Vec<Vec<Id>>> = (|| {
            let mut st = self.c().prepare_cached(&sql)?;
            let mut rows = st.query(params![arr(snap), category, max_hops]).map_err(map_err)?;
            let mut paths = Vec::new();
            while let Some(r) = rows.next().map_err(map_err)? {
                let s: String = r.get(0)?;
                paths.push(s.split(',').filter(|x| !x.is_empty()).map(|x| x.parse::<i64>().unwrap()).collect());
            }
            Ok(paths)
        })();
        self.disarm();
        let paths = res?;
        let mut ids: Vec<Id> = paths.iter().flatten().cloned().collect();
        ids.sort();
        ids.dedup();
        let st = self.statuses(&ids)?;
        let ev = self.evidence_for(&ids)?;
        Ok(assemble_paths(paths, &st, &ev))
    }

    fn q1_reach(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<Vec<Id>> {
        self.graph_prep(snap)?;
        let sql = self.q(sqlf!("q1_reach"));
        let res: Result<Vec<Id>> = (|| {
            let mut st = self.c().prepare_cached(&sql)?;
            let mut rows = st.query(params![arr(snap), category, max_hops]).map_err(map_err)?;
            let mut v = Vec::new();
            while let Some(r) = rows.next().map_err(map_err)? {
                v.push(r.get(0)?);
            }
            Ok(v)
        })();
        self.disarm();
        res
    }

    fn q2_flow_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        self.resolve(a, false)?;
        self.resolve(b, true)?;
        let sql = self.q(sqlf!("q2_flow_diff"));
        let mut st = self.c().prepare_cached(&sql)?;
        let rows = st.query_map(params![arr(a), arr(b)], |r| Ok(DiffRow { side: r.get::<_, i64>(0)? as u8, key: r.get(1)?, status: Status::parse(&r.get::<_, String>(2)?) }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q2_edge_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        self.resolve(a, false)?;
        self.resolve(b, true)?;
        let sql = self.q(sqlf!("q2_edge_diff"));
        let mut st = self.c().prepare_cached(&sql)?;
        let rows = st.query_map(params![arr(a), arr(b)], |r| Ok(DiffRow { side: r.get::<_, i64>(0)? as u8, key: r.get(1)?, status: Status::parse(&r.get::<_, String>(2)?) }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q3_requirement(&mut self, req: Id, snap: &[Id]) -> Result<Vec<ReqClaimRow>> {
        self.resolve(snap, false)?;
        let mut out: Vec<ReqClaimRow> = {
            let mut st = self.c().prepare_cached(&self.q(sqlf!("q3_claims")))?;
            let rows = st.query_map(params![arr(snap), req], |r| {
                Ok(ReqClaimRow { claim_id: r.get(0)?, key: r.get(1)?, status: Status::parse(&r.get::<_, String>(2)?), role: r.get(3)?, evidence: vec![], links: vec![] })
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let ids: Vec<Id> = out.iter().map(|r| r.claim_id).collect();
        let ev = self.evidence_for(&ids)?;
        let mut links: HashMap<Id, Vec<LinkedClaim>> = HashMap::new();
        {
            let mut st = self.c().prepare_cached(&self.q(sqlf!("q3_links")))?;
            let rows = st.query_map(params![arr(snap), arr(&ids)], |r| {
                Ok((r.get::<_, i64>(0)?, LinkedClaim { kind: r.get(1)?, dir: r.get::<_, i64>(2)? as u8, claim_id: r.get(3)?, status: Status::parse(&r.get::<_, String>(4)?) }))
            })?;
            for r in rows {
                let (c, l) = r?;
                links.entry(c).or_default().push(l);
            }
        }
        for r in out.iter_mut() {
            r.evidence = ev.get(&r.claim_id).cloned().unwrap_or_default();
            let mut l = links.remove(&r.claim_id).unwrap_or_default();
            l.sort();
            r.links = l;
        }
        Ok(out)
    }

    fn q4_affected(&mut self, path: &str, snap: &[Id]) -> Result<Affected> {
        let seeds = self.q4_seed(path, snap)?;
        let mut claims: Vec<Id> = seeds.iter().map(|x| x.0).collect();
        claims.sort();
        claims.dedup();
        let mut s: Vec<Id> = seeds.iter().flat_map(|x| std::iter::once(x.1).chain(x.2)).collect();
        s.sort();
        s.dedup();
        if self.graph == "temp" {
            self.fill_edges(snap)?;
        }
        let entities: Vec<Id> = {
            let mut st = self.c().prepare_cached(&self.q(sqlf!("q4_down")))?;
            let rows = st.query_map(params![arr(snap), arr(&s)], |r| r.get(0))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let requirements = self.q4_reqs(&entities, snap)?;
        Ok(Affected { claims, entities, requirements })
    }

    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>> {
        self.resolve(snap, false)?;
        self.fill_edges(snap)?;
        self.c().execute("DELETE FROM temp.q5_reach", [])?;
        self.c().prepare_cached(sqlf!("q5_init"))?.execute([])?;
        let mut d = 0i64;
        loop {
            let n = self.c().prepare_cached(sqlf!("q5_step"))?.execute(params![d])?;
            if n == 0 {
                break;
            }
            d += 1;
        }
        let mut st = self.c().prepare_cached(sqlf!("q5_pairs"))?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(assemble_leaks(rows.collect::<std::result::Result<Vec<_>, _>>()?))
    }

    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>> {
        self.resolve(snap, false)?;
        if self.graph == "temp" {
            self.fill_edges(snap)?;
        }
        let sql = self.q(sqlf!("q6_neigh"));
        self.claim_rows(&sql, snap, Value::Integer(entity))
    }

    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("q6_export"));
        let mut st = self.c().prepare_cached(&sql)?;
        let mut rows = st.query(params![arr(snap)])?;
        let mut n = 0;
        while let Some(r) = rows.next()? {
            let row = ExportRow {
                claim_id: r.get(0)?,
                key: r.get(1)?,
                unit_version_id: r.get(2)?,
                run_id: r.get(3)?,
                subject_id: r.get(4)?,
                predicate: r.get(5)?,
                object_id: r.get(6)?,
                value: r.get(7)?,
                status: Status::parse(&r.get::<_, String>(8)?),
                confidence: r.get(9)?,
                evidence_id: r.get(10)?,
                ev_kind: r.get(11)?,
                ev_path: r.get(12)?,
                ev_line_start: r.get(13)?,
                ev_line_end: r.get(14)?,
                ev_blob_id: r.get(15)?,
            };
            sink(&row);
            n += 1;
        }
        Ok(n)
    }

    fn q7_run_diff(&mut self, run1: Id, run2: Id) -> Result<Vec<RunDiffRow>> {
        let mut st = self.c().prepare_cached(sqlf!("q7_run_diff"))?;
        let rows = st.query_map(params![run1, run2], |r| {
            Ok(RunDiffRow {
                key: r.get(0)?,
                status1: r.get::<_, Option<String>>(1)?.map(|s| Status::parse(&s)),
                status2: r.get::<_, Option<String>>(2)?.map(|s| Status::parse(&s)),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q8_runs(&mut self, repo: Id) -> Result<Vec<RunSummary>> {
        let mut st = self.c().prepare_cached(sqlf!("q8_runs"))?;
        let rows = st.query_map(params![repo], |r| {
            Ok(RunSummary { run_id: r.get(0)?, commit_id: r.get(1)?, started_at: r.get(2)?, calls: r.get(3)?, tokens_in: r.get(4)?, tokens_out: r.get(5)?, cost: r.get(6)?, ms: r.get(7)? })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q8_blob(&mut self, evidence_id: Id) -> Result<Option<Vec<u8>>> {
        Ok(self.c().prepare_cached(sqlf!("q8_blob"))?.query_row(params![evidence_id], |r| r.get(0)).optional()?)
    }
}

impl Store for SqliteStore {
    fn info(&self) -> StoreInfo {
        let mut s = StoreInfo {
            candidate: self.name.clone(),
            engine: "sqlite".into(),
            engine_version: rusqlite::version().to_string(),
            bulk_path: "prepared INSERT per row inside one transaction (rusqlite, bundled SQLite); indexes and ANALYZE after load".into(),
            manifest_variant: self.manifest.as_str().into(),
            graph_variant: self.graph.clone(),
            ..Default::default()
        };
        for (k, v) in [
            ("journal_mode", "WAL"),
            ("synchronous", "NORMAL"),
            ("busy_timeout_ms", "5000"),
            ("statement_cache", "128"),
        ] {
            s.settings.insert(k.into(), v.into());
        }
        s.settings.insert("cache_size".into(), format!("-{CACHE_KIB} (KiB, i.e. 128 MiB)"));
        if let Some(c) = &self.conn {
            for p in ["page_size", "temp_store", "mmap_size", "automatic_index"] {
                if let Ok(v) = c.pragma_query_value(None, p, |r| r.get::<_, i64>(0)) {
                    s.settings.insert(p.into(), v.to_string());
                }
            }
            if let Ok(v) = c.query_row("SELECT group_concat(compile_options, ' ') FROM pragma_compile_options", [], |r| r.get::<_, String>(0)) {
                s.settings.insert("compile_options".into(), v);
            }
        }
        s
    }

    fn w1_bulk_load(&mut self, init: &InitialLoad) -> Result<LoadStats> {
        let t0 = Instant::now();
        self.c().execute_batch(sqlf!("schema"))?;
        let mut rows = 0u64;
        {
            let conn = self.conn.as_mut().unwrap();
            let tx = conn.transaction()?;
            {
                let b = &init.base;
                let mut st = tx.prepare_cached("INSERT INTO repo VALUES (?1, ?2)")?;
                for r in &b.repos {
                    st.execute(params![r.id, r.name])?;
                }
                let mut st = tx.prepare_cached("INSERT INTO unit VALUES (?1, ?2, ?3, ?4)")?;
                for u in &b.units {
                    st.execute(params![u.id, u.repo_id, u.kind.as_str(), u.path])?;
                }
                let mut st = tx.prepare_cached("INSERT INTO entity VALUES (?1, ?2, ?3, ?4)")?;
                for e in &b.entities {
                    st.execute(params![e.id, e.repo_id, e.kind, e.key])?;
                }
                let mut st = tx.prepare_cached("INSERT INTO requirement VALUES (?1, ?2)")?;
                for r in &b.requirements {
                    st.execute(params![r.id, r.key])?;
                }
                rows += (b.repos.len() + b.units.len() + b.entities.len() + b.requirements.len()) as u64;
                for c in &init.commits {
                    rows += Self::insert_commit(&tx, c, self.manifest, true)?;
                }
                for c in &init.eval {
                    rows += Self::insert_commit(&tx, c, self.manifest, false)?;
                }
            }
            tx.commit()?;
        }
        let t1 = Instant::now();
        self.c().execute_batch(sqlf!("indexes"))?;
        let t2 = Instant::now();
        self.c().execute_batch("ANALYZE")?;
        let t3 = Instant::now();
        Ok(LoadStats {
            rows,
            insert_s: (t1 - t0).as_secs_f64(),
            index_s: (t2 - t1).as_secs_f64(),
            analyze_s: (t3 - t2).as_secs_f64(),
            total_s: (t3 - t0).as_secs_f64(),
        })
    }

    fn w2_commit(&mut self, c: &CommitWrite) -> Result<()> {
        let manifest = self.manifest;
        let conn = self.conn.as_mut().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::insert_commit(&tx, c, manifest, true)?;
        tx.commit()?;
        Ok(())
    }

    fn w3_status(&mut self, claim: Id, new_status: Status, at: i64) -> Result<()> {
        let conn = self.conn.as_mut().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let old: String = tx.prepare_cached(sqlf!("w3_select"))?.query_row(params![claim], |r| r.get(0))?;
        tx.prepare_cached(sqlf!("w3_update"))?.execute(params![claim, new_status.as_str()])?;
        tx.prepare_cached(sqlf!("w3_history"))?.execute(params![claim, at, old, new_status.as_str()])?;
        tx.commit()?;
        Ok(())
    }

    fn w4_append(&mut self, run: &Run, calls: &[LlmCall], blob: &Blob) -> Result<()> {
        let conn = self.conn.as_mut().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.prepare_cached("INSERT INTO run VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![run.id, run.repo_id, run.commit_id, run.started_at, run.tool_versions])?;
        {
            let mut st = tx.prepare_cached("INSERT INTO llm_call VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            for l in calls {
                st.execute(params![l.id, l.run_id, l.model, l.tokens_in, l.tokens_out, l.cost, l.ms])?;
            }
        }
        tx.prepare_cached("INSERT INTO blob VALUES (?1, ?2)")?.execute(params![blob.id, blob.bytes()])?;
        tx.commit()?;
        Ok(())
    }

    fn analyze(&mut self) -> Result<f64> {
        let t = Instant::now();
        self.c().execute_batch("ANALYZE")?;
        Ok(t.elapsed().as_secs_f64())
    }

    fn set_graph_variant(&mut self, v: &str) {
        self.graph = v.to_string();
    }
    fn graph_variants(&self) -> Vec<String> {
        GRAPH_VARIANTS.iter().map(|s| s.to_string()).collect()
    }
    fn set_deadline(&mut self, d: Option<Duration>) {
        self.deadline = d;
    }

    fn resolve_snapshot_only(&mut self, snap: &[Id]) -> Result<u64> {
        self.resolve(snap, false)?;
        let n: i64 = if self.manifest == Manifest::Delta {
            self.c().query_row("SELECT count(*) FROM temp.snap_uv", [], |r| r.get(0))?
        } else {
            self.c().prepare_cached(&self.q("SELECT count(*) FROM {snap}"))?.query_row(params![arr(snap)], |r| r.get(0))?
        };
        Ok(n as u64)
    }

    fn connect(&self) -> Result<Box<dyn Store>> {
        Ok(Box::new(self.connect_record()?))
    }

    fn disk(&mut self) -> Result<DiskReport> {
        let mut rep = DiskReport::default();
        let dir = self.path.parent().unwrap().to_path_buf();
        let stem = self.path.file_name().unwrap().to_string_lossy().to_string();
        for e in std::fs::read_dir(&dir)?.flatten() {
            if e.file_name().to_string_lossy().starts_with(&stem) {
                rep.dir_bytes += e.metadata()?.len();
            }
        }
        let mut owner: HashMap<String, (String, bool)> = HashMap::new();
        {
            let mut st = self.c().prepare("SELECT name, tbl_name, type FROM sqlite_master WHERE type IN ('table', 'index')")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            for r in rows {
                let (n, t, ty) = r?;
                owner.insert(n, (t, ty == "index"));
            }
        }
        let mut agg: std::collections::BTreeMap<String, (u64, u64)> = Default::default();
        {
            let mut st = self.c().prepare("SELECT name, sum(pgsize) FROM dbstat GROUP BY name")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for r in rows {
                let (n, sz) = r?;
                let (t, is_idx) = owner.get(&n).cloned().unwrap_or((n.clone(), false));
                let e = agg.entry(t).or_default();
                if is_idx {
                    e.1 += sz as u64
                } else {
                    e.0 += sz as u64
                }
            }
        }
        for (t, (tb, ib)) in agg {
            if t.starts_with("sqlite_") {
                continue;
            }
            let n: i64 = self.c().query_row(&format!("SELECT count(*) FROM \"{t}\""), [], |r| r.get(0)).unwrap_or(0);
            rep.tables.push((t, tb, ib, n as u64));
        }
        Ok(rep)
    }

    fn engine_memory(&self) -> Option<u64> {
        Some(unsafe { rusqlite::ffi::sqlite3_memory_used() } as u64)
    }

    fn shutdown(&mut self) -> Result<()> {
        if let Some(c) = self.conn.take() {
            c.close().map_err(|(_, e)| anyhow!(e))?;
        }
        Ok(())
    }
    fn restart(&mut self) -> Result<()> {
        self.reopen()
    }
    fn destroy(&mut self) -> Result<()> {
        self.shutdown()?;
        let dir = self.path.parent().unwrap().to_path_buf();
        let stem = self.path.file_name().unwrap().to_string_lossy().to_string();
        for e in std::fs::read_dir(&dir)?.flatten() {
            if e.file_name().to_string_lossy().starts_with(&stem) {
                std::fs::remove_file(e.path()).with_context(|| format!("remove {:?}", e.path()))?;
            }
        }
        Ok(())
    }
}

impl RecordStore for SqliteStore {
    fn connect_record(&self) -> Result<Self> {
        let mut s = match self.e3_sync_full {
            None => SqliteStore::open(self.path.clone(), self.manifest, &self.name)?,
            Some(full) => SqliteStore::open_e3(self.path.clone(), self.manifest, &self.name, full)?,
        };
        s.graph = self.graph.clone();
        Ok(s)
    }
    fn record_name(&self) -> String {
        self.name.clone()
    }

    fn snapshot_graph(&mut self, snap: &[Id]) -> Result<(Vec<NodeRow>, Vec<EdgeRow>)> {
        self.resolve(snap, false)?;
        let nodes = {
            let mut st = self.c().prepare_cached(sqlf!("proj_nodes"))?;
            let rows = st.query_map(params![arr(snap)], |r| Ok(NodeRow { id: r.get(0)?, kind: r.get(1)? }))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        let edges = {
            let mut st = self.c().prepare_cached(&self.q(sqlf!("proj_edges")))?;
            let rows = st.query_map(params![arr(snap)], |r| Ok(EdgeRow { claim_id: r.get(0)?, key: r.get(1)?, src: r.get(2)?, dst: r.get(3)?, status: Status::parse(&r.get::<_, String>(4)?) }))?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        Ok((nodes, edges))
    }

    fn snapshot_uvs(&mut self, snap: &[Id]) -> Result<Vec<Id>> {
        self.resolve(snap, false)?;
        let mut st = self.c().prepare_cached(&self.q(sqlf!("snap_uvs")))?;
        let rows = st.query_map(params![arr(snap)], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn uv_edges(&mut self, uvs: &[Id]) -> Result<Vec<EdgeRow>> {
        let mut st = self.c().prepare_cached(sqlf!("uv_edges"))?;
        let rows = st.query_map(params![arr(uvs)], |r| Ok(EdgeRow { claim_id: r.get(0)?, key: r.get(1)?, src: r.get(2)?, dst: r.get(3)?, status: Status::parse(&r.get::<_, String>(4)?) }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn uv_edge_ids(&mut self, uvs: &[Id]) -> Result<Vec<Id>> {
        let mut st = self.c().prepare_cached(sqlf!("uv_edge_ids"))?;
        let rows = st.query_map(params![arr(uvs)], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn evidence_for(&mut self, claims: &[Id]) -> Result<HashMap<Id, Vec<Locator>>> {
        Ok(group_evidence(self.locators_rows(sqlf!("evidence"), arr(claims))?))
    }

    fn q4_seed(&mut self, path: &str, snap: &[Id]) -> Result<Vec<(Id, Id, Option<Id>)>> {
        self.resolve(snap, false)?;
        let mut st = self.c().prepare_cached(&self.q(sqlf!("q4_seed")))?;
        let rows = st.query_map(params![arr(snap), path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q4_reqs(&mut self, entities: &[Id], snap: &[Id]) -> Result<Vec<Id>> {
        let mut st = self.c().prepare_cached(&self.q(sqlf!("q4_reqs")))?;
        let rows = st.query_map(params![arr(snap), arr(entities)], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn q6_claims(&mut self, nodes: &[Id], snap: &[Id]) -> Result<Vec<ClaimRow>> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("q6_claims"));
        let mut out = Vec::new();
        {
            let mut st = self.c().prepare_cached(&sql)?;
            let mut rows = st.query(params![arr(snap), arr(nodes)])?;
            while let Some(r) = rows.next()? {
                out.push(ClaimRow {
                    id: r.get(0)?,
                    key: r.get(1)?,
                    subject_id: r.get(2)?,
                    predicate: r.get(3)?,
                    object_id: r.get(4)?,
                    value: r.get(5)?,
                    status: Status::parse(&r.get::<_, String>(6)?),
                    evidence: vec![],
                });
            }
        }
        let ids: Vec<Id> = out.iter().map(|c| c.id).collect();
        let ev = self.evidence_for(&ids)?;
        for c in out.iter_mut() {
            c.evidence = ev.get(&c.id).cloned().unwrap_or_default();
        }
        Ok(out)
    }

    fn node_rows(&mut self, ids: &[Id]) -> Result<Vec<NodeRow>> {
        let mut st = self.c().prepare_cached(sqlf!("node_rows"))?;
        let rows = st.query_map(params![arr(ids)], |r| Ok(NodeRow { id: r.get(0)?, kind: r.get(1)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn commit_repo_ids(&mut self, commits: &[Id]) -> Result<HashMap<Id, Id>> {
        let mut st = self.c().prepare_cached(sqlf!("commit_repos"))?;
        let rows = st.query_map(params![arr(commits)], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<HashMap<_, _>, _>>()?)
    }

    fn ref_get(&mut self, repo: Id, name: &str) -> Result<Option<Id>> {
        Ok(self.c().prepare_cached(sqlf!("ref_get"))?.query_row(params![repo, name], |r| r.get(0)).optional()?)
    }

    fn ref_set(&mut self, repo: Id, name: &str, head: Id) -> Result<()> {
        self.c().prepare_cached(sqlf!("ref_set"))?.execute(params![repo, name, head])?;
        Ok(())
    }

    fn w2_commit_ref(&mut self, c: &CommitWrite, expected_old: Option<Id>) -> Result<bool> {
        let manifest = self.manifest;
        let conn = self.conn.as_mut().unwrap();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::insert_commit(&tx, c, manifest, true)?;
        let n = match expected_old {
            Some(old) => tx.prepare_cached(sqlf!("ref_cas"))?.execute(params![c.commit.repo_id, c.ref_name, old, c.commit.id])?,
            None => tx.prepare_cached(sqlf!("ref_create"))?.execute(params![c.commit.repo_id, c.ref_name, c.commit.id])?,
        };
        if n == 0 {
            tx.rollback()?;
            return Ok(false);
        }
        pause_before_commit(c);
        tx.commit()?;
        Ok(true)
    }

    fn presence(&mut self, c: &CommitWrite) -> Result<Presence> {
        let uvs: Vec<Id> = c.unit_versions.iter().map(|u| u.id).collect();
        let claims: Vec<Id> = c.claims.iter().map(|x| x.id).collect();
        let ev: Vec<Id> = c.evidence.iter().map(|x| x.id).collect();
        let blobs: Vec<Id> = c.blobs.iter().map(|x| x.id).collect();
        let r = self.c().prepare_cached(sqlf!("presence"))?.query_row(params![c.commit.id, c.run.id, arr(&uvs), arr(&claims), arr(&ev), arr(&blobs)], |r| {
            Ok(Presence {
                commit_row: r.get::<_, i64>(0)? as u64,
                run_row: r.get::<_, i64>(1)? as u64,
                unit_versions: r.get::<_, i64>(2)? as u64,
                claims: r.get::<_, i64>(3)? as u64,
                evidence: r.get::<_, i64>(4)? as u64,
                blobs: r.get::<_, i64>(5)? as u64,
                manifest_rows: r.get::<_, i64>(6)? as u64,
            })
        })?;
        Ok(r)
    }

    fn claim_status(&mut self, ids: &[Id]) -> Result<HashMap<Id, Status>> {
        self.statuses(ids)
    }

    fn checkpoint(&mut self) -> Result<CheckpointReport> {
        let before = self.wal_bytes()?;
        let t = Instant::now();
        let (busy, log, done): (i64, i64, i64) = self.c().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let elapsed_s = t.elapsed().as_secs_f64();
        Ok(CheckpointReport { wal_bytes_before: before, wal_bytes_after: self.wal_bytes()?, elapsed_s, outcome: format!("busy={busy} log_frames={log} checkpointed_frames={done}") })
    }

    fn wal_bytes(&mut self) -> Result<u64> {
        Ok(std::fs::metadata(format!("{}-wal", self.path.display())).map(|m| m.len()).unwrap_or(0))
    }

    fn rows_text(&mut self, sql: &str, ids: Option<&[Id]>) -> Result<Vec<String>> {
        let sql = expand_ids(sql, Engine::Sqlite);
        let mut st = self.c().prepare(&sql)?;
        let n = st.column_count();
        let mut rows = match ids {
            Some(i) => st.query(params![arr(i)])?,
            None => st.query([])?,
        };
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let mut f: Vec<String> = Vec::with_capacity(n);
            for k in 0..n {
                f.push(match r.get::<_, Value>(k)? {
                    Value::Null => render_null(),
                    Value::Integer(x) => render_i(x),
                    Value::Real(x) => render_f(x),
                    Value::Text(t) => t,
                    Value::Blob(b) => render_bytes(&b),
                });
            }
            out.push(f.join(&SEP.to_string()));
        }
        Ok(out)
    }

    fn exec_raw(&mut self, sql: &str) -> Result<()> {
        self.c().execute_batch(sql)?;
        Ok(())
    }

    fn insert_entity(&mut self, e: &Entity) -> Result<()> {
        self.c().execute("INSERT INTO entity VALUES (?1, ?2, ?3, ?4)", params![e.id, e.repo_id, e.kind, e.key])?;
        Ok(())
    }

    fn effective_settings(&mut self) -> Result<std::collections::BTreeMap<String, String>> {
        let mut m = std::collections::BTreeMap::new();
        for p in ["journal_mode", "synchronous", "temp_store", "journal_size_limit", "cache_size", "busy_timeout", "wal_autocheckpoint", "page_size"] {
            let v: String = self.c().query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, rusqlite::types::Value>(0)).map(|v| match v {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Text(t) => t,
                other => format!("{other:?}"),
            })?;
            m.insert(p.to_string(), v);
        }
        m.insert("graph_variant".into(), self.graph.clone());
        m.insert("sqlite_version".into(), rusqlite::version().to_string());
        Ok(m)
    }
}
