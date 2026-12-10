//! Candidate `pg`: PostgreSQL run by `postgresql_embedded` as a child process (binaries under
//! `.tools/postgresql`, data under `data/`), queried with the synchronous `postgres` client.

use super::*;
use crate::model::*;
use crate::store::*;
use anyhow::{Context, Result};
use postgres::binary_copy::BinaryCopyInWriter;
use postgres::fallible_iterator::FallibleIterator;
use postgres::types::{ToSql, Type};
use postgres::{Client, NoTls, Statement};
use postgresql_embedded::blocking::PostgreSQL;
use postgresql_embedded::{Settings, VersionReq};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

macro_rules! sqlf {
    ($n:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/sql/pg/", $n, ".sql"))
    };
}

const PASSWORD: &str = "bench-local-only";
const DB: &str = "bench";

pub struct PgServer {
    pg: Option<PostgreSQL>,
    pub port: u16,
    pub data_dir: PathBuf,
    pub install_dir: PathBuf,
    pub timings: Vec<(String, f64)>,
}

impl PgServer {
    /// Install (first time only: downloads the binaries), initdb, start, create the database.
    pub fn start_new(root: &Path, name: &str) -> Result<PgServer> {
        let install_dir = root.join(".tools").join("postgresql");
        let data_dir = root.join("data").join(format!("pg-{name}"));
        if data_dir.exists() {
            std::fs::remove_dir_all(&data_dir)?;
        }
        std::fs::create_dir_all(root.join("data"))?;
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let mut settings = Settings::new();
        settings.version = VersionReq::parse("=17")?;
        settings.installation_dir = install_dir.clone();
        settings.data_dir = data_dir.clone();
        settings.password_file = root.join("data").join(format!("pg-{name}.pgpass"));
        settings.password = PASSWORD.into();
        settings.port = port;
        settings.host = "localhost".into();
        settings.temporary = false;
        settings.timeout = Some(Duration::from_secs(300));
        settings.configuration.insert("listen_addresses".into(), "localhost".into());
        settings.configuration.insert("fsync".into(), "on".into());
        settings.configuration.insert("synchronous_commit".into(), "on".into());
        // Experiments only (recorded in the results through pg_settings): BENCH_PG_CONF="k=v,k=v"
        if let Ok(extra) = std::env::var("BENCH_PG_CONF") {
            for kv in extra.split(',').filter(|s| !s.is_empty()) {
                if let Some((k, v)) = kv.split_once('=') {
                    settings.configuration.insert(k.trim().into(), v.trim().into());
                }
            }
        }
        let mut pg = PostgreSQL::new(settings);
        let mut timings = Vec::new();
        let t = Instant::now();
        pg.setup().context("postgresql_embedded setup (download + initdb)")?;
        timings.push(("setup_s".into(), t.elapsed().as_secs_f64()));
        let t = Instant::now();
        pg.start().context("postgresql_embedded start")?;
        timings.push(("start_s".into(), t.elapsed().as_secs_f64()));
        let t = Instant::now();
        pg.create_database(DB)?;
        timings.push(("create_database_s".into(), t.elapsed().as_secs_f64()));
        let install_dir = pg.settings().installation_dir.clone();
        Ok(PgServer { pg: Some(pg), port, data_dir, install_dir, timings })
    }

    pub fn connect(&self) -> Result<Client> {
        let mut c = Client::connect(&format!("host=localhost port={} user=postgres password={PASSWORD} dbname={DB}", self.port), NoTls)?;
        c.batch_execute(sqlf!("session"))?;
        Ok(c)
    }

    pub fn postmaster_pid(&self) -> Option<u32> {
        std::fs::read_to_string(self.data_dir.join("postmaster.pid")).ok()?.lines().next()?.trim().parse().ok()
    }

    pub fn stop(&mut self) -> Result<()> {
        if let Some(pg) = &self.pg {
            pg.stop()?;
        }
        Ok(())
    }
    pub fn start(&mut self) -> Result<()> {
        if let Some(pg) = &mut self.pg {
            pg.start()?;
        }
        Ok(())
    }
}

impl Drop for PgServer {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// The server behind a store: the original benchmark's `postgresql_embedded` lifecycle, or the
/// E3 lifecycle we own (`lifecycle::Cluster`).
pub enum Server {
    Embedded(PgServer),
    Managed(super::lifecycle::Cluster),
}

impl Server {
    pub fn connect(&self) -> Result<Client> {
        let mut c = match self {
            Server::Embedded(s) => return s.connect(),
            Server::Managed(c) => c.connect()?,
        };
        c.batch_execute(sqlf!("session"))?;
        Ok(c)
    }
    pub fn data_dir(&self) -> PathBuf {
        match self {
            Server::Embedded(s) => s.data_dir.clone(),
            Server::Managed(c) => c.data.clone(),
        }
    }
    pub fn postmaster_pid(&self) -> Option<u32> {
        match self {
            Server::Embedded(s) => s.postmaster_pid(),
            Server::Managed(c) => c.postmaster_pid(),
        }
    }
    pub fn stop(&mut self) -> Result<()> {
        match self {
            Server::Embedded(s) => s.stop(),
            Server::Managed(c) => c.stop(),
        }
    }
    pub fn start(&mut self) -> Result<()> {
        match self {
            Server::Embedded(s) => s.start(),
            Server::Managed(c) => c.ensure_running().map(|_| ()),
        }
    }
    pub fn install_dir(&self) -> PathBuf {
        match self {
            Server::Embedded(s) => s.install_dir.clone(),
            Server::Managed(c) => c.bin.parent().unwrap().to_path_buf(),
        }
    }
}

pub struct PgStore {
    server: Arc<Mutex<Server>>,
    client: Option<Client>,
    stmts: HashMap<String, Statement>,
    manifest: Manifest,
    graph: String,
    deadline: Option<Duration>,
    name: String,
}

fn map_err(e: postgres::Error) -> anyhow::Error {
    if e.code() == Some(&postgres::error::SqlState::QUERY_CANCELED) {
        return anyhow::Error::new(Timeout);
    }
    anyhow::Error::new(e)
}

type P<'a> = &'a (dyn ToSql + Sync);

impl PgStore {
    pub fn create(root: &Path, name: &str, manifest: Manifest) -> Result<PgStore> {
        let server = PgServer::start_new(root, name)?;
        let client = server.connect()?;
        Ok(PgStore {
            server: Arc::new(Mutex::new(Server::Embedded(server))),
            client: Some(client),
            stmts: HashMap::new(),
            manifest,
            graph: "cte".into(),
            deadline: None,
            name: name.to_string(),
        })
    }

    /// E3: a store on a cluster managed by `lifecycle` (started or reused here), `step` graph
    /// formulation.
    pub fn open_managed(cluster: super::lifecycle::Cluster, manifest: Manifest, name: &str) -> Result<(PgStore, super::lifecycle::StartReport)> {
        let rep = cluster.ensure_running()?;
        let server = Server::Managed(cluster);
        let client = server.connect()?;
        Ok((PgStore { server: Arc::new(Mutex::new(server)), client: Some(client), stmts: HashMap::new(), manifest, graph: "step".into(), deadline: None, name: name.to_string() }, rep))
    }

    pub fn graph_variant(&self) -> &str {
        &self.graph
    }

    /// E3 fixture transfer helpers.
    pub fn exec_batch(&mut self, sql: &str) -> Result<()> {
        self.cl().batch_execute(sql)?;
        Ok(())
    }
    pub fn schema_sql() -> &'static str {
        sqlf!("schema")
    }
    pub fn indexes_sql() -> &'static str {
        sqlf!("indexes")
    }
    pub fn copy_in_text(&mut self, table: &str, data: &[u8]) -> Result<u64> {
        use std::io::Write;
        let mut w = self.cl().copy_in(&format!("COPY {table} FROM STDIN"))?;
        w.write_all(data)?;
        Ok(w.finish()?)
    }
    pub fn column_types(&mut self, table: &str) -> Result<Vec<(String, String)>> {
        let rows = self.cl().query("SELECT column_name::text, data_type::text FROM information_schema.columns WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position", &[&table])?;
        Ok(rows.iter().map(|r| (r.get(0), r.get(1))).collect())
    }
    pub fn count(&mut self, table: &str) -> Result<i64> {
        Ok(self.cl().query_one(&format!("SELECT count(*) FROM {table}"), &[])?.get(0))
    }

    pub fn server_timings(&self) -> Vec<(String, f64)> {
        match &*self.server.lock().unwrap() {
            Server::Embedded(s) => s.timings.clone(),
            Server::Managed(_) => vec![],
        }
    }

    fn cl(&mut self) -> &mut Client {
        self.client.as_mut().expect("client open")
    }

    fn st(&mut self, sql: &str) -> Result<Statement> {
        if let Some(s) = self.stmts.get(sql) {
            return Ok(s.clone());
        }
        let s = self.client.as_mut().unwrap().prepare(sql).with_context(|| format!("prepare: {sql}"))?;
        self.stmts.insert(sql.to_string(), s.clone());
        Ok(s)
    }

    fn q(&self, sql: &str) -> String {
        expand(sql, Engine::Pg, self.manifest, &self.graph)
    }

    fn query(&mut self, sql: &str, params: &[P]) -> Result<Vec<postgres::Row>> {
        let st = self.st(sql)?;
        self.cl().query(&st, params).map_err(map_err)
    }

    fn exec(&mut self, sql: &str, params: &[P]) -> Result<u64> {
        let st = self.st(sql)?;
        self.cl().execute(&st, params).map_err(map_err)
    }

    fn resolve(&mut self, snap: &[Id], b: bool) -> Result<()> {
        if self.manifest == Manifest::Flat {
            return Ok(());
        }
        let t = if b { "snap_uv_b" } else { "snap_uv" };
        self.cl().batch_execute(&format!("TRUNCATE {t}"))?;
        let snap = snap.to_vec();
        self.exec(&sqlf!("resolve").replace("{table}", t), &[&snap])?;
        self.cl().batch_execute(&format!("ANALYZE {t}"))?;
        Ok(())
    }

    fn fill_edges(&mut self, snap: &[Id]) -> Result<()> {
        self.cl().batch_execute("TRUNCATE edges")?;
        let sql = expand(sqlf!("fill_edges"), Engine::Pg, self.manifest, "temp");
        let snap = snap.to_vec();
        self.exec(&sql, &[&snap])?;
        self.cl().batch_execute("ANALYZE edges")?;
        Ok(())
    }

    fn graph_prep(&mut self, snap: &[Id]) -> Result<()> {
        self.resolve(snap, false)?;
        if self.graph == "temp" {
            self.fill_edges(snap)?;
        }
        Ok(())
    }

    fn statuses(&mut self, ids: &[Id]) -> Result<HashMap<Id, Status>> {
        let ids = ids.to_vec();
        let rows = self.query(sqlf!("claim_status"), &[&ids])?;
        Ok(rows.iter().map(|r| (r.get::<_, i64>(0), Status::parse(r.get::<_, &str>(1)))).collect())
    }

    fn claim_rows(rows: Vec<postgres::Row>) -> Vec<ClaimRow> {
        rows.iter()
            .map(|r| ClaimRow {
                id: r.get(0),
                key: r.get(1),
                subject_id: r.get(2),
                predicate: r.get(3),
                object_id: r.get(4),
                value: r.get(5),
                status: Status::parse(r.get::<_, &str>(6)),
                evidence: vec![],
            })
            .collect()
    }

    fn attach_evidence(&mut self, mut v: Vec<ClaimRow>) -> Result<Vec<ClaimRow>> {
        let ids: Vec<Id> = v.iter().map(|c| c.id).collect();
        let ev = self.evidence_for(&ids)?;
        for c in v.iter_mut() {
            c.evidence = ev.get(&c.id).cloned().unwrap_or_default();
        }
        Ok(v)
    }

    /// COPY (binary) every row of the given commits, table by table, inside `tx`.
    fn copy_commits(tx: &mut postgres::Transaction, commits: &[&CommitWrite], manifest: Manifest, with_commit_rows: bool) -> Result<u64> {
        use Type as T;
        let mut n = 0u64;
        macro_rules! copy {
            ($table:literal, $types:expr, $body:expr) => {{
                let w = tx.copy_in(concat!("COPY ", $table, " FROM STDIN (FORMAT binary)"))?;
                let mut w = BinaryCopyInWriter::new(w, $types);
                let f: &mut dyn FnMut(&mut BinaryCopyInWriter) -> Result<()> = &mut $body;
                f(&mut w)?;
                n += w.finish()?;
            }};
        }
        if with_commit_rows {
            copy!("commits", &[T::INT8, T::INT8, T::TEXT, T::INT8, T::INT8], |w| {
                for c in commits {
                    w.write(&[&c.commit.id, &c.commit.repo_id, &c.commit.sha, &c.fp_depth, &c.checkpoint_id])?;
                }
                Ok(())
            });
            copy!("commit_parent", &[T::INT8, T::INT8, T::INT4], |w| {
                for c in commits {
                    for p in &c.parents {
                        w.write(&[&p.commit_id, &p.parent_id, &p.ord])?;
                    }
                }
                Ok(())
            });
        }
        copy!("run", &[T::INT8, T::INT8, T::INT8, T::INT8, T::TEXT], |w| {
            for c in commits {
                let r = &c.run;
                w.write(&[&r.id, &r.repo_id, &r.commit_id, &r.started_at, &r.tool_versions])?;
            }
            Ok(())
        });
        copy!("llm_call", &[T::INT8, T::INT8, T::TEXT, T::INT8, T::INT8, T::INT8, T::INT8], |w| {
            for c in commits {
                for l in &c.llm_calls {
                    w.write(&[&l.id, &l.run_id, &l.model, &l.tokens_in, &l.tokens_out, &l.cost, &l.ms])?;
                }
            }
            Ok(())
        });
        copy!("blob", &[T::INT8, T::BYTEA], |w| {
            for c in commits {
                for b in &c.blobs {
                    w.write(&[&b.id, &b.bytes()])?;
                }
            }
            Ok(())
        });
        copy!("unit_version", &[T::INT8, T::INT8, T::INT8], |w| {
            for c in commits {
                for u in &c.unit_versions {
                    w.write(&[&u.id, &u.unit_id, &u.content_hash])?;
                }
            }
            Ok(())
        });
        copy!("claim", &[T::INT8, T::INT8, T::INT8, T::INT8, T::INT8, T::TEXT, T::INT8, T::TEXT, T::TEXT, T::FLOAT8], |w| {
            for c in commits {
                for x in &c.claims {
                    w.write(&[&x.id, &x.key, &x.unit_version_id, &x.run_id, &x.subject_id, &x.predicate, &x.object_id, &x.value, &x.status.as_str(), &x.confidence])?;
                }
            }
            Ok(())
        });
        copy!("evidence", &[T::INT8, T::INT8, T::TEXT, T::TEXT, T::INT4, T::INT4, T::INT8], |w| {
            for c in commits {
                for e in &c.evidence {
                    w.write(&[&e.id, &e.claim_id, &e.kind, &e.path, &e.line_start, &e.line_end, &e.blob_id])?;
                }
            }
            Ok(())
        });
        copy!("claim_link", &[T::INT8, T::TEXT, T::INT8], |w| {
            for c in commits {
                for l in &c.links {
                    w.write(&[&l.src_claim_id, &l.kind, &l.dst_claim_id])?;
                }
            }
            Ok(())
        });
        copy!("requirement_claim", &[T::INT8, T::INT8, T::TEXT], |w| {
            for c in commits {
                for r in &c.req_claims {
                    w.write(&[&r.requirement_id, &r.claim_id, &r.role])?;
                }
            }
            Ok(())
        });
        copy!("claim_status_history", &[T::INT8, T::INT8, T::TEXT, T::TEXT, T::TEXT], |w| {
            for c in commits {
                for h in &c.status_hist {
                    w.write(&[&h.claim_id, &h.at, &h.old_status.as_str(), &h.new_status.as_str(), &h.actor])?;
                }
            }
            Ok(())
        });
        if with_commit_rows {
            match manifest {
                Manifest::Flat => copy!("commit_unit", &[T::INT8, T::INT8], |w| {
                    for c in commits {
                        for (_, uv) in &c.manifest {
                            w.write(&[&c.commit.id, uv])?;
                        }
                    }
                    Ok(())
                }),
                Manifest::Delta => {
                    copy!("manifest_full", &[T::INT8, T::INT8, T::INT8], |w| {
                        for c in commits.iter().filter(|c| c.is_checkpoint()) {
                            for (u, uv) in &c.manifest {
                                w.write(&[&c.commit.id, u, uv])?;
                            }
                        }
                        Ok(())
                    });
                    copy!("manifest_delta", &[T::INT8, T::INT8, T::INT8], |w| {
                        for c in commits.iter().filter(|c| !c.is_checkpoint()) {
                            for (u, uv) in &c.delta {
                                w.write(&[&c.commit.id, u, uv])?;
                            }
                        }
                        Ok(())
                    });
                }
            }
        }
        Ok(n)
    }
}

impl Reads for PgStore {
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult> {
        self.graph_prep(snap)?;
        let sql = self.q(sqlf!("q1_paths"));
        let s = snap.to_vec();
        let h = max_hops as i32;
        let rows = self.query(&sql, &[&s, &category, &h])?;
        let paths: Vec<Vec<Id>> = rows.iter().map(|r| r.get::<_, Vec<i64>>(0)).collect();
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
        let s = snap.to_vec();
        let h = max_hops as i32;
        Ok(self.query(&sql, &[&s, &category, &h])?.iter().map(|r| r.get(0)).collect())
    }

    fn q2_flow_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        self.resolve(a, false)?;
        self.resolve(b, true)?;
        let sql = self.q(sqlf!("q2_flow_diff"));
        let (a, b) = (a.to_vec(), b.to_vec());
        Ok(self.query(&sql, &[&a, &b])?.iter().map(|r| DiffRow { side: r.get::<_, i32>(0) as u8, key: r.get(1), status: Status::parse(r.get::<_, &str>(2)) }).collect())
    }

    fn q2_edge_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        self.resolve(a, false)?;
        self.resolve(b, true)?;
        let sql = self.q(sqlf!("q2_edge_diff"));
        let (a, b) = (a.to_vec(), b.to_vec());
        Ok(self.query(&sql, &[&a, &b])?.iter().map(|r| DiffRow { side: r.get::<_, i32>(0) as u8, key: r.get(1), status: Status::parse(r.get::<_, &str>(2)) }).collect())
    }

    fn q3_requirement(&mut self, req: Id, snap: &[Id]) -> Result<Vec<ReqClaimRow>> {
        self.resolve(snap, false)?;
        let s = snap.to_vec();
        let sql = self.q(sqlf!("q3_claims"));
        let mut out: Vec<ReqClaimRow> = self
            .query(&sql, &[&s, &req])?
            .iter()
            .map(|r| ReqClaimRow { claim_id: r.get(0), key: r.get(1), status: Status::parse(r.get::<_, &str>(2)), role: r.get(3), evidence: vec![], links: vec![] })
            .collect();
        let ids: Vec<Id> = out.iter().map(|r| r.claim_id).collect();
        let ev = self.evidence_for(&ids)?;
        let sql = self.q(sqlf!("q3_links"));
        let mut links: HashMap<Id, Vec<LinkedClaim>> = HashMap::new();
        for r in self.query(&sql, &[&s, &ids])? {
            links.entry(r.get(0)).or_default().push(LinkedClaim { kind: r.get(1), dir: r.get::<_, i32>(2) as u8, claim_id: r.get(3), status: Status::parse(r.get::<_, &str>(4)) });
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
        let sql = self.q(sqlf!("q4_down"));
        let sn = snap.to_vec();
        let entities: Vec<Id> = self.query(&sql, &[&sn, &s])?.iter().map(|r| r.get(0)).collect();
        let requirements = self.q4_reqs(&entities, snap)?;
        Ok(Affected { claims, entities, requirements })
    }

    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>> {
        self.resolve(snap, false)?;
        self.fill_edges(snap)?;
        self.cl().batch_execute("TRUNCATE q5_reach")?;
        self.exec(sqlf!("q5_init"), &[])?;
        self.cl().batch_execute("ANALYZE q5_reach")?;
        let mut d = 0i32;
        loop {
            let n = self.exec(sqlf!("q5_step"), &[&d])?;
            if n == 0 {
                break;
            }
            self.cl().batch_execute("ANALYZE q5_reach")?;
            d += 1;
        }
        let rows = self.query(sqlf!("q5_pairs"), &[])?;
        Ok(assemble_leaks(rows.iter().map(|r| (r.get(0), r.get(1), r.get::<_, i32>(2) as i64, r.get(3))).collect()))
    }

    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>> {
        self.resolve(snap, false)?;
        if self.graph == "temp" {
            self.fill_edges(snap)?;
        }
        let sql = self.q(sqlf!("q6_neigh"));
        let s = snap.to_vec();
        let rows = self.query(&sql, &[&s, &entity])?;
        let v = Self::claim_rows(rows);
        self.attach_evidence(v)
    }

    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("q6_export"));
        let st = self.st(&sql)?;
        let s = snap.to_vec();
        let params: Vec<P> = vec![&s];
        let mut it = self.cl().query_raw(&st, params)?;
        let mut n = 0;
        while let Some(r) = it.next()? {
            let row = ExportRow {
                claim_id: r.get(0),
                key: r.get(1),
                unit_version_id: r.get(2),
                run_id: r.get(3),
                subject_id: r.get(4),
                predicate: r.get(5),
                object_id: r.get(6),
                value: r.get(7),
                status: Status::parse(r.get::<_, &str>(8)),
                confidence: r.get(9),
                evidence_id: r.get(10),
                ev_kind: r.get(11),
                ev_path: r.get(12),
                ev_line_start: r.get(13),
                ev_line_end: r.get(14),
                ev_blob_id: r.get(15),
            };
            sink(&row);
            n += 1;
        }
        Ok(n)
    }

    fn q7_run_diff(&mut self, run1: Id, run2: Id) -> Result<Vec<RunDiffRow>> {
        Ok(self
            .query(sqlf!("q7_run_diff"), &[&run1, &run2])?
            .iter()
            .map(|r| RunDiffRow { key: r.get(0), status1: r.get::<_, Option<&str>>(1).map(Status::parse), status2: r.get::<_, Option<&str>>(2).map(Status::parse) })
            .collect())
    }

    fn q8_runs(&mut self, repo: Id) -> Result<Vec<RunSummary>> {
        Ok(self
            .query(sqlf!("q8_runs"), &[&repo])?
            .iter()
            .map(|r| RunSummary { run_id: r.get(0), commit_id: r.get(1), started_at: r.get(2), calls: r.get(3), tokens_in: r.get(4), tokens_out: r.get(5), cost: r.get(6), ms: r.get(7) })
            .collect())
    }

    fn q8_blob(&mut self, evidence_id: Id) -> Result<Option<Vec<u8>>> {
        Ok(self.query(sqlf!("q8_blob"), &[&evidence_id])?.first().map(|r| r.get(0)))
    }
}

impl Store for PgStore {
    fn info(&self) -> StoreInfo {
        let mut s = StoreInfo {
            candidate: self.name.clone(),
            engine: "postgresql".into(),
            bulk_path: "binary COPY per table inside one transaction (w1 and w2); primary keys, indexes and ANALYZE after w1".into(),
            manifest_variant: self.manifest.as_str().into(),
            graph_variant: self.graph.clone(),
            ..Default::default()
        };
        s.notes.push("server: postgresql_embedded child process, localhost TCP, password auth".into());
        for (k, v) in self.server_timings() {
            s.settings.insert(format!("server_{k}"), format!("{v:.3}"));
        }
        s
    }

    fn w1_bulk_load(&mut self, init: &InitialLoad) -> Result<LoadStats> {
        let t0 = Instant::now();
        let manifest = self.manifest;
        let c = self.cl();
        c.batch_execute(sqlf!("schema"))?;
        let mut rows = 0u64;
        {
            let mut tx = c.transaction()?;
            use Type as T;
            let b = &init.base;
            {
                let mut w = BinaryCopyInWriter::new(tx.copy_in("COPY repo FROM STDIN (FORMAT binary)")?, &[T::INT8, T::TEXT]);
                for r in &b.repos {
                    w.write(&[&r.id, &r.name])?;
                }
                rows += w.finish()?;
                let mut w = BinaryCopyInWriter::new(tx.copy_in("COPY unit FROM STDIN (FORMAT binary)")?, &[T::INT8, T::INT8, T::TEXT, T::TEXT]);
                for u in &b.units {
                    w.write(&[&u.id, &u.repo_id, &u.kind.as_str(), &u.path])?;
                }
                rows += w.finish()?;
                let mut w = BinaryCopyInWriter::new(tx.copy_in("COPY entity FROM STDIN (FORMAT binary)")?, &[T::INT8, T::INT8, T::TEXT, T::TEXT]);
                for e in &b.entities {
                    w.write(&[&e.id, &e.repo_id, &e.kind, &e.key])?;
                }
                rows += w.finish()?;
                let mut w = BinaryCopyInWriter::new(tx.copy_in("COPY requirement FROM STDIN (FORMAT binary)")?, &[T::INT8, T::TEXT]);
                for r in &b.requirements {
                    w.write(&[&r.id, &r.key])?;
                }
                rows += w.finish()?;
            }
            let commits: Vec<&CommitWrite> = init.commits.iter().collect();
            rows += Self::copy_commits(&mut tx, &commits, manifest, true)?;
            let eval: Vec<&CommitWrite> = init.eval.iter().collect();
            rows += Self::copy_commits(&mut tx, &eval, manifest, false)?;
            tx.commit()?;
        }
        let t1 = Instant::now();
        c.batch_execute(sqlf!("indexes"))?;
        let t2 = Instant::now();
        c.batch_execute("ANALYZE")?;
        let t3 = Instant::now();
        // indexes changed the catalog: drop cached plans
        self.stmts.clear();
        Ok(LoadStats { rows, insert_s: (t1 - t0).as_secs_f64(), index_s: (t2 - t1).as_secs_f64(), analyze_s: (t3 - t2).as_secs_f64(), total_s: (t3 - t0).as_secs_f64() })
    }

    fn w2_commit(&mut self, c: &CommitWrite) -> Result<()> {
        let manifest = self.manifest;
        let mut tx = self.cl().transaction()?;
        Self::copy_commits(&mut tx, &[c], manifest, true)?;
        tx.commit()?;
        Ok(())
    }

    fn w3_status(&mut self, claim: Id, new_status: Status, at: i64) -> Result<()> {
        let s1 = self.st(sqlf!("w3_select"))?;
        let s2 = self.st(sqlf!("w3_update"))?;
        let s3 = self.st(sqlf!("w3_history"))?;
        let mut tx = self.cl().transaction()?;
        let old: String = tx.query_one(&s1, &[&claim])?.get(0);
        tx.execute(&s2, &[&claim, &new_status.as_str()])?;
        tx.execute(&s3, &[&claim, &at, &old, &new_status.as_str()])?;
        tx.commit()?;
        Ok(())
    }

    fn w4_append(&mut self, run: &Run, calls: &[LlmCall], blob: &Blob) -> Result<()> {
        let s1 = self.st("INSERT INTO run VALUES ($1, $2, $3, $4, $5)")?;
        let s2 = self.st("INSERT INTO llm_call VALUES ($1, $2, $3, $4, $5, $6, $7)")?;
        let s3 = self.st("INSERT INTO blob VALUES ($1, $2)")?;
        let mut tx = self.cl().transaction()?;
        tx.execute(&s1, &[&run.id, &run.repo_id, &run.commit_id, &run.started_at, &run.tool_versions])?;
        for l in calls {
            tx.execute(&s2, &[&l.id, &l.run_id, &l.model, &l.tokens_in, &l.tokens_out, &l.cost, &l.ms])?;
        }
        tx.execute(&s3, &[&blob.id, &blob.bytes()])?;
        tx.commit()?;
        Ok(())
    }

    fn analyze(&mut self) -> Result<f64> {
        let t = Instant::now();
        self.cl().batch_execute("ANALYZE")?;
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
        let ms = d.map(|d| d.as_millis()).unwrap_or(0);
        let _ = self.cl().batch_execute(&format!("SET statement_timeout = {ms}"));
    }

    fn resolve_snapshot_only(&mut self, snap: &[Id]) -> Result<u64> {
        self.resolve(snap, false)?;
        let sql = self.q("SELECT count(*) FROM {snap} s");
        let s = snap.to_vec();
        Ok(self.query(&sql, &[&s])?[0].get::<_, i64>(0) as u64)
    }

    fn connect(&self) -> Result<Box<dyn Store>> {
        Ok(Box::new(self.connect_record()?))
    }

    fn disk(&mut self) -> Result<DiskReport> {
        let dir = self.server.lock().unwrap().data_dir();
        let mut rep = DiskReport { dir_bytes: dir_size(&dir), tables: vec![] };
        let rows = self.cl().query(
            "SELECT c.relname, pg_table_size(c.oid), pg_indexes_size(c.oid) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE n.nspname = 'public' AND c.relkind = 'r' ORDER BY 1",
            &[],
        )?;
        for r in rows {
            let t: String = r.get(0);
            let cnt: i64 = self.cl().query_one(&format!("SELECT count(*) FROM {t}"), &[])?.get(0);
            rep.tables.push((t, r.get::<_, i64>(1) as u64, r.get::<_, i64>(2) as u64, cnt as u64));
        }
        Ok(rep)
    }

    fn server_pids(&self) -> Vec<u32> {
        self.server.lock().unwrap().postmaster_pid().into_iter().collect()
    }

    fn shutdown(&mut self) -> Result<()> {
        self.client = None;
        self.stmts.clear();
        self.server.lock().unwrap().stop()
    }
    fn restart(&mut self) -> Result<()> {
        self.server.lock().unwrap().start()?;
        self.client = Some(self.server.lock().unwrap().connect()?);
        if let Some(d) = self.deadline {
            self.set_deadline(Some(d));
        }
        Ok(())
    }
    fn destroy(&mut self) -> Result<()> {
        self.client = None;
        let mut s = self.server.lock().unwrap();
        s.stop()?;
        match &mut *s {
            Server::Embedded(e) => {
                e.pg = None;
                let dir = e.data_dir.clone();
                if dir.exists() {
                    std::fs::remove_dir_all(&dir)?;
                }
                let _ = std::fs::remove_file(dir.with_extension("pgpass"));
            }
            Server::Managed(c) => c.destroy()?,
        }
        Ok(())
    }
}

impl PgStore {
    pub fn settings_report(&mut self) -> Result<std::collections::BTreeMap<String, String>> {
        let mut m = std::collections::BTreeMap::new();
        let v: String = self.cl().query_one("SELECT version()", &[])?.get(0);
        m.insert("version()".into(), v);
        for r in self.cl().query("SELECT name, setting || COALESCE(' ' || unit, ''), source FROM pg_settings WHERE source NOT IN ('default', 'override') OR name IN ('shared_buffers', 'work_mem', 'maintenance_work_mem', 'effective_cache_size', 'fsync', 'synchronous_commit', 'jit', 'max_connections', 'wal_level', 'max_wal_size', 'checkpoint_timeout', 'full_page_writes', 'random_page_cost', 'wal_sync_method', 'autovacuum', 'plan_cache_mode') ORDER BY 1", &[])? {
            let n: String = r.get(0);
            let v: String = r.get(1);
            let src: String = r.get(2);
            m.insert(n, format!("{v} ({src})"));
        }
        let jit: bool = self.cl().query_one("SELECT pg_jit_available()", &[])?.get(0);
        m.insert("pg_jit_available()".into(), jit.to_string());
        Ok(m)
    }

    pub fn install_dir(&self) -> PathBuf {
        self.server.lock().unwrap().install_dir()
    }
}

impl RecordStore for PgStore {
    fn connect_record(&self) -> Result<Self> {
        let client = self.server.lock().unwrap().connect()?;
        let mut s = PgStore { server: self.server.clone(), client: Some(client), stmts: HashMap::new(), manifest: self.manifest, graph: self.graph.clone(), deadline: None, name: self.name.clone() };
        if self.deadline.is_some() {
            s.set_deadline(self.deadline);
        }
        Ok(s)
    }
    fn record_name(&self) -> String {
        self.name.clone()
    }

    fn snapshot_graph(&mut self, snap: &[Id]) -> Result<(Vec<NodeRow>, Vec<EdgeRow>)> {
        self.resolve(snap, false)?;
        let s = snap.to_vec();
        let nodes = self.query(sqlf!("proj_nodes"), &[&s])?.iter().map(|r| NodeRow { id: r.get(0), kind: r.get(1) }).collect();
        let sql = self.q(sqlf!("proj_edges"));
        let edges = self
            .query(&sql, &[&s])?
            .iter()
            .map(|r| EdgeRow { claim_id: r.get(0), key: r.get(1), src: r.get(2), dst: r.get(3), status: Status::parse(r.get::<_, &str>(4)) })
            .collect();
        Ok((nodes, edges))
    }

    fn snapshot_uvs(&mut self, snap: &[Id]) -> Result<Vec<Id>> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("snap_uvs"));
        let s = snap.to_vec();
        Ok(self.query(&sql, &[&s])?.iter().map(|r| r.get(0)).collect())
    }

    fn uv_edges(&mut self, uvs: &[Id]) -> Result<Vec<EdgeRow>> {
        let u = uvs.to_vec();
        Ok(self
            .query(sqlf!("uv_edges"), &[&u])?
            .iter()
            .map(|r| EdgeRow { claim_id: r.get(0), key: r.get(1), src: r.get(2), dst: r.get(3), status: Status::parse(r.get::<_, &str>(4)) })
            .collect())
    }

    fn uv_edge_ids(&mut self, uvs: &[Id]) -> Result<Vec<Id>> {
        let u = uvs.to_vec();
        Ok(self.query(sqlf!("uv_edge_ids"), &[&u])?.iter().map(|r| r.get(0)).collect())
    }

    fn evidence_for(&mut self, claims: &[Id]) -> Result<HashMap<Id, Vec<Locator>>> {
        let c = claims.to_vec();
        let rows = self.query(sqlf!("evidence"), &[&c])?;
        Ok(group_evidence(rows.iter().map(|r| (r.get(0), Locator { kind: r.get(1), path: r.get(2), line_start: r.get(3), line_end: r.get(4) })).collect()))
    }

    fn q4_seed(&mut self, path: &str, snap: &[Id]) -> Result<Vec<(Id, Id, Option<Id>)>> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("q4_seed"));
        let s = snap.to_vec();
        Ok(self.query(&sql, &[&s, &path])?.iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect())
    }

    fn q4_reqs(&mut self, entities: &[Id], snap: &[Id]) -> Result<Vec<Id>> {
        let sql = self.q(sqlf!("q4_reqs"));
        let s = snap.to_vec();
        let e = entities.to_vec();
        Ok(self.query(&sql, &[&s, &e])?.iter().map(|r| r.get(0)).collect())
    }

    fn q6_claims(&mut self, nodes: &[Id], snap: &[Id]) -> Result<Vec<ClaimRow>> {
        self.resolve(snap, false)?;
        let sql = self.q(sqlf!("q6_claims"));
        let s = snap.to_vec();
        let n = nodes.to_vec();
        let rows = self.query(&sql, &[&s, &n])?;
        let v = Self::claim_rows(rows);
        self.attach_evidence(v)
    }

    fn node_rows(&mut self, ids: &[Id]) -> Result<Vec<NodeRow>> {
        let i = ids.to_vec();
        Ok(self.query(sqlf!("node_rows"), &[&i])?.iter().map(|r| NodeRow { id: r.get(0), kind: r.get(1) }).collect())
    }

    fn commit_repo_ids(&mut self, commits: &[Id]) -> Result<HashMap<Id, Id>> {
        let i = commits.to_vec();
        Ok(self.query(sqlf!("commit_repos"), &[&i])?.iter().map(|r| (r.get(0), r.get(1))).collect())
    }

    fn ref_get(&mut self, repo: Id, name: &str) -> Result<Option<Id>> {
        Ok(self.query(sqlf!("ref_get"), &[&repo, &name])?.first().map(|r| r.get(0)))
    }

    fn ref_set(&mut self, repo: Id, name: &str, head: Id) -> Result<()> {
        self.exec(sqlf!("ref_set"), &[&repo, &name, &head])?;
        Ok(())
    }

    fn w2_commit_ref(&mut self, c: &CommitWrite, expected_old: Option<Id>) -> Result<bool> {
        let manifest = self.manifest;
        let cas = self.st(sqlf!("ref_cas"))?;
        let create = self.st(sqlf!("ref_create"))?;
        let mut tx = self.cl().transaction()?;
        Self::copy_commits(&mut tx, &[c], manifest, true)?;
        let n = match expected_old {
            Some(old) => tx.execute(&cas, &[&c.commit.repo_id, &c.ref_name, &old, &c.commit.id])?,
            None => tx.execute(&create, &[&c.commit.repo_id, &c.ref_name, &c.commit.id])?,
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
        let r = self.query(sqlf!("presence"), &[&c.commit.id, &c.run.id, &uvs, &claims, &ev, &blobs])?;
        let r = &r[0];
        let g = |i: usize| r.get::<_, i64>(i) as u64;
        Ok(Presence { commit_row: g(0), run_row: g(1), unit_versions: g(2), claims: g(3), evidence: g(4), blobs: g(5), manifest_rows: g(6) })
    }

    fn claim_status(&mut self, ids: &[Id]) -> Result<HashMap<Id, Status>> {
        self.statuses(ids)
    }

    fn checkpoint(&mut self) -> Result<CheckpointReport> {
        let before = self.wal_bytes()?;
        let t = Instant::now();
        self.cl().batch_execute("CHECKPOINT")?;
        let elapsed_s = t.elapsed().as_secs_f64();
        Ok(CheckpointReport { wal_bytes_before: before, wal_bytes_after: self.wal_bytes()?, elapsed_s, outcome: "CHECKPOINT ok".into() })
    }

    fn wal_bytes(&mut self) -> Result<u64> {
        Ok(dir_size(&self.server.lock().unwrap().data_dir().join("pg_wal")))
    }

    fn rows_text(&mut self, sql: &str, ids: Option<&[Id]>) -> Result<Vec<String>> {
        let sql = expand_ids(sql, Engine::Pg);
        let rows = match ids {
            Some(i) => {
                let v = i.to_vec();
                self.cl().query(&sql, &[&v])?
            }
            None => self.cl().query(&sql, &[])?,
        };
        let mut out = vec![];
        for r in rows {
            let mut f: Vec<String> = Vec::with_capacity(r.len());
            for (k, c) in r.columns().iter().enumerate() {
                let t = c.type_();
                f.push(if *t == Type::INT8 {
                    r.get::<_, Option<i64>>(k).map(render_i).unwrap_or_else(render_null)
                } else if *t == Type::INT4 {
                    r.get::<_, Option<i32>>(k).map(|x| render_i(x as i64)).unwrap_or_else(render_null)
                } else if *t == Type::FLOAT8 {
                    r.get::<_, Option<f64>>(k).map(render_f).unwrap_or_else(render_null)
                } else if *t == Type::BYTEA {
                    r.get::<_, Option<Vec<u8>>>(k).map(|b| render_bytes(&b)).unwrap_or_else(render_null)
                } else {
                    r.get::<_, Option<String>>(k).unwrap_or_else(render_null)
                });
            }
            out.push(f.join(&SEP.to_string()));
        }
        Ok(out)
    }

    fn exec_raw(&mut self, sql: &str) -> Result<()> {
        self.cl().batch_execute(sql)?;
        Ok(())
    }

    fn insert_entity(&mut self, e: &Entity) -> Result<()> {
        self.cl().execute("INSERT INTO entity VALUES ($1, $2, $3, $4)", &[&e.id, &e.repo_id, &e.kind, &e.key])?;
        Ok(())
    }

    fn effective_settings(&mut self) -> Result<std::collections::BTreeMap<String, String>> {
        let mut m = std::collections::BTreeMap::new();
        for n in ["fsync", "synchronous_commit", "wal_sync_method", "full_page_writes", "listen_addresses", "unix_socket_directories", "shared_buffers", "max_wal_size", "server_version"] {
            let v: String = self.cl().query_one(&format!("SHOW {n}"), &[])?.get(0);
            m.insert(n.to_string(), v);
        }
        let id: String = self.cl().query_one("SELECT system_identifier::text FROM pg_control_system()", &[])?.get(0);
        m.insert("system_identifier".into(), id);
        m.insert("graph_variant".into(), self.graph.clone());
        Ok(m)
    }
}

pub fn version_of(install_dir: &Path) -> String {
    let bin = install_dir.join("bin").join("postgres");
    std::process::Command::new(bin).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|e| format!("unknown ({e})"))
}

