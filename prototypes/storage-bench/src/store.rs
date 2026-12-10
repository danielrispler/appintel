//! The `Store` trait: workload-shaped operations (DESIGN.md "Operations"). The harness calls
//! only this trait. `Reads` is shared with the plain-Rust reference implementation.

use crate::model::*;
use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Duration;

pub trait Reads {
    /// Every simple path (no repeated entity) from `category` to an external host with at most
    /// `max_hops` edges, over relation claims whose status is not retracted.
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult>;
    /// External hosts reachable from `category` within `max_hops` edges.
    fn q1_reach(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<Vec<Id>>;
    /// Flow claims (claims owned by flow units), by key, present at a and not b and the reverse.
    fn q2_flow_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>>;
    /// Relation-claim keys present at one snapshot and not the other, restricted to edges whose
    /// source is reachable (unbounded, non-retracted edges) from any data category at the
    /// snapshot where the edge is present.
    fn q2_edge_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>>;
    fn q3_requirement(&mut self, req: Id, snap: &[Id]) -> Result<Vec<ReqClaimRow>>;
    fn q4_affected(&mut self, path: &str, snap: &[Id]) -> Result<Affected>;
    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>>;
    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>>;
    /// Streams every claim joined with its evidence, ordered by (claim id, evidence id).
    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64>;
    fn q7_run_diff(&mut self, run1: Id, run2: Id) -> Result<Vec<RunDiffRow>>;
    fn q8_runs(&mut self, repo: Id) -> Result<Vec<RunSummary>>;
    fn q8_blob(&mut self, evidence_id: Id) -> Result<Option<Vec<u8>>>;
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StoreInfo {
    pub candidate: String,
    pub engine: String,
    pub engine_version: String,
    pub bulk_path: String,
    pub manifest_variant: String,
    pub graph_variant: String,
    pub settings: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct LoadStats {
    pub rows: u64,
    pub insert_s: f64,
    pub index_s: f64,
    pub analyze_s: f64,
    pub total_s: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DiskReport {
    pub dir_bytes: u64,
    /// (table, table bytes, index bytes, rows)
    pub tables: Vec<(String, u64, u64, u64)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ProjectionStats {
    pub snapshot: Vec<Id>,
    pub nodes: u64,
    pub edges: u64,
    pub est_bytes: u64,
    pub disk_bytes: u64,
    pub last_build_s: f64,
    pub last_fetch_s: f64,
    pub last_delta_s: f64,
    pub last_delta_edges: u64,
    /// Time from the record-store commit returning to the projection answering for the new
    /// snapshot (the update is synchronous, so this is fetch + apply).
    pub staleness_s: f64,
    pub fallbacks: u64,
    pub on_demand_builds: u64,
    /// Graph calls answered by the projection (E3: asserted per phase and process class).
    pub hits: u64,
}

pub trait Store: Reads + Send {
    fn info(&self) -> StoreInfo;
    /// W1: base rows, root commits and evaluation runs; then indexes and statistics.
    fn w1_bulk_load(&mut self, init: &InitialLoad) -> Result<LoadStats>;
    /// W2: one commit in one transaction.
    fn w2_commit(&mut self, c: &CommitWrite) -> Result<()>;
    /// W3: status update plus history row.
    fn w3_status(&mut self, claim: Id, new_status: Status, at: i64) -> Result<()>;
    /// W4: run, llm calls and one blob.
    fn w4_append(&mut self, run: &Run, calls: &[LlmCall], blob: &Blob) -> Result<()>;
    /// Refresh planner statistics (run after the history is written, on every engine).
    fn analyze(&mut self) -> Result<f64>;
    /// Make `snap` the served snapshot (projections build here; SQL stores do nothing).
    fn serve_snapshot(&mut self, _snap: &[Id]) -> Result<()> {
        Ok(())
    }
    /// Choose the SQL graph formulation (`cte`, `temp`, `step`); stores without one ignore it.
    fn set_graph_variant(&mut self, _v: &str) {}
    fn graph_variants(&self) -> Vec<String> {
        vec!["default".into()]
    }
    /// Per-call time limit for graph operations (None: no limit).
    fn set_deadline(&mut self, _d: Option<Duration>) {}
    /// Time to resolve one snapshot's manifest (checkpoint+delta variant); 0 for flat.
    fn resolve_snapshot_only(&mut self, _snap: &[Id]) -> Result<u64> {
        Ok(0)
    }
    /// Open another handle on the same data (for concurrency tests).
    fn connect(&self) -> Result<Box<dyn Store>>;
    fn disk(&mut self) -> Result<DiskReport>;
    /// Process ids of server processes (to sum their memory).
    fn server_pids(&self) -> Vec<u32> {
        vec![]
    }
    /// Engine-reported memory in bytes when available (SQLite: sqlite3_memory_used).
    fn engine_memory(&self) -> Option<u64> {
        None
    }
    fn projection_stats(&self) -> Option<ProjectionStats> {
        None
    }
    /// Check the projection against a full rebuild (projection stores only).
    fn projection_check_rebuild(&mut self) -> Result<Option<bool>> {
        Ok(None)
    }
    /// Stop the engine (server stop / connection close) so a cold start can be measured.
    fn shutdown(&mut self) -> Result<()>;
    /// Start again after `shutdown`.
    fn restart(&mut self) -> Result<()>;
    /// Remove the data directory.
    fn destroy(&mut self) -> Result<()>;
}

/// Projection side: a rebuildable copy of one snapshot's relation graph (DESIGN.md
/// "Candidates"). A backend implements this trait and nothing else; the composite store in
/// `backends::projected` does the record-store work. See ADDING_A_PROJECTION.md.
pub trait Projection: Send + Sync {
    fn name(&self) -> String;
    fn version(&self) -> String {
        String::new()
    }
    /// Full build from the snapshot's entities (id, kind) and relation edges (all statuses;
    /// retracted edges are kept and skipped by traversals).
    fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()>;
    /// Incremental update: remove edges by claim id, add edges.
    fn apply_delta(&mut self, removed: &[Id], added: &[EdgeRow]) -> Result<()>;
    /// Incremental update that also carries the entity rows of the added edges' endpoints, so
    /// that a node first seen in a delta gets its host and category flags (E3 fix F4). The
    /// default ignores the rows (the original behaviour).
    fn apply_delta_nodes(&mut self, removed: &[Id], added: &[EdgeRow], _nodes: &[NodeRow]) -> Result<()> {
        self.apply_delta(removed, added)
    }
    /// (entity id, is host, is category) for every node, sorted (rebuild-equality check).
    fn node_flags(&self) -> Vec<(Id, bool, bool)> {
        vec![]
    }
    fn set_status(&mut self, claim: Id, status: Status) -> Result<()>;
    /// Q1 graph step: claim-id sequences of every simple path from `start` to an
    /// external_host within `max_hops`, skipping retracted edges. Paths continue through hosts.
    fn paths(&self, start: Id, max_hops: u32, deadline: Option<std::time::Instant>) -> Result<Vec<Vec<Id>>>;
    /// Status of the given edge claims (for the Q1 result).
    fn edge_status(&self, claims: &[Id]) -> Result<std::collections::HashMap<Id, Status>>;
    /// Hosts reachable from `start` within `max_hops`.
    fn reach(&self, start: Id, max_hops: u32) -> Result<Vec<Id>>;
    /// Q5: for every (category, host) pair with a path, the distance and one shortest path.
    fn leaks(&self) -> Result<Vec<Leak>>;
    /// Q4 traversal: entities within `max_hops` downstream of the seeds (seeds included).
    fn downstream(&self, seeds: &[Id], max_hops: u32) -> Result<Vec<Id>>;
    /// Q6 graph step: entities within `hops` undirected hops (entity included).
    fn within(&self, entity: Id, hops: u32) -> Result<Vec<Id>>;
    /// Q2 edge diff graph step: all edges (any status) whose source is reachable from any
    /// data category over non-retracted edges (categories themselves count as reachable).
    fn category_reachable_edges(&self) -> Result<Vec<EdgeRow>>;
    /// All edges, sorted by claim id (used to check incremental update against a rebuild).
    fn edges(&self) -> Result<Vec<EdgeRow>>;
    fn node_count(&self) -> u64;
    fn edge_count(&self) -> u64;
    fn est_bytes(&self) -> u64;
    fn disk_bytes(&self) -> u64 {
        0
    }
}
