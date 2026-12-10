//! Plain-Rust reference answers for every read operation, computed over the in-memory rows.
//! Written independently of the projection code (different traversal code) on purpose.

use crate::gen::Dataset;
use crate::model::*;
use crate::store::Reads;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub struct Reference {
    claims: HashMap<Id, Claim>,
    evidence: Vec<Evidence>,
    ev_of_claim: HashMap<Id, Vec<usize>>,
    ev_by_id: HashMap<Id, usize>,
    ev_by_path: HashMap<String, Vec<usize>>,
    manifest: HashMap<Id, Vec<Id>>,
    uv_claims: HashMap<Id, Vec<Id>>,
    flow_uv: HashSet<Id>,
    links: Vec<ClaimLink>,
    links_by_claim: HashMap<Id, Vec<usize>>,
    req_claims: HashMap<Id, Vec<(Id, String)>>,
    claim_reqs: HashMap<Id, Vec<Id>>,
    kind: HashMap<Id, String>,
    categories: Vec<Id>,
    runs: Vec<Run>,
    llm: HashMap<Id, Vec<LlmCall>>,
    blobs: HashMap<Id, Blob>,
    /// Claims with a larger id have not been written to the store yet (claim ids follow write
    /// order). Only Q3's link lookup can reach such claims, through supersedes links.
    pub claim_watermark: Id,
    /// E3: when set, the claims that exist in the store (replaces the watermark, which cannot
    /// represent commits written out of id order by concurrent processes).
    pub written: Option<HashSet<Id>>,
}

impl Reference {
    pub fn new(ds: &Dataset) -> Reference {
        let mut r = Reference {
            claims: HashMap::new(),
            evidence: vec![],
            ev_of_claim: HashMap::new(),
            ev_by_id: HashMap::new(),
            ev_by_path: HashMap::new(),
            manifest: HashMap::new(),
            uv_claims: HashMap::new(),
            flow_uv: HashSet::new(),
            links: vec![],
            links_by_claim: HashMap::new(),
            req_claims: HashMap::new(),
            claim_reqs: HashMap::new(),
            kind: HashMap::new(),
            categories: vec![],
            runs: vec![],
            llm: HashMap::new(),
            blobs: HashMap::new(),
            claim_watermark: Id::MAX,
            written: None,
        };
        let flow_units: HashSet<Id> = ds.initial.base.units.iter().filter(|u| u.kind == UnitKind::Flow).map(|u| u.id).collect();
        for e in &ds.initial.base.entities {
            r.kind.insert(e.id, e.kind.clone());
            if e.kind == KIND_CATEGORY {
                r.categories.push(e.id);
            }
        }
        r.categories.sort();
        for c in all_writes(ds) {
            r.add(c, &flow_units);
        }
        // Q8 is checked right after the history is written, so only those runs are visible.
        let visible: HashSet<Id> = ds.initial.commits.iter().chain(ds.initial.eval.iter()).chain(ds.history.iter()).map(|c| c.run.id).collect();
        r.retain_runs(&visible);
        r
    }

    fn add(&mut self, c: &CommitWrite, flow_units: &HashSet<Id>) {
        if !c.manifest.is_empty() {
            self.manifest.insert(c.commit.id, c.manifest.iter().map(|x| x.1).collect());
        }
        for uv in &c.unit_versions {
            self.uv_claims.entry(uv.id).or_default();
            if flow_units.contains(&uv.unit_id) {
                self.flow_uv.insert(uv.id);
            }
        }
        for cl in &c.claims {
            if let Some(uv) = cl.unit_version_id {
                self.uv_claims.entry(uv).or_default().push(cl.id);
            }
            self.claims.insert(cl.id, cl.clone());
        }
        for e in &c.evidence {
            let i = self.evidence.len();
            self.evidence.push(e.clone());
            self.ev_of_claim.entry(e.claim_id).or_default().push(i);
            self.ev_by_id.insert(e.id, i);
            self.ev_by_path.entry(e.path.clone()).or_default().push(i);
        }
        for l in &c.links {
            let i = self.links.len();
            self.links.push(l.clone());
            self.links_by_claim.entry(l.src_claim_id).or_default().push(i);
            self.links_by_claim.entry(l.dst_claim_id).or_default().push(i);
        }
        for rc in &c.req_claims {
            self.req_claims.entry(rc.requirement_id).or_default().push((rc.claim_id, rc.role.to_string()));
            self.claim_reqs.entry(rc.claim_id).or_default().push(rc.requirement_id);
        }
        self.runs.push(c.run.clone());
        self.llm.entry(c.run.id).or_default().extend(c.llm_calls.iter().cloned());
        for b in &c.blobs {
            self.blobs.insert(b.id, b.clone());
        }
    }

    pub fn snap_claim_ids(&self, snap: &[Id]) -> Vec<Id> {
        let mut out = Vec::new();
        for c in snap {
            for uv in &self.manifest[c] {
                out.extend(self.uv_claims[uv].iter().cloned());
            }
        }
        out.sort();
        out
    }

    fn snap_set(&self, snap: &[Id]) -> HashSet<Id> {
        self.snap_claim_ids(snap).into_iter().collect()
    }

    /// Relation edges at a snapshot, all statuses.
    pub fn snap_edges(&self, snap: &[Id]) -> Vec<EdgeRow> {
        let mut v: Vec<EdgeRow> = self
            .snap_claim_ids(snap)
            .into_iter()
            .filter_map(|id| {
                let c = &self.claims[&id];
                c.object_id.map(|o| EdgeRow { claim_id: id, key: c.key, src: c.subject_id, dst: o, status: c.status })
            })
            .collect();
        v.sort();
        v
    }

    fn adjacency(&self, snap: &[Id]) -> HashMap<Id, Vec<(Id, Id)>> {
        let mut adj: HashMap<Id, Vec<(Id, Id)>> = HashMap::new();
        for e in self.snap_edges(snap) {
            if e.status != Status::Retracted {
                adj.entry(e.src).or_default().push((e.dst, e.claim_id));
            }
        }
        adj
    }

    fn is_host(&self, id: Id) -> bool {
        self.kind.get(&id).map(|k| k == KIND_HOST).unwrap_or(false)
    }

    fn locators(&self, claim: Id) -> Vec<Locator> {
        let mut v: Vec<Locator> = self
            .ev_of_claim
            .get(&claim)
            .map(|is| {
                is.iter()
                    .map(|i| {
                        let e = &self.evidence[*i];
                        Locator { kind: e.kind.to_string(), path: e.path.clone(), line_start: e.line_start, line_end: e.line_end }
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    /// BFS distances over non-retracted edges from several sources, up to `limit` hops.
    fn bfs(adj: &HashMap<Id, Vec<(Id, Id)>>, seeds: &[Id], limit: Option<u32>) -> HashMap<Id, u32> {
        let mut dist: HashMap<Id, u32> = HashMap::new();
        let mut q = VecDeque::new();
        for s in seeds {
            if dist.insert(*s, 0).is_none() {
                q.push_back(*s);
            }
        }
        while let Some(n) = q.pop_front() {
            let d = dist[&n];
            if limit.map(|l| d >= l).unwrap_or(false) {
                continue;
            }
            if let Some(es) = adj.get(&n) {
                for (m, _) in es {
                    if !dist.contains_key(m) {
                        dist.insert(*m, d + 1);
                        q.push_back(*m);
                    }
                }
            }
        }
        dist
    }
}

/// Every commit write in the dataset, in write order.
pub fn all_writes(ds: &Dataset) -> Vec<&CommitWrite> {
    let mut v: Vec<&CommitWrite> = Vec::new();
    v.extend(ds.initial.commits.iter());
    v.extend(ds.initial.eval.iter());
    v.extend(ds.history.iter());
    v.extend(ds.w2_1pct.iter());
    v.extend(ds.w2_10pct.iter());
    v.extend(ds.w2_branch.iter());
    for (a, b) in &ds.w2_merge {
        v.push(a);
        v.push(b);
    }
    v.extend(ds.d2.iter());
    for (_, an) in &ds.d3 {
        for chain in an {
            v.extend(chain.iter());
        }
    }
    v.extend(ds.cli_small.iter());
    v.extend(ds.cli_stress.iter());
    v.extend(ds.cli_main_pair.iter());
    v.extend(ds.crash_chain.iter());
    v
}

impl Reads for Reference {
    fn q1_paths(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<PathsResult> {
        let adj = self.adjacency(snap);
        let mut out = PathsResult::default();
        let mut on_path: HashSet<Id> = HashSet::new();
        let mut claims: Vec<Id> = Vec::new();
        fn dfs(r: &Reference, adj: &HashMap<Id, Vec<(Id, Id)>>, node: Id, k: u32, on: &mut HashSet<Id>, claims: &mut Vec<Id>, out: &mut PathsResult) {
            if !claims.is_empty() && r.is_host(node) {
                out.paths.push(claims.clone());
            }
            if claims.len() as u32 == k {
                return;
            }
            if let Some(es) = adj.get(&node) {
                for (m, c) in es {
                    if on.contains(m) {
                        continue;
                    }
                    on.insert(*m);
                    claims.push(*c);
                    dfs(r, adj, *m, k, on, claims, out);
                    claims.pop();
                    on.remove(m);
                }
            }
        }
        on_path.insert(category);
        dfs(self, &adj, category, max_hops, &mut on_path, &mut claims, &mut out);
        let used: BTreeSet<Id> = out.paths.iter().flatten().cloned().collect();
        for c in used {
            out.edges.insert(c, (self.claims[&c].status, self.locators(c)));
        }
        Ok(out)
    }

    fn q1_reach(&mut self, category: Id, max_hops: u32, snap: &[Id]) -> Result<Vec<Id>> {
        let adj = self.adjacency(snap);
        let d = Self::bfs(&adj, &[category], Some(max_hops));
        let mut v: Vec<Id> = d.into_iter().filter(|(n, d)| *d > 0 && self.is_host(*n)).map(|x| x.0).collect();
        v.sort();
        Ok(v)
    }

    fn q2_flow_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        let side = |s: &[Id]| -> BTreeSet<(i64, Status)> {
            let mut out = BTreeSet::new();
            for c in s {
                for uv in &self.manifest[c] {
                    if self.flow_uv.contains(uv) {
                        for id in &self.uv_claims[uv] {
                            let cl = &self.claims[id];
                            out.insert((cl.key, cl.status));
                        }
                    }
                }
            }
            out
        };
        let (sa, sb) = (side(a), side(b));
        let ka: HashSet<i64> = sa.iter().map(|x| x.0).collect();
        let kb: HashSet<i64> = sb.iter().map(|x| x.0).collect();
        let mut v = Vec::new();
        for (k, s) in &sa {
            if !kb.contains(k) {
                v.push(DiffRow { side: 0, key: *k, status: *s });
            }
        }
        for (k, s) in &sb {
            if !ka.contains(k) {
                v.push(DiffRow { side: 1, key: *k, status: *s });
            }
        }
        v.sort();
        Ok(v)
    }

    fn q2_edge_diff(&mut self, a: &[Id], b: &[Id]) -> Result<Vec<DiffRow>> {
        let ea = self.snap_edges(a);
        let eb = self.snap_edges(b);
        let reach = |es: &[EdgeRow]| -> HashSet<Id> {
            let mut adj: HashMap<Id, Vec<(Id, Id)>> = HashMap::new();
            for e in es {
                if e.status != Status::Retracted {
                    adj.entry(e.src).or_default().push((e.dst, e.claim_id));
                }
            }
            Self::bfs(&adj, &self.categories, None).into_keys().collect()
        };
        let (ra, rb) = (reach(&ea), reach(&eb));
        let ka: HashSet<i64> = ea.iter().map(|e| e.key).collect();
        let kb: HashSet<i64> = eb.iter().map(|e| e.key).collect();
        let mut v = BTreeSet::new();
        for e in &ea {
            if !kb.contains(&e.key) && ra.contains(&e.src) {
                v.insert(DiffRow { side: 0, key: e.key, status: e.status });
            }
        }
        for e in &eb {
            if !ka.contains(&e.key) && rb.contains(&e.src) {
                v.insert(DiffRow { side: 1, key: e.key, status: e.status });
            }
        }
        Ok(v.into_iter().collect())
    }

    fn q3_requirement(&mut self, req: Id, snap: &[Id]) -> Result<Vec<ReqClaimRow>> {
        let at = self.snap_set(snap);
        let mut out = Vec::new();
        for (cid, role) in self.req_claims.get(&req).cloned().unwrap_or_default() {
            if !at.contains(&cid) {
                continue;
            }
            let c = &self.claims[&cid];
            let mut links = Vec::new();
            for li in self.links_by_claim.get(&cid).cloned().unwrap_or_default() {
                let l = &self.links[li];
                if l.kind != "contradicts" && l.kind != "supersedes" {
                    continue;
                }
                let (dir, other) = if l.dst_claim_id == cid { (0u8, l.src_claim_id) } else { (1u8, l.dst_claim_id) };
                match &self.written {
                    Some(w) if !w.contains(&other) => continue,
                    None if other > self.claim_watermark => continue,
                    _ => {}
                }
                links.push(LinkedClaim { kind: l.kind.to_string(), dir, claim_id: other, status: self.claims[&other].status });
            }
            links.sort();
            out.push(ReqClaimRow { claim_id: cid, key: c.key, status: c.status, role, evidence: self.locators(cid), links });
        }
        out.sort();
        Ok(out)
    }

    fn q4_affected(&mut self, path: &str, snap: &[Id]) -> Result<Affected> {
        let at = self.snap_set(snap);
        let mut claims: BTreeSet<Id> = BTreeSet::new();
        for i in self.ev_by_path.get(path).cloned().unwrap_or_default() {
            let c = self.evidence[i].claim_id;
            if at.contains(&c) {
                claims.insert(c);
            }
        }
        let mut seeds: Vec<Id> = Vec::new();
        for c in &claims {
            let cl = &self.claims[c];
            seeds.push(cl.subject_id);
            if let Some(o) = cl.object_id {
                seeds.push(o);
            }
        }
        let adj = self.adjacency(snap);
        let ents: BTreeSet<Id> = Self::bfs(&adj, &seeds, Some(6)).into_keys().collect();
        let mut reqs: BTreeSet<Id> = BTreeSet::new();
        for c in &at {
            let cl = &self.claims[c];
            if ents.contains(&cl.subject_id) {
                if let Some(rs) = self.claim_reqs.get(c) {
                    reqs.extend(rs.iter().cloned());
                }
            }
        }
        Ok(Affected { claims: claims.into_iter().collect(), entities: ents.into_iter().collect(), requirements: reqs.into_iter().collect() })
    }

    fn q5_any_leak(&mut self, snap: &[Id]) -> Result<Vec<Leak>> {
        let adj = self.adjacency(snap);
        let mut out = Vec::new();
        for cat in &self.categories {
            // BFS with parent pointers
            let mut prev: HashMap<Id, (Id, Id)> = HashMap::new();
            let mut dist: HashMap<Id, u32> = HashMap::new();
            dist.insert(*cat, 0);
            let mut q = VecDeque::from([*cat]);
            while let Some(n) = q.pop_front() {
                let d = dist[&n];
                if let Some(es) = adj.get(&n) {
                    for (m, c) in es {
                        if !dist.contains_key(m) {
                            dist.insert(*m, d + 1);
                            prev.insert(*m, (n, *c));
                            q.push_back(*m);
                        }
                    }
                }
            }
            for (n, d) in &dist {
                if *d > 0 && self.is_host(*n) {
                    let mut path = Vec::new();
                    let mut x = *n;
                    while let Some((p, c)) = prev.get(&x) {
                        path.push(*c);
                        x = *p;
                    }
                    path.reverse();
                    out.push(Leak { category: *cat, host: *n, dist: *d, path });
                }
            }
        }
        out.sort_by_key(|l| (l.category, l.host));
        Ok(out)
    }

    fn q6_neighbourhood(&mut self, entity: Id, snap: &[Id]) -> Result<Vec<ClaimRow>> {
        let at = self.snap_claim_ids(snap);
        let mut und: HashMap<Id, Vec<Id>> = HashMap::new();
        for id in &at {
            let c = &self.claims[id];
            if let (Some(o), true) = (c.object_id, c.status != Status::Retracted) {
                und.entry(c.subject_id).or_default().push(o);
                und.entry(o).or_default().push(c.subject_id);
            }
        }
        let mut n: HashSet<Id> = HashSet::from([entity]);
        let mut frontier = vec![entity];
        for _ in 0..2 {
            let mut nf = Vec::new();
            for x in frontier {
                for y in und.get(&x).cloned().unwrap_or_default() {
                    if n.insert(y) {
                        nf.push(y);
                    }
                }
            }
            frontier = nf;
        }
        let mut out = Vec::new();
        for id in at {
            let c = &self.claims[&id];
            if n.contains(&c.subject_id) && c.object_id.map(|o| n.contains(&o)).unwrap_or(true) {
                out.push(ClaimRow {
                    id,
                    key: c.key,
                    subject_id: c.subject_id,
                    predicate: c.predicate.clone(),
                    object_id: c.object_id,
                    value: c.value.clone(),
                    status: c.status,
                    evidence: self.locators(id),
                });
            }
        }
        Ok(out)
    }

    fn q6_export(&mut self, snap: &[Id], sink: &mut dyn FnMut(&ExportRow)) -> Result<u64> {
        let mut n = 0;
        for id in self.snap_claim_ids(snap) {
            let c = &self.claims[&id];
            let mut evs: Vec<&Evidence> = self.ev_of_claim.get(&id).map(|v| v.iter().map(|i| &self.evidence[*i]).collect()).unwrap_or_default();
            evs.sort_by_key(|e| e.id);
            let base = ExportRow {
                claim_id: id,
                key: c.key,
                unit_version_id: c.unit_version_id.unwrap(),
                run_id: c.run_id,
                subject_id: c.subject_id,
                predicate: c.predicate.clone(),
                object_id: c.object_id,
                value: c.value.clone(),
                status: c.status,
                confidence: c.confidence,
                evidence_id: None,
                ev_kind: None,
                ev_path: None,
                ev_line_start: None,
                ev_line_end: None,
                ev_blob_id: None,
            };
            if evs.is_empty() {
                sink(&base);
                n += 1;
            }
            for e in evs {
                let mut r = base.clone();
                r.evidence_id = Some(e.id);
                r.ev_kind = Some(e.kind.to_string());
                r.ev_path = Some(e.path.clone());
                r.ev_line_start = Some(e.line_start);
                r.ev_line_end = Some(e.line_end);
                r.ev_blob_id = e.blob_id;
                sink(&r);
                n += 1;
            }
        }
        Ok(n)
    }

    fn q7_run_diff(&mut self, run1: Id, run2: Id) -> Result<Vec<RunDiffRow>> {
        let mut a: BTreeMap<i64, Status> = BTreeMap::new();
        let mut b: BTreeMap<i64, Status> = BTreeMap::new();
        for c in self.claims.values() {
            if c.run_id == run1 {
                a.insert(c.key, c.status);
            } else if c.run_id == run2 {
                b.insert(c.key, c.status);
            }
        }
        let keys: BTreeSet<i64> = a.keys().chain(b.keys()).cloned().collect();
        let mut v = Vec::new();
        for k in keys {
            let (x, y) = (a.get(&k).cloned(), b.get(&k).cloned());
            if x != y {
                v.push(RunDiffRow { key: k, status1: x, status2: y });
            }
        }
        Ok(v)
    }

    fn q8_runs(&mut self, repo: Id) -> Result<Vec<RunSummary>> {
        let mut v = Vec::new();
        for r in &self.runs {
            if r.repo_id != repo {
                continue;
            }
            let calls = self.llm.get(&r.id).cloned().unwrap_or_default();
            v.push(RunSummary {
                run_id: r.id,
                commit_id: r.commit_id,
                started_at: r.started_at,
                calls: calls.len() as i64,
                tokens_in: calls.iter().map(|c| c.tokens_in).sum(),
                tokens_out: calls.iter().map(|c| c.tokens_out).sum(),
                cost: calls.iter().map(|c| c.cost).sum(),
                ms: calls.iter().map(|c| c.ms).sum(),
            });
        }
        v.sort();
        Ok(v)
    }

    fn q8_blob(&mut self, evidence_id: Id) -> Result<Option<Vec<u8>>> {
        Ok(self.ev_by_id.get(&evidence_id).and_then(|i| self.evidence[*i].blob_id).map(|b| self.blobs[&b].bytes()))
    }
}

impl Reference {
    /// Restrict to writes applied so far: the reference holds every pool, but the runs written
    /// to a store at check time are only those up to the history (plus W2 pools later). Q8 is
    /// checked before any pool is written, so it must ignore pool runs.
    pub fn retain_runs(&mut self, keep: &HashSet<Id>) {
        self.runs.retain(|r| keep.contains(&r.id));
    }

    /// Validate a returned Q5 shortest path against the snapshot edges.
    pub fn validate_leak(&self, l: &Leak, snap_edges: &HashMap<Id, (Id, Id)>) -> bool {
        if l.path.len() as u32 != l.dist {
            return false;
        }
        let mut at = l.category;
        let mut seen = HashSet::from([at]);
        for c in &l.path {
            match snap_edges.get(c) {
                Some((s, d)) if *s == at => {
                    at = *d;
                    if !seen.insert(at) {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        at == l.host
    }

    pub fn edge_map(&self, snap: &[Id]) -> HashMap<Id, (Id, Id)> {
        self.snap_edges(snap).into_iter().filter(|e| e.status != Status::Retracted).map(|e| (e.claim_id, (e.src, e.dst))).collect()
    }

    /// Relation claims (edges) owned by the given unit versions (E3 delta-size oracle).
    pub fn uv_relation_claims(&self, uvs: &[Id]) -> usize {
        uvs.iter().flat_map(|uv| self.uv_claims.get(uv).into_iter().flatten()).filter(|c| self.claims[c].object_id.is_some()).count()
    }

    /// Claim ids of the given commits' unit versions and runs (E3 written-set bookkeeping).
    pub fn commit_claims(c: &CommitWrite) -> impl Iterator<Item = Id> + '_ {
        c.claims.iter().map(|x| x.id)
    }

    pub fn manifest_of(&self, c: Id) -> &[Id] {
        &self.manifest[&c]
    }
}
