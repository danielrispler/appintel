//! Composite candidate: a record store (PostgreSQL or SQLite) plus a projection of one served
//! snapshot. Graph steps go to the projection, evidence and everything else to the record store.
//! A graph call for any other snapshot falls back to the record store's SQL (counted), except
//! Q2 edge diff, which builds projections on demand (DESIGN.md "Operations").

use super::*;
use crate::model::*;
use crate::store::*;
use anyhow::{bail, Result};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub fn new_projection(kind: &str) -> Result<Box<dyn Projection>> {
    match kind {
        #[cfg(feature = "petgraph")]
        "petgraph" => Ok(Box::new(super::petgraph_proj::PetgraphProj::new())),
        "ladybug" => super::ladybug_proj::new_projection(),
        "neo4j" => super::neo4j_proj::new_projection(),
        other => bail!("projection backend {other} not compiled in (check cargo features)"),
    }
}

struct Served {
    snap: Vec<Id>,
    proj: Box<dyn Projection>,
}

#[derive(Default)]
struct Shared {
    served: RwLock<Option<Served>>,
    stats: Mutex<ProjectionStats>,
    fallbacks: AtomicU64,
    on_demand: AtomicU64,
}

pub struct ProjectedStore<R: RecordStore> {
    rec: R,
    kind: String,
    name: String,
    shared: Arc<Shared>,
    deadline: Option<Duration>,
}

impl<R: RecordStore> ProjectedStore<R> {
    pub fn new(rec: R, kind: &str, name: &str) -> Self {
        ProjectedStore { rec, kind: kind.into(), name: name.into(), shared: Arc::new(Shared::default()), deadline: None }
    }

    fn is_served(&self, snap: &[Id]) -> bool {
        self.shared.served.read().unwrap().as_ref().is_some_and(|s| s.snap == snap)
    }

    fn fallback(&self) {
        self.shared.fallbacks.fetch_add(1, Ordering::Relaxed);
    }

    fn build_for(&mut self, snap: &[Id]) -> Result<(Box<dyn Projection>, f64, f64)> {
        let t = Instant::now();
        let (nodes, edges) = self.rec.snapshot_graph(snap)?;
        let fetch = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut p = new_projection(&self.kind)?;
        p.build(&nodes, &edges)?;
        Ok((p, fetch, t.elapsed().as_secs_f64()))
    }

    /// (all edge keys, reachable edges) of one side of a Q2 edge diff.
    fn side(&mut self, snap: &[Id]) -> Result<(HashSet<i64>, Vec<EdgeRow>)> {
        if self.is_served(snap) {
            let g = self.shared.served.read().unwrap();
            let p = &g.as_ref().unwrap().proj;
            return Ok((p.edges()?.into_iter().map(|e| e.key).collect(), p.category_reachable_edges()?));
        }
        self.shared.on_demand.fetch_add(1, Ordering::Relaxed);
        let (p, _, _) = self.build_for(snap)?;
        Ok((p.edges()?.into_iter().map(|e| e.key).collect(), p.category_reachable_edges()?))
    }
}

impl<R: RecordStore> Reads for ProjectedStore<R> {
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult> {
        if !self.is_served(snap) {
            self.fallback();
            return self.rec.q1_paths(category, max_hops, snap);
        }
        let deadline = self.deadline.map(|d| Instant::now() + d);
        let (paths, status) = {
            let g = self.shared.served.read().unwrap();
            let p = &g.as_ref().unwrap().proj;
            let paths = p.paths(category, max_hops, deadline)?;
            let mut ids: Vec<Id> = paths.iter().flatten().cloned().collect();
            ids.sort();
            ids.dedup();
            let st = p.edge_status(&ids)?;
            (paths, st)
        };
        let ids: Vec<Id> = status.keys().cloned().collect();
        let ev = self.rec.evidence_for(&ids)?;
        Ok(assemble_paths(paths, &status, &ev))
    }

    fn q1_reach(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<Vec<Id>> {
        if !self.is_served(snap) {
            self.fallback();
            return self.rec.q1_reach(category, max_hops, snap);
        }
        let g = self.shared.served.read().unwrap();
        g.as_ref().unwrap().proj.reach(category, max_hops)
    }

    fn q2_flow_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        self.rec.q2_flow_diff(a, b)
    }

    fn q2_edge_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        let (ka, ra) = self.side(a)?;
        let (kb, rb) = self.side(b)?;
        let mut v: Vec<DiffRow> = Vec::new();
        for e in ra {
            if !kb.contains(&e.key) {
                v.push(DiffRow { side: 0, key: e.key, status: e.status });
            }
        }
        for e in rb {
            if !ka.contains(&e.key) {
                v.push(DiffRow { side: 1, key: e.key, status: e.status });
            }
        }
        v.sort();
        v.dedup();
        Ok(v)
    }

    fn q3_requirement(&mut self, req: Id, snap: &[Id]) -> Result<Vec<ReqClaimRow>> {
        self.rec.q3_requirement(req, snap)
    }

    fn q4_affected(&mut self, path: &str, snap: &[Id]) -> Result<Affected> {
        if !self.is_served(snap) {
            self.fallback();
            return self.rec.q4_affected(path, snap);
        }
        let seeds = self.rec.q4_seed(path, snap)?;
        let mut claims: Vec<Id> = seeds.iter().map(|x| x.0).collect();
        claims.sort();
        claims.dedup();
        let mut s: Vec<Id> = seeds.iter().flat_map(|x| std::iter::once(x.1).chain(x.2)).collect();
        s.sort();
        s.dedup();
        let entities = {
            let g = self.shared.served.read().unwrap();
            g.as_ref().unwrap().proj.downstream(&s, 6)?
        };
        let requirements = self.rec.q4_reqs(&entities, snap)?;
        Ok(Affected { claims, entities, requirements })
    }

    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>> {
        if !self.is_served(snap) {
            self.fallback();
            return self.rec.q5_any_leak(snap);
        }
        let g = self.shared.served.read().unwrap();
        g.as_ref().unwrap().proj.leaks()
    }

    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>> {
        if !self.is_served(snap) {
            self.fallback();
            return self.rec.q6_neighbourhood(entity, snap);
        }
        let nodes = {
            let g = self.shared.served.read().unwrap();
            g.as_ref().unwrap().proj.within(entity, 2)?
        };
        self.rec.q6_claims(&nodes, snap)
    }

    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64> {
        self.rec.q6_export(snap, sink)
    }
    fn q7_run_diff(&mut self, run1: Id, run2: Id) -> Result<Vec<RunDiffRow>> {
        self.rec.q7_run_diff(run1, run2)
    }
    fn q8_runs(&mut self, repo: Id) -> Result<Vec<RunSummary>> {
        self.rec.q8_runs(repo)
    }
    fn q8_blob(&mut self, evidence_id: Id) -> Result<Option<Vec<u8>>> {
        self.rec.q8_blob(evidence_id)
    }
}

impl<R: RecordStore> Store for ProjectedStore<R> {
    fn info(&self) -> StoreInfo {
        let mut i = self.rec.info();
        i.candidate = self.name.clone();
        i.graph_variant = format!("projection:{}", self.kind);
        if let Some(s) = self.shared.served.read().unwrap().as_ref() {
            i.settings.insert("projection_version".into(), s.proj.version());
        }
        i.notes.push("graph steps of q1, q4, q5, q6_neighbourhood and q2_edge_diff from the projection; evidence and the rest from the record store".into());
        i.notes.push("graph calls for a snapshot other than the served one fall back to the record store's SQL; q2_edge_diff builds on demand instead".into());
        i
    }

    fn w1_bulk_load(&mut self, init: &InitialLoad) -> Result<LoadStats> {
        self.rec.w1_bulk_load(init)
    }

    fn w2_commit(&mut self, c: &CommitWrite) -> Result<()> {
        self.rec.w2_commit(c)?;
        let committed = Instant::now();
        let parent = c.parents.first().map(|p| p.parent_id);
        let pos = {
            let g = self.shared.served.read().unwrap();
            g.as_ref().and_then(|s| parent.and_then(|p| s.snap.iter().position(|x| *x == p)))
        };
        let Some(pos) = pos else { return Ok(()) };
        // incremental update: edges of unit versions that entered and left the manifest
        let t = Instant::now();
        let before: HashSet<Id> = self.rec.snapshot_uvs(&[parent.unwrap()])?.into_iter().collect();
        let after: HashSet<Id> = self.rec.snapshot_uvs(&[c.commit.id])?.into_iter().collect();
        let gone: Vec<Id> = before.difference(&after).cloned().collect();
        let new: Vec<Id> = after.difference(&before).cloned().collect();
        let removed = self.rec.uv_edge_ids(&gone)?;
        let added = self.rec.uv_edges(&new)?;
        let fetch = t.elapsed().as_secs_f64();
        let t = Instant::now();
        {
            let mut g = self.shared.served.write().unwrap();
            let s = g.as_mut().unwrap();
            s.proj.apply_delta(&removed, &added)?;
            s.snap[pos] = c.commit.id;
        }
        let apply = t.elapsed().as_secs_f64();
        let mut st = self.shared.stats.lock().unwrap();
        st.last_fetch_s = fetch;
        st.last_delta_s = apply;
        st.last_delta_edges = (removed.len() + added.len()) as u64;
        st.staleness_s = committed.elapsed().as_secs_f64();
        Ok(())
    }

    fn w3_status(&mut self, claim: Id, new_status: Status, at: i64) -> Result<()> {
        self.rec.w3_status(claim, new_status, at)?;
        if let Some(s) = self.shared.served.write().unwrap().as_mut() {
            s.proj.set_status(claim, new_status)?;
        }
        Ok(())
    }

    fn w4_append(&mut self, run: &Run, calls: &[LlmCall], blob: &Blob) -> Result<()> {
        self.rec.w4_append(run, calls, blob)
    }

    fn serve_snapshot(&mut self, snap: &[Id]) -> Result<()> {
        let (p, fetch, build) = self.build_for(snap)?;
        let mut st = self.shared.stats.lock().unwrap();
        st.last_fetch_s = fetch;
        st.last_build_s = build;
        *self.shared.served.write().unwrap() = Some(Served { snap: snap.to_vec(), proj: p });
        Ok(())
    }

    fn set_deadline(&mut self, d: Option<Duration>) {
        self.deadline = d;
        self.rec.set_deadline(d);
    }
    fn set_graph_variant(&mut self, v: &str) {
        // only used by fallbacks
        if GRAPH_VARIANTS.contains(&v) {
            self.rec.set_graph_variant(v);
        }
    }
    fn analyze(&mut self) -> Result<f64> {
        self.rec.analyze()
    }
    fn resolve_snapshot_only(&mut self, snap: &[Id]) -> Result<u64> {
        self.rec.resolve_snapshot_only(snap)
    }

    fn connect(&self) -> Result<Box<dyn Store>> {
        Ok(Box::new(ProjectedStore { rec: self.rec.connect_record()?, kind: self.kind.clone(), name: self.name.clone(), shared: self.shared.clone(), deadline: self.deadline }))
    }

    fn disk(&mut self) -> Result<DiskReport> {
        self.rec.disk()
    }
    fn server_pids(&self) -> Vec<u32> {
        let mut v = self.rec.server_pids();
        if self.kind == "neo4j" {
            v.extend(super::neo4j_proj::server_pid());
        }
        v
    }
    fn engine_memory(&self) -> Option<u64> {
        self.rec.engine_memory()
    }

    fn projection_stats(&self) -> Option<ProjectionStats> {
        let mut st = self.shared.stats.lock().unwrap().clone();
        if let Some(s) = self.shared.served.read().unwrap().as_ref() {
            st.snapshot = s.snap.clone();
            st.nodes = s.proj.node_count();
            st.edges = s.proj.edge_count();
            st.est_bytes = s.proj.est_bytes();
            st.disk_bytes = s.proj.disk_bytes();
        }
        st.fallbacks = self.shared.fallbacks.load(Ordering::Relaxed);
        st.on_demand_builds = self.shared.on_demand.load(Ordering::Relaxed);
        Some(st)
    }

    fn projection_check_rebuild(&mut self) -> Result<Option<bool>> {
        let snap = match self.shared.served.read().unwrap().as_ref() {
            Some(s) => s.snap.clone(),
            None => return Ok(None),
        };
        let (fresh, _, _) = self.build_for(&snap)?;
        let g = self.shared.served.read().unwrap();
        let cur = g.as_ref().unwrap().proj.edges()?;
        let new = fresh.edges()?;
        let same_edges = cur == new;
        // node sets may differ only by isolated nodes left after edge removal; compare reachability too
        let same_leaks = {
            let a: Vec<(Id, Id, u32)> = g.as_ref().unwrap().proj.leaks()?.into_iter().map(|l| (l.category, l.host, l.dist)).collect();
            let b: Vec<(Id, Id, u32)> = fresh.leaks()?.into_iter().map(|l| (l.category, l.host, l.dist)).collect();
            a == b
        };
        Ok(Some(same_edges && same_leaks))
    }

    fn shutdown(&mut self) -> Result<()> {
        *self.shared.served.write().unwrap() = None;
        if self.kind == "neo4j" {
            super::neo4j_proj::stop_server()?;
        }
        self.rec.shutdown()
    }
    fn restart(&mut self) -> Result<()> {
        self.rec.restart()?;
        if self.kind == "neo4j" {
            super::neo4j_proj::ensure_server()?;
        }
        Ok(())
    }
    fn destroy(&mut self) -> Result<()> {
        *self.shared.served.write().unwrap() = None;
        if self.kind == "neo4j" {
            super::neo4j_proj::stop_server()?;
        }
        self.rec.destroy()
    }
}
