//! Composite candidate: a record store (PostgreSQL or SQLite) plus a projection of one served
//! snapshot. Graph steps go to the projection, evidence and everything else to the record store.
//! A graph call for any other snapshot falls back to the record store's SQL (counted), except
//! Q2 edge diff, which builds projections on demand (DESIGN.md "Operations").
//!
//! E3 fixes (docs/prototypes/storage-rebenchmark-e3-protocol.md, section 4):
//! - F1/F2: the projection serves named refs, one per repository. It advances only when a commit
//!   moves a served ref, by the difference between the served head and the new head, so merges
//!   are incremental and feature commits never take over the served snapshot.
//! - F3: every graph read checks freshness and reads under one guard.
//! - F4: delta-added endpoints carry their entity rows (host and category flags).
//! - F6: one update event per real update, bound to its old and new head.
//!
//! `Legacy` switches each fix back to the original code path. It exists only so that the
//! self-test can show that every test fails on the original behaviour (negative controls).

use super::*;
use crate::model::*;
use crate::store::*;
use anyhow::{bail, Result};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

/// Original behaviours, for negative controls only.
#[derive(Clone, Copy, Debug, Default)]
pub struct Legacy {
    /// Advance on any commit whose first parent is a served head (original F1/F2 defect).
    pub advance_any_child: bool,
    /// Check freshness and read under separate lock acquisitions (original F3 defect).
    pub split_lock: bool,
    /// Apply deltas without entity rows (original F4 defect).
    pub no_node_rows: bool,
}

/// One incremental update of the served projection (F6).
#[derive(Clone, Debug, serde::Serialize)]
pub struct UpdateEvent {
    pub seq: u64,
    pub repo_id: Id,
    pub ref_name: String,
    pub old_head: Id,
    pub new_head: Id,
    pub removed: u64,
    pub added: u64,
    pub fetch_s: f64,
    pub apply_s: f64,
    /// record-store commit returned -> projection serves the new head
    pub staleness_s: f64,
}

struct Served {
    /// one head per repository, in snapshot order
    heads: Vec<Id>,
    repos: Vec<Id>,
    refs: Vec<String>,
    proj: Box<dyn Projection>,
}

type Hook = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Shared {
    served: RwLock<Option<Served>>,
    stats: Mutex<ProjectionStats>,
    events: Mutex<Vec<UpdateEvent>>,
    seq: AtomicU64,
    fallbacks: AtomicU64,
    on_demand: AtomicU64,
    hits: AtomicU64,
    legacy: Mutex<Legacy>,
    /// test hook run between the freshness check and the read (F3 self-test)
    race_hook: Mutex<Option<Hook>>,
    /// test injection: the next projection update fails after the record-store commit
    fail_next_update: AtomicBool,
}

pub struct ProjectedStore<R: RecordStore> {
    rec: R,
    kind: String,
    name: String,
    shared: Arc<Shared>,
    deadline: Option<Duration>,
    /// the snapshot the last graph read was answered for (reads with an empty snapshot ask
    /// for the latest served heads)
    pub last_snap: Vec<Id>,
}

impl<R: RecordStore> ProjectedStore<R> {
    pub fn new(rec: R, kind: &str, name: &str) -> Self {
        ProjectedStore { rec, kind: kind.into(), name: name.into(), shared: Arc::new(Shared::default()), deadline: None, last_snap: vec![] }
    }

    pub fn rec(&mut self) -> &mut R {
        &mut self.rec
    }

    pub fn set_legacy(&self, l: Legacy) {
        *self.shared.legacy.lock().unwrap() = l;
    }
    fn legacy(&self) -> Legacy {
        *self.shared.legacy.lock().unwrap()
    }
    pub fn set_race_hook(&self, h: Option<Hook>) {
        *self.shared.race_hook.lock().unwrap() = h;
    }
    pub fn fail_next_update(&self) {
        self.shared.fail_next_update.store(true, Ordering::SeqCst);
    }

    /// Another handle on the same record store and the same served projection.
    pub fn connect_typed(&self) -> Result<ProjectedStore<R>> {
        Ok(ProjectedStore { rec: self.rec.connect_record()?, kind: self.kind.clone(), name: self.name.clone(), shared: self.shared.clone(), deadline: self.deadline, last_snap: vec![] })
    }

    /// The served heads, one per repository (None before any serve).
    pub fn served_heads(&self) -> Option<Vec<Id>> {
        self.shared.served.read().unwrap().as_ref().map(|s| s.heads.clone())
    }

    /// (projection hits, fallbacks to SQL, on-demand builds)
    pub fn counters(&self) -> (u64, u64, u64) {
        (self.shared.hits.load(Ordering::Relaxed), self.shared.fallbacks.load(Ordering::Relaxed), self.shared.on_demand.load(Ordering::Relaxed))
    }

    pub fn est_bytes(&self) -> u64 {
        self.shared.served.read().unwrap().as_ref().map(|s| s.proj.est_bytes()).unwrap_or(0)
    }

    pub fn drain_events(&self) -> Vec<UpdateEvent> {
        std::mem::take(&mut *self.shared.events.lock().unwrap())
    }

    /// Serve the given heads as the named refs (one per repository).
    pub fn serve_refs(&mut self, heads: &[Id], refs: &[String]) -> Result<()> {
        let repo_of = self.rec.commit_repo_ids(heads)?;
        let repos: Vec<Id> = heads.iter().map(|h| repo_of.get(h).cloned().unwrap_or(-1)).collect();
        let (p, fetch, build) = self.build_for(heads)?;
        let mut st = self.shared.stats.lock().unwrap();
        st.last_fetch_s = fetch;
        st.last_build_s = build;
        *self.shared.served.write().unwrap() = Some(Served { heads: heads.to_vec(), repos, refs: refs.to_vec(), proj: p });
        Ok(())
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

    /// A fresh projection of `snap`, for independent rebuild-equality checks.
    pub fn fresh_projection(&mut self, snap: &[Id]) -> Result<Box<dyn Projection>> {
        Ok(self.build_for(snap)?.0)
    }

    /// Run `f` on the served projection if it serves `snap`. Fixed: the check and the read hold
    /// one read guard. Legacy: check, release, re-acquire (the original split).
    fn with_served<T>(&self, snap: &[Id], f: impl FnOnce(&dyn Projection) -> Result<T>) -> Option<Result<T>> {
        let hook = self.shared.race_hook.lock().unwrap().clone();
        if self.legacy().split_lock {
            let ok = self.shared.served.read().unwrap().as_ref().is_some_and(|s| s.heads == snap);
            if !ok {
                return None;
            }
            if let Some(h) = hook {
                h();
            }
            let g = self.shared.served.read().unwrap();
            self.shared.hits.fetch_add(1, Ordering::Relaxed);
            return Some(f(g.as_ref().unwrap().proj.as_ref()));
        }
        let g = self.shared.served.read().unwrap();
        match g.as_ref() {
            Some(s) if s.heads == snap => {
                if let Some(h) = hook {
                    h();
                }
                self.shared.hits.fetch_add(1, Ordering::Relaxed);
                Some(f(s.proj.as_ref()))
            }
            _ => None,
        }
    }

    /// An empty snapshot means "the latest served heads".
    fn resolve(&mut self, snap: &[Id]) -> Vec<Id> {
        let s = if snap.is_empty() { self.served_heads().unwrap_or_default() } else { snap.to_vec() };
        self.last_snap = s.clone();
        s
    }

    /// (all edge keys, reachable edges) of one side of a Q2 edge diff.
    fn side(&mut self, snap: &[Id]) -> Result<(HashSet<i64>, Vec<EdgeRow>)> {
        if let Some(r) = self.with_served(snap, |p| Ok((p.edges()?.into_iter().map(|e| e.key).collect(), p.category_reachable_edges()?))) {
            return r;
        }
        self.shared.on_demand.fetch_add(1, Ordering::Relaxed);
        let (p, _, _) = self.build_for(snap)?;
        Ok((p.edges()?.into_iter().map(|e| e.key).collect(), p.category_reachable_edges()?))
    }

    /// Move a served head from `old` to `new` by the difference of their unit versions.
    fn advance(&mut self, pos: usize, old: Id, new: Id, committed: Instant, ref_name: &str, repo_id: Id) -> Result<()> {
        let t = Instant::now();
        let before: HashSet<Id> = self.rec.snapshot_uvs(&[old])?.into_iter().collect();
        let after: HashSet<Id> = self.rec.snapshot_uvs(&[new])?.into_iter().collect();
        let gone: Vec<Id> = before.difference(&after).cloned().collect();
        let added_uvs: Vec<Id> = after.difference(&before).cloned().collect();
        let removed = self.rec.uv_edge_ids(&gone)?;
        let added = self.rec.uv_edges(&added_uvs)?;
        let legacy = self.legacy();
        let nodes = if legacy.no_node_rows {
            vec![]
        } else {
            let mut ids: Vec<Id> = added.iter().flat_map(|e| [e.src, e.dst]).collect();
            ids.sort();
            ids.dedup();
            self.rec.node_rows(&ids)?
        };
        let fetch = t.elapsed().as_secs_f64();
        if self.shared.fail_next_update.swap(false, Ordering::SeqCst) {
            bail!("injected projection update failure after the record-store commit");
        }
        let t = Instant::now();
        {
            let mut g = self.shared.served.write().unwrap();
            let s = g.as_mut().unwrap();
            if s.heads[pos] != old {
                bail!("served head of {ref_name} moved concurrently ({} != {old})", s.heads[pos]);
            }
            if legacy.no_node_rows {
                s.proj.apply_delta(&removed, &added)?;
            } else {
                s.proj.apply_delta_nodes(&removed, &added, &nodes)?;
            }
            s.heads[pos] = new;
        }
        let apply = t.elapsed().as_secs_f64();
        let staleness = committed.elapsed().as_secs_f64();
        let ev = UpdateEvent { seq: self.shared.seq.fetch_add(1, Ordering::SeqCst), repo_id, ref_name: ref_name.to_string(), old_head: old, new_head: new, removed: removed.len() as u64, added: added.len() as u64, fetch_s: fetch, apply_s: apply, staleness_s: staleness };
        self.shared.events.lock().unwrap().push(ev);
        let mut st = self.shared.stats.lock().unwrap();
        st.last_fetch_s = fetch;
        st.last_delta_s = apply;
        st.last_delta_edges = (removed.len() + added.len()) as u64;
        st.staleness_s = staleness;
        Ok(())
    }

    /// After a record-store commit: advance the served projection if the commit moved a
    /// served ref.
    fn after_commit(&mut self, c: &CommitWrite, committed: Instant) -> Result<()> {
        if self.legacy().advance_any_child {
            // the original rule: any commit whose first parent is a served head
            let parent = c.parents.first().map(|p| p.parent_id);
            let pos = {
                let g = self.shared.served.read().unwrap();
                g.as_ref().and_then(|s| parent.and_then(|p| s.heads.iter().position(|x| *x == p)))
            };
            let Some(pos) = pos else { return Ok(()) };
            return self.advance(pos, parent.unwrap(), c.commit.id, committed, &c.ref_name, c.commit.repo_id);
        }
        let found = {
            let g = self.shared.served.read().unwrap();
            g.as_ref().and_then(|s| (0..s.heads.len()).find(|i| s.repos[*i] == c.commit.repo_id && s.refs[*i] == c.ref_name).map(|i| (i, s.heads[i])))
        };
        let Some((pos, old)) = found else { return Ok(()) };
        self.advance(pos, old, c.commit.id, committed, &c.ref_name, c.commit.repo_id)
    }

    /// Commit with a compare-and-swap of the commit's ref, then advance the projection.
    pub fn w2_commit_ref(&mut self, c: &CommitWrite, expected_old: Option<Id>) -> Result<bool> {
        if !self.rec.w2_commit_ref(c, expected_old)? {
            return Ok(false);
        }
        let committed = Instant::now();
        self.after_commit(c, committed)?;
        Ok(true)
    }

    /// Follow commits made by other processes: read the served refs from the record store and
    /// advance to their heads.
    pub fn sync_refs(&mut self) -> Result<u64> {
        let targets: Vec<(usize, Id, String, Id)> = {
            let g = self.shared.served.read().unwrap();
            let Some(s) = g.as_ref() else { return Ok(0) };
            (0..s.heads.len()).map(|i| (i, s.repos[i], s.refs[i].clone(), s.heads[i])).collect()
        };
        let mut n = 0;
        for (pos, repo, name, old) in targets {
            if let Some(h) = self.rec.ref_get(repo, &name)? {
                if h != old {
                    self.advance(pos, old, h, Instant::now(), &name, repo)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// Independent rebuild-equality check: build a fresh projection at `expected` heads (the
    /// harness's own ref tracker, not the projection's) and compare.
    pub fn check_against(&mut self, expected: &[Id]) -> Result<serde_json::Value> {
        let served = self.served_heads();
        let fresh = self.fresh_projection(expected)?;
        let g = self.shared.served.read().unwrap();
        let Some(s) = g.as_ref() else { bail!("no served projection") };
        let (ce, fe) = (s.proj.edges()?, fresh.edges()?);
        let edges_equal = ce == fe;
        let flags_equal = s.proj.node_flags() == fresh.node_flags();
        let leak = |p: &dyn Projection| -> Result<Vec<(Id, Id, u32)>> { Ok(p.leaks()?.into_iter().map(|l| (l.category, l.host, l.dist)).collect()) };
        let leaks_equal = leak(s.proj.as_ref())? == leak(fresh.as_ref())?;
        let heads_match = served.as_deref() == Some(expected);
        Ok(serde_json::json!({
            "expected_heads": expected, "served_heads": served, "heads_match": heads_match,
            "edges_equal": edges_equal, "node_flags_equal": flags_equal, "leaks_equal": leaks_equal,
            "edges": fe.len(), "ok": heads_match && edges_equal && flags_equal && leaks_equal,
        }))
    }
}

impl<R: RecordStore> Reads for ProjectedStore<R> {
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult> {
        let snap = self.resolve(snap);
        let deadline = self.deadline.map(|d| Instant::now() + d);
        let got = self.with_served(&snap, |p| {
            let paths = p.paths(category, max_hops, deadline)?;
            let mut ids: Vec<Id> = paths.iter().flatten().cloned().collect();
            ids.sort();
            ids.dedup();
            let st = p.edge_status(&ids)?;
            Ok((paths, st))
        });
        let Some(r) = got else {
            self.fallback();
            return self.rec.q1_paths(category, max_hops, &snap);
        };
        let (paths, status) = r?;
        let ids: Vec<Id> = status.keys().cloned().collect();
        let ev = self.rec.evidence_for(&ids)?;
        Ok(assemble_paths(paths, &status, &ev))
    }

    fn q1_reach(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<Vec<Id>> {
        let snap = self.resolve(snap);
        match self.with_served(&snap, |p| p.reach(category, max_hops)) {
            Some(r) => r,
            None => {
                self.fallback();
                self.rec.q1_reach(category, max_hops, &snap)
            }
        }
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
        let snap = self.resolve(snap);
        self.rec.q3_requirement(req, &snap)
    }

    fn q4_affected(&mut self, path: &str, snap: &[Id]) -> Result<Affected> {
        let snap = self.resolve(snap);
        let seeds = self.rec.q4_seed(path, &snap)?;
        let mut claims: Vec<Id> = seeds.iter().map(|x| x.0).collect();
        claims.sort();
        claims.dedup();
        let mut s: Vec<Id> = seeds.iter().flat_map(|x| std::iter::once(x.1).chain(x.2)).collect();
        s.sort();
        s.dedup();
        let Some(entities) = self.with_served(&snap, |p| p.downstream(&s, 6)) else {
            self.fallback();
            return self.rec.q4_affected(path, &snap);
        };
        let entities = entities?;
        let requirements = self.rec.q4_reqs(&entities, &snap)?;
        Ok(Affected { claims, entities, requirements })
    }

    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>> {
        let snap = self.resolve(snap);
        match self.with_served(&snap, |p| p.leaks()) {
            Some(r) => r,
            None => {
                self.fallback();
                self.rec.q5_any_leak(&snap)
            }
        }
    }

    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>> {
        let snap = self.resolve(snap);
        let Some(nodes) = self.with_served(&snap, |p| p.within(entity, 2)) else {
            self.fallback();
            return self.rec.q6_neighbourhood(entity, &snap);
        };
        let nodes = nodes?;
        self.rec.q6_claims(&nodes, &snap)
    }

    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64> {
        let snap = self.resolve(snap);
        self.rec.q6_export(&snap, sink)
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
        self.after_commit(c, committed)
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

    /// Serve `snap` as the `main` ref of every repository.
    fn serve_snapshot(&mut self, snap: &[Id]) -> Result<()> {
        let refs = vec!["main".to_string(); snap.len()];
        self.serve_refs(snap, &refs)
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
        Ok(Box::new(self.connect_typed()?))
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
            st.snapshot = s.heads.clone();
            st.nodes = s.proj.node_count();
            st.edges = s.proj.edge_count();
            st.est_bytes = s.proj.est_bytes();
            st.disk_bytes = s.proj.disk_bytes();
        }
        st.fallbacks = self.shared.fallbacks.load(Ordering::Relaxed);
        st.on_demand_builds = self.shared.on_demand.load(Ordering::Relaxed);
        st.hits = self.shared.hits.load(Ordering::Relaxed);
        Some(st)
    }

    /// The original check (against the projection's own snapshot); E3 uses `check_against`.
    fn projection_check_rebuild(&mut self) -> Result<Option<bool>> {
        let Some(snap) = self.served_heads() else { return Ok(None) };
        Ok(Some(self.check_against(&snap)?["ok"].as_bool().unwrap_or(false)))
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
