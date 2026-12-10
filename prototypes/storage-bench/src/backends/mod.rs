//! Candidate implementations. Each engine is behind a cargo feature.

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[cfg(feature = "pg")]
pub mod pg;

#[cfg(feature = "pg")]
pub mod lifecycle;

#[cfg(feature = "petgraph")]
pub mod petgraph_proj;

#[cfg(any(feature = "sqlite", feature = "pg"))]
pub mod projected;

/// Extension point: LadybugDB projection (`lbug` crate). Compiles as a stub today.
pub mod ladybug_proj;
/// Neo4j Community projection over Bolt (`neo4j` feature; a stub without it).
pub mod neo4j_proj;

use crate::model::*;
use anyhow::Result;
use std::collections::HashMap;

/// Marker error: a graph call passed its deadline (60 s by default during hop sweeps).
#[derive(Debug)]
pub struct Timeout;
impl std::fmt::Display for Timeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TIMEOUT: call exceeded its deadline")
    }
}
impl std::error::Error for Timeout {}

pub fn is_timeout(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Timeout>().is_some() || e.to_string().contains("TIMEOUT")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Sqlite,
    Pg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manifest {
    /// One commit_unit row per unit per commit.
    Flat,
    /// Full manifest every CHECKPOINT_EVERY commits on the first-parent chain, deltas otherwise.
    Delta,
}
impl Manifest {
    pub fn as_str(self) -> &'static str {
        match self {
            Manifest::Flat => "flat",
            Manifest::Delta => "checkpoint+delta",
        }
    }
}

pub const GRAPH_VARIANTS: [&str; 3] = ["cte", "temp", "step"];

/// Expand the `{edges}`, `{snap}` and `{snap_b}` placeholders of a query file.
pub fn expand(sql: &str, engine: Engine, manifest: Manifest, graph: &str) -> String {
    let edges = match graph {
        "cte" => "edges (claim_id, src, dst) AS MATERIALIZED (\n  SELECT c.id, c.subject_id, c.object_id FROM claim c\n  WHERE c.unit_version_id IN {snap} AND c.object_id IS NOT NULL AND c.status <> 'retracted'\n),",
        "step" => "edges (claim_id, src, dst) AS NOT MATERIALIZED (\n  SELECT c.id, c.subject_id, c.object_id FROM claim c\n  WHERE c.unit_version_id IN {snap} AND c.object_id IS NOT NULL AND c.status <> 'retracted'\n),",
        "temp" => "",
        other => panic!("unknown graph variant {other}"),
    };
    let (snap, snap_b) = match (engine, manifest) {
        (Engine::Pg, Manifest::Flat) => (
            "(SELECT unit_version_id FROM commit_unit WHERE commit_id = ANY ($1::bigint[]))",
            "(SELECT unit_version_id FROM commit_unit WHERE commit_id = ANY ($2::bigint[]))",
        ),
        (Engine::Pg, Manifest::Delta) => (
            "(SELECT unit_version_id FROM snap_uv WHERE $1::bigint[] IS NOT NULL)",
            "(SELECT unit_version_id FROM snap_uv_b WHERE $2::bigint[] IS NOT NULL)",
        ),
        (Engine::Sqlite, Manifest::Flat) => (
            "(SELECT unit_version_id FROM commit_unit WHERE commit_id IN rarray(?1))",
            "(SELECT unit_version_id FROM commit_unit WHERE commit_id IN rarray(?2))",
        ),
        // coalesce(?n, 1) keeps the parameter referenced (rusqlite rejects unused trailing
        // parameters); a pointer-passed array reads as NULL in plain SQL, so it is always true.
        (Engine::Sqlite, Manifest::Delta) => ("(SELECT unit_version_id FROM temp.snap_uv WHERE coalesce(?1, 1))", "(SELECT unit_version_id FROM temp.snap_uv_b WHERE coalesce(?2, 1))"),
    };
    sql.replace("{edges}", edges).replace("{snap_b}", snap_b).replace("{snap}", snap)
}

/// What a projection composite needs from its system of record, on top of `Store`.
pub trait RecordStore: crate::store::Store + Sized + 'static {
    fn connect_record(&self) -> Result<Self>;
    fn snapshot_graph(&mut self, snap: &[Id]) -> Result<(Vec<NodeRow>, Vec<EdgeRow>)>;
    fn snapshot_uvs(&mut self, snap: &[Id]) -> Result<Vec<Id>>;
    fn uv_edges(&mut self, uvs: &[Id]) -> Result<Vec<EdgeRow>>;
    fn uv_edge_ids(&mut self, uvs: &[Id]) -> Result<Vec<Id>>;
    fn evidence_for(&mut self, claims: &[Id]) -> Result<HashMap<Id, Vec<Locator>>>;
    /// Q4 step 1: claims at the snapshot with evidence at `path`: (claim, subject, object).
    fn q4_seed(&mut self, path: &str, snap: &[Id]) -> Result<Vec<(Id, Id, Option<Id>)>>;
    /// Q4 step 3: requirements linked to claims at the snapshot whose subject is in `entities`.
    fn q4_reqs(&mut self, entities: &[Id], snap: &[Id]) -> Result<Vec<Id>>;
    /// Q6 step 2: claims at the snapshot inside the node set, with evidence.
    fn q6_claims(&mut self, nodes: &[Id], snap: &[Id]) -> Result<Vec<ClaimRow>>;
    fn record_name(&self) -> String;

    // ---- E3 additions (docs/prototypes/storage-rebenchmark-e3-protocol.md)
    /// Entity rows (id, kind) of the given entities (node flags for delta-added endpoints).
    fn node_rows(&mut self, ids: &[Id]) -> Result<Vec<NodeRow>>;
    /// commit id -> repository id.
    fn commit_repo_ids(&mut self, commits: &[Id]) -> Result<HashMap<Id, Id>>;
    /// Current head of a named ref, if the ref exists.
    fn ref_get(&mut self, repo: Id, name: &str) -> Result<Option<Id>>;
    /// Create or overwrite a ref (fixture setup only).
    fn ref_set(&mut self, repo: Id, name: &str, head: Id) -> Result<()>;
    /// One transaction: the commit's rows plus a compare-and-swap of its ref from
    /// `expected_old` (None: the ref must not exist) to the commit. Returns false, with nothing
    /// written, when the ref has moved (a same-ref conflict).
    fn w2_commit_ref(&mut self, c: &CommitWrite, expected_old: Option<Id>) -> Result<bool>;
    /// Which of the commit's rows are present (crash oracle).
    fn presence(&mut self, c: &CommitWrite) -> Result<Presence>;
    /// Status of the given claims.
    fn claim_status(&mut self, ids: &[Id]) -> Result<HashMap<Id, Status>>;
    /// Checkpoint the write-ahead log and report its size before and after.
    fn checkpoint(&mut self) -> Result<CheckpointReport>;
    /// Current size of the write-ahead log in bytes.
    fn wal_bytes(&mut self) -> Result<u64>;
    /// Settings read back from this connection.
    fn effective_settings(&mut self) -> Result<std::collections::BTreeMap<String, String>>;
    /// Oracle helper: rows of `sql` rendered as text (`render_*`), `{ids}` expanded to the
    /// engine's membership test over `ids`.
    fn rows_text(&mut self, sql: &str, ids: Option<&[Id]>) -> Result<Vec<String>>;
    /// Test fixture helper: insert one entity row.
    fn insert_entity(&mut self, e: &Entity) -> Result<()>;
    /// Self-test helper: run one statement.
    fn exec_raw(&mut self, sql: &str) -> Result<()>;
}

/// Field separator of `rows_text`.
pub const SEP: char = '\u{1f}';
pub fn render_i(x: i64) -> String {
    x.to_string()
}
pub fn render_f(x: f64) -> String {
    format!("{x:?}")
}
pub fn render_null() -> String {
    "<null>".into()
}
pub fn render_bytes(b: &[u8]) -> String {
    format!("bytes:{}", &blake3::hash(b).to_hex()[..16])
}
pub fn render_opt_i(x: Option<Id>) -> String {
    x.map(render_i).unwrap_or_else(render_null)
}

/// Rows of one commit found in a store (E3 crash oracle).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Presence {
    pub commit_row: u64,
    pub run_row: u64,
    pub unit_versions: u64,
    pub claims: u64,
    pub evidence: u64,
    pub blobs: u64,
    pub manifest_rows: u64,
}
impl Presence {
    pub fn expected(c: &CommitWrite) -> Presence {
        Presence { commit_row: 1, run_row: 1, unit_versions: c.unit_versions.len() as u64, claims: c.claims.len() as u64, evidence: c.evidence.len() as u64, blobs: c.blobs.len() as u64, manifest_rows: 0 }
    }
    /// Every row of the commit is present (manifest rows only need to exist).
    pub fn whole(&self, c: &CommitWrite) -> bool {
        let e = Presence::expected(c);
        self.commit_row == 1 && self.run_row == 1 && self.unit_versions == e.unit_versions && self.claims == e.claims && self.evidence == e.evidence && self.blobs == e.blobs && self.manifest_rows > 0
    }
    pub fn absent(&self) -> bool {
        *self == Presence::default()
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct CheckpointReport {
    pub wal_bytes_before: u64,
    pub wal_bytes_after: u64,
    pub elapsed_s: f64,
    pub outcome: String,
}

pub fn expand_ids(sql: &str, engine: Engine) -> String {
    match engine {
        Engine::Sqlite => sql.replace("{ids}", "(SELECT value FROM rarray(?1))"),
        Engine::Pg => sql.replace("{ids}", "(SELECT unnest($1::bigint[]))"),
    }
}

/// Transient, pre-commit write errors that may be retried (E3 fix: retry only these):
/// SQLite busy or locked; PostgreSQL serialization failure or deadlock.
pub fn is_transient(e: &anyhow::Error) -> bool {
    #[cfg(feature = "sqlite")]
    if let Some(rusqlite::Error::SqliteFailure(f, _)) = e.downcast_ref::<rusqlite::Error>() {
        if matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) {
            return true;
        }
    }
    #[cfg(feature = "pg")]
    if let Some(pe) = e.downcast_ref::<postgres::Error>() {
        if let Some(c) = pe.code() {
            if *c == postgres::error::SqlState::T_R_SERIALIZATION_FAILURE || *c == postgres::error::SqlState::T_R_DEADLOCK_DETECTED {
                return true;
            }
        }
    }
    let _ = e;
    false
}

/// The crash test's in-transaction kill point: when `E3_PAUSE_BEFORE_COMMIT` names this commit,
/// announce it on stdout and wait to be killed.
pub fn pause_before_commit(c: &CommitWrite) {
    if let Ok(v) = std::env::var("E3_PAUSE_BEFORE_COMMIT") {
        if v.parse::<Id>().ok() == Some(c.commit.id) {
            use std::io::Write;
            println!("INTX {}", c.commit.id);
            let _ = std::io::stdout().flush();
            wait_resume();
        }
    }
}

/// Assemble a Q1 result from claim-id paths: statuses and evidence per distinct edge claim.
pub fn assemble_paths(paths: Vec<Vec<Id>>, status: &HashMap<Id, Status>, ev: &HashMap<Id, Vec<Locator>>) -> PathsResult {
    let mut r = PathsResult { paths, ..Default::default() };
    for p in &r.paths {
        for c in p {
            if !r.edges.contains_key(c) {
                let mut l = ev.get(c).cloned().unwrap_or_default();
                l.sort();
                r.edges.insert(*c, (status[c], l));
            }
        }
    }
    r
}

/// Assemble Q5 results from back-walk rows (cat, host, step, claim) ordered by (cat, host, step).
pub fn assemble_leaks(rows: Vec<(Id, Id, i64, Id)>) -> Vec<Leak> {
    let mut out: Vec<Leak> = Vec::new();
    for (cat, host, step, claim) in rows {
        match out.last_mut() {
            Some(l) if l.category == cat && l.host == host => {
                l.path.push(claim);
                l.dist = l.dist.max(step as u32);
            }
            _ => out.push(Leak { category: cat, host, dist: step as u32, path: vec![claim] }),
        }
    }
    out
}

pub fn group_evidence(rows: Vec<(Id, Locator)>) -> HashMap<Id, Vec<Locator>> {
    let mut m: HashMap<Id, Vec<Locator>> = HashMap::new();
    for (c, l) in rows {
        m.entry(c).or_default().push(l);
    }
    for v in m.values_mut() {
        v.sort();
    }
    m
}

pub fn dir_size(p: &std::path::Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                total += dir_size(&e.path());
            } else {
                total += md.len();
            }
        }
    }
    total
}

/// Block until the parent sends `RESUME` on stdin (crash-test pause points).
pub fn wait_resume() {
    use std::io::BufRead;
    let mut line = String::new();
    loop {
        line.clear();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
            },
            Ok(_) if line.trim() == "RESUME" => return,
            _ => {}
        }
    }
}
