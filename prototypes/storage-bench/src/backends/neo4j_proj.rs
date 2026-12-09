//! Extension point: Neo4j Community projection. NOT IMPLEMENTED YET.
//!
//! To implement (see ADDING_A_PROJECTION.md): fill in `Neo4jProj` so that every `Projection`
//! method answers from a Neo4j Community server (JDK and tarball under .tools/, data under data/) over Bolt (`neo4rs`), enable it behind the `neo4j` cargo feature (add the driver
//! crate there), and run the correctness check for `pg+neo4j`. Nothing else in the crate needs
//! to change: `backends::projected::new_projection("neo4j")` already routes here, and the
//! harness already knows the candidate name `pg+neo4j`.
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
    // Replace with `Ok(Box::new(Neo4jProj::new()?))` once implemented.
    bail!("Neo4j Community projection is not implemented yet (extension point, see ADDING_A_PROJECTION.md)")
}

/// Skeleton. Hold a Bolt client and a tokio runtime for neo4rs. Report the server process id through the composite store if memory is to be summed.
#[allow(dead_code)]
pub struct Neo4jProj;

#[allow(unused_variables)]
impl Projection for Neo4jProj {
    fn name(&self) -> String {
        "neo4j".into()
    }
    fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()> {
        bail!("todo: bulk-load nodes and edges (batched UNWIND $rows or neo4j-admin import; record which)")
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
        bail!("todo: Cypher MATCH p = (a)-[:E*1..k]->(h:Host) WHERE all nodes distinct; Neo4j relationship-isomorphism is trail semantics, so add a node-uniqueness predicate")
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
