//! Candidate implementations. Each engine is behind a cargo feature.

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[cfg(feature = "pg")]
pub mod pg;

#[cfg(feature = "petgraph")]
pub mod petgraph_proj;

#[cfg(any(feature = "sqlite", feature = "pg"))]
pub mod projected;

/// Extension point: LadybugDB projection (`lbug` crate). Compiles as a stub today.
pub mod ladybug_proj;
/// Extension point: Neo4j Community projection over Bolt. Compiles as a stub today.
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
