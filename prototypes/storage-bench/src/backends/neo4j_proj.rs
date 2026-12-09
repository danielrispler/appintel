//! Neo4j Community projection over Bolt (`neo4rs`), behind the `neo4j` cargo feature.
//!
//! One Neo4j server per benchmark process (JDK and tarball under .tools/, data under
//! data/neo4j-<pid>/), started on first use and stopped by `stop_server` (called from
//! `ProjectedStore::shutdown`/`destroy`). Community has a single user database, so every
//! projection instance gets its own node label `P<n>` and relationship type `E<n>`: the served
//! projection, the rebuild used by `projection_check_rebuild` and on-demand Q2 builds coexist.
//! A projection deletes its nodes when dropped.
//!
//! Semantics (see ADDING_A_PROJECTION.md and NOTES.md "pg+neo4j"):
//! - `paths`: variable-length match with explicit bounds `*1..k`; Cypher only guarantees
//!   relationship uniqueness (trail), so a node-uniqueness predicate is added; each path is a
//!   distinct relationship sequence, so parallel claims stay distinct paths.
//! - `reach`, `downstream`, `within`, `category_reachable_edges`: variable-length match with
//!   `RETURN DISTINCT` on the end node and no path binding, which the planner runs as
//!   `VarLengthExpand(Pruning,BFS)` (checked with EXPLAIN), never trail enumeration.
//! - `leaks`: legacy `shortestPath` per (category, host) pair. The GQL-style `ANY SHORTEST`
//!   (`StatefulShortestPath`) gave the same answers but was 10x slower at S (NOTES.md).
//! - status is stored as an integer (index into `Status::ALL`); 4 = retracted.

use crate::store::Projection;
use anyhow::Result;

#[cfg(feature = "neo4j")]
pub use imp::*;

#[cfg(feature = "neo4j")]
pub fn new_projection() -> Result<Box<dyn Projection>> {
    Ok(Box::new(Neo4jProj::new()?))
}

#[cfg(not(feature = "neo4j"))]
pub fn new_projection() -> Result<Box<dyn Projection>> {
    anyhow::bail!("Neo4j projection not compiled in (build with --features neo4j)")
}

/// Pid of the Neo4j launcher process (the server JVM is its child, which the sampler also sums).
/// Starts the server if it is not running so memory is sampled from the start of a run.
#[cfg(not(feature = "neo4j"))]
pub fn server_pid() -> Option<u32> {
    None
}
#[cfg(not(feature = "neo4j"))]
pub fn ensure_server() -> Result<()> {
    Ok(())
}
#[cfg(not(feature = "neo4j"))]
pub fn stop_server() -> Result<()> {
    Ok(())
}

#[cfg(feature = "neo4j")]
mod imp {
    use super::super::{dir_size, Timeout};
    use crate::model::*;
    use crate::store::Projection;
    use anyhow::{anyhow, bail, Context, Result};
    use neo4rs::{query, ConfigBuilder, Graph, Query};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    pub const NEO4J_VERSION: &str = "5.26.35";
    const HEAP: &str = "1g";
    const PAGECACHE: &str = "512m";
    const BATCH: usize = 10_000;
    const RETRACTED: i64 = 4;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn rt() -> &'static tokio::runtime::Runtime {
        static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
        RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime"))
    }

    fn st_code(s: Status) -> i64 {
        Status::ALL.iter().position(|x| *x == s).unwrap() as i64
    }
    fn st_of(c: i64) -> Status {
        Status::ALL[c as usize]
    }

    // ------------------------------------------------------------------ server

    pub struct Server {
        child: Mutex<Child>,
        pub pid: u32,
        pub dir: PathBuf,
        graph: Graph,
        alive: AtomicBool,
        pub start_s: f64,
    }

    static SERVER: Mutex<Option<Arc<Server>>> = Mutex::new(None);
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    fn find_one(dir: &Path, prefix: &str) -> Result<PathBuf> {
        std::fs::read_dir(dir)
            .with_context(|| format!("{} missing (see NOTES.md pg+neo4j for the download)", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix)))
            .ok_or_else(|| anyhow!("no {prefix}* under {}", dir.display()))
    }

    fn java_home() -> Result<PathBuf> {
        Ok(find_one(&root().join(".tools/jdk"), "jdk-")?.join("Contents/Home"))
    }
    fn neo4j_home() -> Result<PathBuf> {
        find_one(&root().join(".tools/neo4j"), &format!("neo4j-community-{NEO4J_VERSION}"))
    }

    impl Server {
        fn start() -> Result<Server> {
            let t = Instant::now();
            let home = neo4j_home()?;
            let java = java_home()?;
            let dir = root().join("data").join(format!("neo4j-{}", std::process::id()));
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
            let conf_dir = dir.join("conf");
            std::fs::create_dir_all(&conf_dir)?;
            let port = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
            let d = |s: &str| dir.join(s).display().to_string();
            let overrides: Vec<(&str, String)> = vec![
                ("server.directories.data", d("data")),
                ("server.directories.logs", d("logs")),
                ("server.directories.run", d("run")),
                ("server.directories.import", d("import")),
                ("dbms.security.auth_enabled", "false".into()),
                ("server.default_listen_address", "127.0.0.1".into()),
                ("server.bolt.listen_address", format!("127.0.0.1:{port}")),
                ("server.bolt.advertised_address", format!("127.0.0.1:{port}")),
                ("server.http.enabled", "false".into()),
                ("server.https.enabled", "false".into()),
                ("server.memory.heap.initial_size", HEAP.into()),
                ("server.memory.heap.max_size", HEAP.into()),
                ("server.memory.pagecache.size", PAGECACHE.into()),
                ("dbms.usage_report.enabled", "false".into()),
            ];
            // vendor neo4j.conf with the overridden keys removed, then the overrides
            let base = std::fs::read_to_string(home.join("conf/neo4j.conf"))?;
            let mut conf: String = base
                .lines()
                .filter(|l| !overrides.iter().any(|(k, _)| l.trim_start().starts_with(&format!("{k}="))))
                .map(|l| format!("{l}\n"))
                .collect();
            conf.push_str("\n# storage-bench overrides\n");
            for (k, v) in &overrides {
                conf.push_str(&format!("{k}={v}\n"));
            }
            std::fs::write(conf_dir.join("neo4j.conf"), conf)?;
            let log = std::fs::File::create(dir.join("console.log"))?;
            let child = Command::new(home.join("bin/neo4j"))
                .arg("console")
                .env("JAVA_HOME", &java)
                .env("NEO4J_HOME", &home)
                .env("NEO4J_CONF", &conf_dir)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .context("spawn neo4j console")?;
            let pid = child.id();
            let mut child = child;
            let config = ConfigBuilder::default().uri(format!("127.0.0.1:{port}")).user("neo4j").password("unused").db("neo4j").fetch_size(10_000).max_connections(8).connection_timeout(Duration::from_secs(3600)).build()?;
            let graph = Graph::connect(config)?;
            let deadline = Instant::now() + Duration::from_secs(180);
            loop {
                if let Some(st) = child.try_wait()? {
                    bail!("neo4j exited during startup ({st}); see {}", dir.join("console.log").display());
                }
                let ok = rt().block_on(async {
                    let mut s = graph.execute(query("RETURN 1 AS x")).await?;
                    s.next().await
                });
                if ok.is_ok() {
                    break;
                }
                if Instant::now() > deadline {
                    let _ = child.kill();
                    bail!("neo4j did not answer within 180 s: {:?}; see {}", ok.err(), dir.join("console.log").display());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Ok(Server { child: Mutex::new(child), pid, dir, graph, alive: AtomicBool::new(true), start_s: t.elapsed().as_secs_f64() })
        }

        /// SIGTERM to the server JVM (the launcher's child) and the launcher, wait, then SIGKILL.
        fn stop(&self) -> Result<()> {
            self.alive.store(false, Ordering::SeqCst);
            let mut child = self.child.lock().unwrap();
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            let kids = children_of(self.pid);
            for k in kids.iter().chain(std::iter::once(&self.pid)) {
                let _ = Command::new("kill").arg("-TERM").arg(k.to_string()).status();
            }
            let deadline = Instant::now() + Duration::from_secs(60);
            while child.try_wait()?.is_none() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
            if child.try_wait()?.is_none() {
                for k in kids.iter().chain(std::iter::once(&self.pid)) {
                    let _ = Command::new("kill").arg("-KILL").arg(k.to_string()).status();
                }
                let _ = child.wait();
            }
            // the server JVM may outlive the launcher by a moment
            let deadline = Instant::now() + Duration::from_secs(30);
            while kids.iter().any(|k| pid_alive(*k)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(())
        }
    }

    fn children_of(pid: u32) -> Vec<u32> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let Ok(mut sys) = sysinfo::System::new() else { return vec![] };
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Never));
        sys.processes().iter().filter(|(_, p)| p.parent().is_some_and(|pp| pp.as_u32() == pid)).map(|(k, _)| k.as_u32()).collect()
    }
    fn pid_alive(pid: u32) -> bool {
        Command::new("kill").arg("-0").arg(pid.to_string()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    }

    fn server() -> Result<Arc<Server>> {
        let mut g = SERVER.lock().unwrap();
        if let Some(s) = g.as_ref() {
            return Ok(s.clone());
        }
        let s = Arc::new(Server::start()?);
        *g = Some(s.clone());
        Ok(s)
    }

    /// Pid of the Neo4j launcher (the server JVM is its child, so the sampler sums both).
    /// Starts the server if needed, so memory is sampled from the start of a run.
    pub fn server_pid() -> Option<u32> {
        server().ok().map(|s| s.pid)
    }
    pub fn ensure_server() -> Result<()> {
        server().map(|_| ())
    }
    /// Stop the server and remove its data directory (a projection is rebuilt after a restart).
    pub fn stop_server() -> Result<()> {
        let s = SERVER.lock().unwrap().take();
        if let Some(s) = s {
            s.stop()?;
            if s.dir.exists() {
                std::fs::remove_dir_all(&s.dir)?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ projection

    pub struct Neo4jProj {
        srv: Arc<Server>,
        /// Node label and relationship type of this instance.
        l: String,
        r: String,
    }

    impl Neo4jProj {
        pub fn new() -> Result<Self> {
            let srv = server()?;
            let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            Ok(Neo4jProj { srv, l: format!("P{n}"), r: format!("E{n}") })
        }

        fn q(&self, text: &str) -> Query {
            query(&text.replace("{L}", &self.l).replace("{R}", &self.r))
        }

        fn run(&self, q: Query) -> Result<()> {
            rt().block_on(self.srv.graph.run(q))?;
            Ok(())
        }

        /// Run and collect all rows through `f`; with a deadline, give up with `Timeout`.
        fn rows<T>(&self, q: Query, deadline: Option<Instant>, mut f: impl FnMut(&neo4rs::Row) -> Result<T>) -> Result<Vec<T>> {
            let g = &self.srv.graph;
            let fut = async {
                let mut s = g.execute(q).await?;
                let mut out = Vec::new();
                while let Some(row) = s.next().await? {
                    out.push(f(&row)?);
                }
                Ok::<_, anyhow::Error>(out)
            };
            match deadline {
                None => rt().block_on(fut),
                Some(d) => {
                    let left = d.saturating_duration_since(Instant::now());
                    match rt().block_on(async { tokio::time::timeout(left, fut).await }) {
                        Ok(r) => r,
                        Err(_) => Err(anyhow::Error::new(Timeout)),
                    }
                }
            }
        }

        fn ids(&self, q: Query) -> Result<Vec<Id>> {
            let mut v = self.rows(q, None, |r| Ok(r.get::<i64>("id")?))?;
            v.sort();
            v.dedup();
            Ok(v)
        }

        fn add_edges(&self, edges: &[EdgeRow]) -> Result<()> {
            for chunk in edges.chunks(BATCH) {
                let rows: Vec<Vec<i64>> = chunk.iter().map(|e| vec![e.src, e.dst, e.claim_id, e.key, st_code(e.status)]).collect();
                self.run(
                    self.q("UNWIND $rows AS r MERGE (a:{L} {id: r[0]}) MERGE (b:{L} {id: r[1]}) CREATE (a)-[:{R} {claim: r[2], key: r[3], st: r[4]}]->(b)")
                        .param("rows", rows),
                )?;
            }
            Ok(())
        }

        fn edge_rows(&self, q: Query) -> Result<Vec<EdgeRow>> {
            let mut v = self.rows(q, None, |r| {
                Ok(EdgeRow { claim_id: r.get("claim")?, key: r.get("key")?, src: r.get("src")?, dst: r.get("dst")?, status: st_of(r.get("st")?) })
            })?;
            v.sort();
            Ok(v)
        }

        fn count(&self, text: &str) -> u64 {
            self.rows(self.q(text), None, |r| Ok(r.get::<i64>("n")?)).ok().and_then(|v| v.first().copied()).unwrap_or(0) as u64
        }
    }

    impl Drop for Neo4jProj {
        fn drop(&mut self) {
            if !self.srv.alive.load(Ordering::SeqCst) {
                return;
            }
            loop {
                let n = self.count("MATCH (n:{L}) WITH n LIMIT 20000 DETACH DELETE n RETURN count(*) AS n");
                if n == 0 {
                    break;
                }
            }
            let _ = self.run(self.q("DROP INDEX {L}_id IF EXISTS"));
            let _ = self.run(self.q("DROP INDEX {R}_claim IF EXISTS"));
        }
    }

    impl Projection for Neo4jProj {
        fn name(&self) -> String {
            "neo4j".into()
        }
        fn version(&self) -> String {
            format!("Neo4j Community {NEO4J_VERSION} (Temurin JDK 21, heap {HEAP}, page cache {PAGECACHE}) over Bolt 4.4 via neo4rs 0.9.0-rc.11; server start {:.1} s", self.srv.start_s)
        }

        /// Bulk path: batched `UNWIND $rows` (10k rows per transaction) after creating the
        /// node-id and claim indexes.
        fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()> {
            self.run(self.q("CREATE INDEX {L}_id IF NOT EXISTS FOR (n:{L}) ON (n.id)"))?;
            self.run(self.q("CREATE INDEX {R}_claim IF NOT EXISTS FOR ()-[r:{R}]-() ON (r.claim)"))?;
            self.run(query("CALL db.awaitIndexes(300)"))?;
            for chunk in nodes.chunks(BATCH) {
                let rows: Vec<Vec<i64>> = chunk.iter().map(|n| vec![n.id, (n.kind == KIND_HOST) as i64, (n.kind == KIND_CATEGORY) as i64]).collect();
                self.run(self.q("UNWIND $rows AS r CREATE (:{L} {id: r[0], host: r[1], cat: r[2]})").param("rows", rows))?;
            }
            self.add_edges(edges)
        }

        fn apply_delta(&mut self, removed: &[Id], added: &[EdgeRow]) -> Result<()> {
            for chunk in removed.chunks(BATCH) {
                self.run(self.q("UNWIND $c AS x MATCH ()-[e:{R} {claim: x}]->() DELETE e").param("c", chunk.to_vec()))?;
            }
            self.add_edges(added)
        }

        fn set_status(&mut self, claim: Id, status: Status) -> Result<()> {
            self.run(self.q("MATCH ()-[e:{R} {claim: $c}]->() SET e.st = $s").param("c", claim).param("s", st_code(status)))
        }

        fn edge_status(&self, claims: &[Id]) -> Result<HashMap<Id, Status>> {
            let v = self.rows(self.q("UNWIND $c AS x MATCH ()-[e:{R} {claim: x}]->() RETURN x, e.st AS st").param("c", claims.to_vec()), None, |r| {
                Ok((r.get::<i64>("x")?, st_of(r.get("st")?)))
            })?;
            Ok(v.into_iter().collect())
        }

        fn paths(&self, start: Id, max_hops: u32, deadline: Option<Instant>) -> Result<Vec<Vec<Id>>> {
            if max_hops == 0 {
                return Ok(vec![]);
            }
            // Trail semantics would allow revisiting a node: the last predicate enforces simple paths.
            let text = format!(
                "MATCH p = (s:{{L}} {{id: $s}})-[:{{R}}*1..{max_hops}]->(h:{{L}}) \
                 WHERE h.host = 1 AND all(e IN relationships(p) WHERE e.st <> {RETRACTED}) \
                 AND all(i IN range(1, size(nodes(p)) - 1) WHERE NOT nodes(p)[i] IN nodes(p)[0..i]) \
                 RETURN [e IN relationships(p) | e.claim] AS c"
            );
            self.rows(self.q(&text).param("s", start), deadline, |r| Ok(r.get::<Vec<i64>>("c")?))
        }

        fn reach(&self, start: Id, max_hops: u32) -> Result<Vec<Id>> {
            if max_hops == 0 {
                return Ok(vec![]);
            }
            let text = format!(
                "MATCH (s:{{L}} {{id: $s}})-[r:{{R}}*1..{max_hops}]->(h:{{L}}) \
                 WHERE h.host = 1 AND all(x IN r WHERE x.st <> {RETRACTED}) RETURN DISTINCT h.id AS id"
            );
            self.ids(self.q(&text).param("s", start))
        }

        fn leaks(&self) -> Result<Vec<Leak>> {
            let text = format!(
                "MATCH (c:{{L}} {{cat: 1}}), (h:{{L}} {{host: 1}}) \
                 MATCH p = shortestPath((c)-[:{{R}}*]->(h)) WHERE all(x IN relationships(p) WHERE x.st <> {RETRACTED}) \
                 RETURN c.id AS c, h.id AS h, [x IN relationships(p) | x.claim] AS cl"
            );
            let mut v = self.rows(self.q(&text), None, |r| {
                let path: Vec<Id> = r.get("cl")?;
                Ok(Leak { category: r.get("c")?, host: r.get("h")?, dist: path.len() as u32, path })
            })?;
            v.sort_by_key(|l| (l.category, l.host));
            Ok(v)
        }

        fn downstream(&self, seeds: &[Id], max_hops: u32) -> Result<Vec<Id>> {
            let text = format!(
                "UNWIND $seeds AS sid MATCH (s:{{L}} {{id: sid}}) \
                 MATCH (s)-[r:{{R}}*0..{max_hops}]->(m:{{L}}) WHERE all(x IN r WHERE x.st <> {RETRACTED}) \
                 RETURN DISTINCT m.id AS id"
            );
            let mut v = self.ids(self.q(&text).param("seeds", seeds.to_vec()))?;
            // a seed with no edge at this snapshot is still affected
            v.extend_from_slice(seeds);
            v.sort();
            v.dedup();
            Ok(v)
        }

        fn within(&self, entity: Id, hops: u32) -> Result<Vec<Id>> {
            let text = format!(
                "MATCH (s:{{L}} {{id: $s}}) \
                 MATCH (s)-[r:{{R}}*0..{hops}]-(m:{{L}}) WHERE all(x IN r WHERE x.st <> {RETRACTED}) \
                 RETURN DISTINCT m.id AS id"
            );
            let mut v = self.ids(self.q(&text).param("s", entity))?;
            if v.is_empty() {
                v.push(entity);
            }
            Ok(v)
        }

        fn category_reachable_edges(&self) -> Result<Vec<EdgeRow>> {
            let text = format!(
                // unbounded on purpose (reachability); safe because it plans as a pruning BFS
                "MATCH (c:{{L}} {{cat: 1}})-[r:{{R}}*0..]->(n:{{L}}) WHERE all(x IN r WHERE x.st <> {RETRACTED}) \
                 WITH DISTINCT n MATCH (n)-[x:{{R}}]->(m) \
                 RETURN x.claim AS claim, x.key AS key, n.id AS src, m.id AS dst, x.st AS st"
            );
            self.edge_rows(self.q(&text))
        }

        fn edges(&self) -> Result<Vec<EdgeRow>> {
            self.edge_rows(self.q("MATCH (a:{L})-[x:{R}]->(b) RETURN x.claim AS claim, x.key AS key, a.id AS src, b.id AS dst, x.st AS st"))
        }

        fn node_count(&self) -> u64 {
            self.count("MATCH (n:{L}) RETURN count(n) AS n")
        }
        fn edge_count(&self) -> u64 {
            self.count("MATCH ()-[r:{R}]->() RETURN count(r) AS n")
        }
        /// Memory lives in the server JVM (heap and page cache are fixed); it is measured through
        /// the server pid, not estimated here.
        fn est_bytes(&self) -> u64 {
            0
        }
        /// Size of the whole server data directory (shared by every live projection instance).
        fn disk_bytes(&self) -> u64 {
            dir_size(&self.srv.dir.join("data"))
        }
    }
}
