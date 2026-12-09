//! LadybugDB projection (`lbug` crate, in-process, an active Kùzu fork). One database file per
//! projection instance under `data/ladybug-<pid>-<n>/`; a full build starts a fresh database and
//! bulk-loads it with `COPY FROM` CSV files written next to it.
//!
//! Schema: node table `N(id, host, cat)`, relationship table `E(FROM N TO N, claim, key, status)`.
//! Each relation claim is its own `E` relationship, so parallel claims between the same nodes
//! stay distinct paths. Status is stored as its index in `Status::ALL` (retracted = 4).
//!
//! Traversal semantics (see NOTES.md "pg+ladybug"):
//! - `paths`: `-[:E* ACYCLIC 1..k (r, n | WHERE r.status <> 4)]->` prunes most repeats, but in
//!   v0.23.1 it let an interior node repeat (seen at 11+ hops on S), so the query also filters
//!   with `is_acyclic(e)` (interior nodes distinct) and requires that neither the start nor the
//!   end node appears among the interior nodes. The default recursion limit (`var_length_extend_max_depth`, 30) is raised
//!   per query when `k` or the BFS bound needs more.
//! - BFS-shaped queries (`reach`, `leaks`, `downstream`, `within`, `category_reachable_edges`)
//!   use `* SHORTEST`, which returns one shortest path per (source, destination).

use crate::store::Projection;
use anyhow::Result;

#[cfg(not(feature = "ladybug"))]
pub fn new_projection() -> Result<Box<dyn Projection>> {
    anyhow::bail!("LadybugDB projection needs the `ladybug` cargo feature (cargo build --features ladybug)")
}

#[cfg(feature = "ladybug")]
pub fn new_projection() -> Result<Box<dyn Projection>> {
    Ok(Box::new(imp::LadybugProj::new()?))
}

#[cfg(feature = "ladybug")]
mod imp {
    use super::*;
    use crate::backends::Timeout;
    use crate::model::*;
    use std::collections::HashMap;
    use std::time::Instant;
    use anyhow::{anyhow, Context};
    use lbug::{Connection, Database, SystemConfig, Value};
    use std::collections::HashSet;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    const DEFAULT_MAX_DEPTH: u64 = 30;
    /// Buffer pool per instance (the engine default is a large share of RAM).
    const BUFFER_POOL: u64 = 1 << 30;
    /// Virtual address space reserved per database (the engine default is 8 TiB of mmap).
    const MAX_DB_SIZE: u64 = 1 << 36;
    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn status_code(s: Status) -> i64 {
        Status::ALL.iter().position(|x| *x == s).unwrap() as i64
    }
    fn status_of(c: i64) -> Status {
        Status::ALL[c as usize]
    }
    fn int(v: &Value) -> Result<i64> {
        match v {
            Value::Int64(x) => Ok(*x),
            Value::Int32(x) => Ok(*x as i64),
            Value::Int16(x) => Ok(*x as i64),
            Value::Int8(x) => Ok(*x as i64),
            Value::UInt64(x) => Ok(*x as i64),
            Value::UInt32(x) => Ok(*x as i64),
            Value::UInt16(x) => Ok(*x as i64),
            Value::UInt8(x) => Ok(*x as i64),
            other => Err(anyhow!("ladybug: expected an integer, got {other:?}")),
        }
    }
    fn int_list(v: &Value) -> Result<Vec<i64>> {
        match v {
            Value::List(_, xs) | Value::Array(_, xs) => xs.iter().map(int).collect(),
            other => Err(anyhow!("ladybug: expected a list, got {other:?}")),
        }
    }
    fn id_list(ids: &[Id]) -> String {
        let mut s = String::with_capacity(ids.len() * 8 + 2);
        s.push('[');
        for (i, x) in ids.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&x.to_string());
        }
        s.push(']');
        s
    }
    /// Non-retracted edge filter inside a recursive pattern (4 = status code of Retracted).
    const LIVE: &str = "(r, n | WHERE r.status <> 4)";

    /// Connection borrows the Database; both live together. `conn` is declared first so it drops
    /// first.
    struct Db {
        conn: Connection<'static>,
        _db: Box<Database>,
        depth: u64,
    }

    impl Db {
        fn open(path: &std::path::Path) -> Result<Db> {
            let db = Box::new(Database::new(path, SystemConfig::default().buffer_pool_size(BUFFER_POOL).max_db_size(MAX_DB_SIZE))?);
            // SAFETY: the Database is boxed (stable address) and outlives `conn`, which is dropped
            // first (field order) and never handed out beyond a borrow of `Db`.
            let dbref: &'static Database = unsafe { &*(db.as_ref() as *const Database) };
            let conn = Connection::new(dbref)?;
            Ok(Db { conn, _db: db, depth: DEFAULT_MAX_DEPTH })
        }
        fn exec(&self, q: &str) -> Result<()> {
            self.conn.query(q).with_context(|| format!("ladybug query failed: {q:.200}"))?;
            Ok(())
        }
        fn rows(&self, q: &str) -> Result<Vec<Vec<Value>>> {
            let res = self.conn.query(q).with_context(|| format!("ladybug query failed: {q:.200}"))?;
            res.map(|r| r.map_err(|e| anyhow!("ladybug value conversion: {e}"))).collect()
        }
        fn ints(&self, q: &str) -> Result<Vec<i64>> {
            self.rows(q)?.iter().map(|r| int(&r[0])).collect()
        }
        /// Raise the recursion limit when a query needs a longer upper bound than the default.
        fn need_depth(&mut self, k: u64) -> Result<()> {
            if k > self.depth {
                self.exec(&format!("CALL var_length_extend_max_depth={k}"))?;
                self.depth = k;
            }
            Ok(())
        }
        fn edge_rows(&self, q: &str) -> Result<Vec<EdgeRow>> {
            self.rows(q)?
                .iter()
                .map(|r| Ok(EdgeRow { claim_id: int(&r[0])?, key: int(&r[1])?, src: int(&r[2])?, dst: int(&r[3])?, status: status_of(int(&r[4])?) }))
                .collect()
        }
    }

    pub struct LadybugProj {
        dir: PathBuf,
        db: Mutex<Option<Db>>,
        nodes: u64,
        edges: u64,
    }

    impl Drop for LadybugProj {
        fn drop(&mut self) {
            *self.db.lock().unwrap() = None;
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn dir_bytes(p: &std::path::Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| e.metadata().map(|m| if m.is_dir() { dir_bytes(&e.path()) } else { m.len() }).unwrap_or(0)).sum())
            .unwrap_or(0)
    }

    impl LadybugProj {
        pub fn new() -> Result<Self> {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("data")
                .join(format!("ladybug-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
            Ok(LadybugProj { dir, db: Mutex::new(None), nodes: 0, edges: 0 })
        }
        fn with<T>(&self, f: impl FnOnce(&mut Db) -> Result<T>) -> Result<T> {
            let mut g = self.db.lock().unwrap();
            let db = g.as_mut().ok_or_else(|| anyhow!("ladybug projection not built"))?;
            f(db)
        }
        fn write_edges_csv(&self, name: &str, edges: &[EdgeRow]) -> Result<PathBuf> {
            let p = self.dir.join(name);
            let mut w = std::io::BufWriter::new(std::fs::File::create(&p)?);
            for e in edges {
                writeln!(w, "{},{},{},{},{}", e.src, e.dst, e.claim_id, e.key, status_code(e.status))?;
            }
            w.flush()?;
            Ok(p)
        }
        /// Upper bound for unbounded BFS: no shortest path is longer than node count - 1.
        fn bfs_bound(&self) -> u64 {
            self.nodes.max(1)
        }
        fn refresh_counts(&mut self) -> Result<()> {
            let (n, e) = self.with(|db| {
                let n = db.ints("MATCH (n:N) RETURN count(*)")?[0];
                let e = db.ints("MATCH ()-[r:E]->() RETURN count(*)")?[0];
                Ok((n, e))
            })?;
            self.nodes = n as u64;
            self.edges = e as u64;
            Ok(())
        }
    }

    impl Projection for LadybugProj {
        fn name(&self) -> String {
            "ladybug".into()
        }
        fn version(&self) -> String {
            "LadybugDB (lbug crate 0.23.1, prebuilt liblbug v0.23.1)".into()
        }

        fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()> {
            *self.db.lock().unwrap() = None;
            let _ = std::fs::remove_dir_all(&self.dir);
            std::fs::create_dir_all(&self.dir)?;
            // Every edge endpoint must exist as a node (unknown kinds are neither host nor category).
            let p_nodes = self.dir.join("nodes.csv");
            {
                let mut w = std::io::BufWriter::new(std::fs::File::create(&p_nodes)?);
                let mut seen: HashSet<Id> = HashSet::with_capacity(nodes.len());
                for n in nodes {
                    if seen.insert(n.id) {
                        writeln!(w, "{},{},{}", n.id, n.kind == KIND_HOST, n.kind == KIND_CATEGORY)?;
                    }
                }
                for e in edges {
                    for id in [e.src, e.dst] {
                        if seen.insert(id) {
                            writeln!(w, "{id},false,false")?;
                        }
                    }
                }
                w.flush()?;
            }
            let p_edges = self.write_edges_csv("edges.csv", edges)?;
            let db = Db::open(&self.dir.join("graph.lbug"))?;
            db.exec("CREATE NODE TABLE N(id INT64, host BOOLEAN, cat BOOLEAN, PRIMARY KEY(id))")?;
            db.exec("CREATE REL TABLE E(FROM N TO N, claim INT64, key INT64, status INT64)")?;
            db.exec(&format!("COPY N FROM '{}' (HEADER=false)", p_nodes.display()))?;
            db.exec(&format!("COPY E FROM '{}' (HEADER=false)", p_edges.display()))?;
            let _ = std::fs::remove_file(&p_nodes);
            let _ = std::fs::remove_file(&p_edges);
            *self.db.lock().unwrap() = Some(db);
            self.refresh_counts()
        }

        fn apply_delta(&mut self, removed: &[Id], added: &[EdgeRow]) -> Result<()> {
            if !removed.is_empty() {
                self.with(|db| db.exec(&format!("MATCH ()-[r:E]->() WHERE r.claim IN {} DELETE r", id_list(removed))))?;
            }
            if !added.is_empty() {
                let mut ends: Vec<Id> = added.iter().flat_map(|e| [e.src, e.dst]).collect();
                ends.sort();
                ends.dedup();
                let p = self.write_edges_csv("delta.csv", added)?;
                self.with(|db| {
                    let have: HashSet<i64> = db.ints(&format!("MATCH (n:N) WHERE n.id IN {} RETURN n.id", id_list(&ends)))?.into_iter().collect();
                    for id in ends.iter().filter(|i| !have.contains(i)) {
                        db.exec(&format!("CREATE (:N {{id: {id}, host: false, cat: false}})"))?;
                    }
                    db.exec(&format!("COPY E FROM '{}' (HEADER=false)", p.display()))
                })?;
                let _ = std::fs::remove_file(&p);
            }
            self.refresh_counts()
        }

        fn set_status(&mut self, claim: Id, status: Status) -> Result<()> {
            self.with(|db| db.exec(&format!("MATCH ()-[r:E]->() WHERE r.claim = {claim} SET r.status = {}", status_code(status))))
        }

        fn edge_status(&self, claims: &[Id]) -> Result<HashMap<Id, Status>> {
            if claims.is_empty() {
                return Ok(HashMap::new());
            }
            self.with(|db| {
                db.rows(&format!("MATCH ()-[r:E]->() WHERE r.claim IN {} RETURN r.claim, r.status", id_list(claims)))?
                    .iter()
                    .map(|r| Ok((int(&r[0])?, status_of(int(&r[1])?))))
                    .collect()
            })
        }

        fn paths(&self, start: Id, max_hops: u32, deadline: Option<Instant>) -> Result<Vec<Vec<Id>>> {
            if max_hops == 0 {
                return Ok(vec![]);
            }
            self.with(|db| {
                db.need_depth(max_hops as u64)?;
                let q = format!(
                    "MATCH (a:N)-[e:E* ACYCLIC 1..{max_hops} {LIVE}]->(h:N) \
                     WHERE a.id = {start} AND h.host AND h.id <> {start} AND is_acyclic(e) AND NONE(x IN nodes(e) WHERE x.id = {start} OR x.id = h.id) \
                     RETURN properties(rels(e), 'claim')"
                );
                if let Some(d) = deadline {
                    let left = d.saturating_duration_since(Instant::now()).as_millis() as u64;
                    if left == 0 {
                        return Err(anyhow::Error::new(Timeout));
                    }
                    db.conn.set_query_timeout(left);
                }
                let r = db.rows(&q);
                if deadline.is_some() {
                    db.conn.set_query_timeout(0);
                }
                match r {
                    Ok(rows) => rows.iter().map(|r| int_list(&r[0])).collect(),
                    Err(e) if deadline.is_some_and(|d| Instant::now() >= d) => Err(anyhow::Error::new(Timeout).context(format!("{e:#}"))),
                    Err(e) => Err(e),
                }
            })
        }

        fn reach(&self, start: Id, max_hops: u32) -> Result<Vec<Id>> {
            if max_hops == 0 {
                return Ok(vec![]);
            }
            let mut v = self.with(|db| {
                db.need_depth(max_hops as u64)?;
                db.ints(&format!(
                    "MATCH (a:N)-[e:E* SHORTEST 1..{max_hops} {LIVE}]->(h:N) WHERE a.id = {start} AND h.host AND h.id <> {start} RETURN DISTINCT h.id"
                ))
            })?;
            v.sort();
            Ok(v)
        }

        fn leaks(&self) -> Result<Vec<Leak>> {
            let k = self.bfs_bound();
            let mut out = self.with(|db| {
                db.need_depth(k)?;
                db.rows(&format!(
                    "MATCH (c:N)-[e:E* SHORTEST 1..{k} {LIVE}]->(h:N) WHERE c.cat AND h.host AND h.id <> c.id \
                     RETURN c.id, h.id, length(e), properties(rels(e), 'claim')"
                ))?
                .iter()
                .map(|r| Ok(Leak { category: int(&r[0])?, host: int(&r[1])?, dist: int(&r[2])? as u32, path: int_list(&r[3])? }))
                .collect::<Result<Vec<_>>>()
            })?;
            out.sort_by_key(|l| (l.category, l.host));
            Ok(out)
        }

        fn downstream(&self, seeds: &[Id], max_hops: u32) -> Result<Vec<Id>> {
            let mut out: Vec<Id> = seeds.to_vec();
            if max_hops > 0 && !seeds.is_empty() {
                out.extend(self.with(|db| {
                    db.need_depth(max_hops as u64)?;
                    db.ints(&format!(
                        "MATCH (a:N)-[e:E* SHORTEST 1..{max_hops} {LIVE}]->(b:N) WHERE a.id IN {} RETURN DISTINCT b.id",
                        id_list(seeds)
                    ))
                })?);
            }
            out.sort();
            out.dedup();
            Ok(out)
        }

        fn within(&self, entity: Id, hops: u32) -> Result<Vec<Id>> {
            let mut out = vec![entity];
            if hops > 0 {
                out.extend(self.with(|db| {
                    db.need_depth(hops as u64)?;
                    db.ints(&format!("MATCH (a:N)-[e:E* SHORTEST 1..{hops} {LIVE}]-(b:N) WHERE a.id = {entity} RETURN DISTINCT b.id"))
                })?);
            }
            out.sort();
            out.dedup();
            Ok(out)
        }

        fn category_reachable_edges(&self) -> Result<Vec<EdgeRow>> {
            let k = self.bfs_bound();
            let mut v = self.with(|db| {
                db.need_depth(k)?;
                db.edge_rows(&format!(
                    "MATCH (c:N)-[:E* SHORTEST 1..{k} {LIVE}]->(x:N) WHERE c.cat WITH DISTINCT x \
                     MATCH (x)-[r:E]->(y:N) RETURN r.claim, r.key, x.id, y.id, r.status \
                     UNION \
                     MATCH (c:N)-[r:E]->(y:N) WHERE c.cat RETURN r.claim, r.key, c.id, y.id, r.status"
                ))
            })?;
            v.sort();
            Ok(v)
        }

        fn edges(&self) -> Result<Vec<EdgeRow>> {
            let mut v = self.with(|db| db.edge_rows("MATCH (a:N)-[r:E]->(b:N) RETURN r.claim, r.key, a.id, b.id, r.status"))?;
            v.sort();
            Ok(v)
        }

        fn node_count(&self) -> u64 {
            self.nodes
        }
        fn edge_count(&self) -> u64 {
            self.edges
        }
        fn est_bytes(&self) -> u64 {
            // In-process engine with its own buffer pool; resident size is not exposed through the
            // crate. The process RSS the harness samples includes it.
            0
        }
        fn disk_bytes(&self) -> u64 {
            dir_bytes(&self.dir)
        }
    }
}
