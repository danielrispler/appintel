//! Extension point: LadybugDB projection. NOT IMPLEMENTED YET.
//!
//! To implement (see ADDING_A_PROJECTION.md): fill in `LadybugProj` so that every `Projection`
//! method answers from LadybugDB through the `lbug` crate (in-process; database directory under data/), enable it behind the `ladybug` cargo feature (add the driver
//! crate there), and run the correctness check for `pg+ladybug`. Nothing else in the crate needs
//! to change: `backends::projected::new_projection("ladybug")` already routes here, and the
//! harness already knows the candidate name `pg+ladybug`.
//!
//! Semantics the implementation must match (the reference checks them):
//! - edges are relation claims (object not null); retracted edges are stored but never traversed;
//! - `paths`: simple paths (no repeated entity) from `start`, at most `max_hops` edges, every
//!   path that ends at an `external_host` node is returned and traversal continues through hosts;
//!   return the claim-id sequence of each path; honour `deadline` (return `Timeout`);
//! - `reach`, `downstream`, `within`, `leaks`, `category_reachable_edges`: see `store.rs`.

use crate::model::*;
use crate::store::Projection;
use anyhow::{bail, Result};
use std::collections::HashMap;
use std::time::Instant;

pub fn new_projection() -> Result<Box<dyn Projection>> {
    // Replace with `Ok(Box::new(LadybugProj::new()?))` once implemented.
    bail!("LadybugDB projection is not implemented yet (extension point, see ADDING_A_PROJECTION.md)")
}

/// Skeleton. Hold an `lbug` Database and Connection (wrap in a Mutex if they are not Sync). Report disk_bytes from the database directory.
#[allow(dead_code)]
pub struct LadybugProj;

#[allow(unused_variables)]
impl Projection for LadybugProj {
    fn name(&self) -> String {
        "ladybug".into()
    }
    fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()> {
        bail!("todo: bulk-load nodes and edges (COPY FROM a temporary CSV or Parquet file, or batched CREATE; record which)")
    }
    fn apply_delta(&mut self, removed: &[Id], added: &[EdgeRow]) -> Result<()> {
        bail!("todo: delete edges by claim id, insert added edges")
    }
    fn set_status(&mut self, claim: Id, status: Status) -> Result<()> {
        bail!("todo")
    }
    fn edge_status(&self, claims: &[Id]) -> Result<HashMap<Id, Status>> {
        bail!("todo")
    }
    fn paths(&self, start: Id, max_hops: u32, deadline: Option<Instant>) -> Result<Vec<Vec<Id>>> {
        bail!("todo: Cypher MATCH p = (a)-[:E*1..k]->(h) WITH ACYCLIC/TRAIL semantics as available; check the default recursion limit (30)")
    }
    fn reach(&self, start: Id, max_hops: u32) -> Result<Vec<Id>> {
        bail!("todo")
    }
    fn leaks(&self) -> Result<Vec<Leak>> {
        bail!("todo: one shortest path per (category, host) pair")
    }
    fn downstream(&self, seeds: &[Id], max_hops: u32) -> Result<Vec<Id>> {
        bail!("todo")
    }
    fn within(&self, entity: Id, hops: u32) -> Result<Vec<Id>> {
        bail!("todo")
    }
    fn category_reachable_edges(&self) -> Result<Vec<EdgeRow>> {
        bail!("todo")
    }
    fn edges(&self) -> Result<Vec<EdgeRow>> {
        bail!("todo")
    }
    fn node_count(&self) -> u64 {
        0
    }
    fn edge_count(&self) -> u64 {
        0
    }
    fn est_bytes(&self) -> u64 {
        0
    }
}
