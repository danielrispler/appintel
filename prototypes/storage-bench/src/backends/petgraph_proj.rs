//! In-process projection on a petgraph `StableDiGraph`. Petgraph supplies the graph structure;
//! the traversals are written here because petgraph's `all_simple_paths` works on nodes, not
//! on parallel claim edges, and has no edge filter (see NOTES.md).

use super::Timeout;
use crate::model::*;
use crate::store::Projection;
use anyhow::Result;
use petgraph::stable_graph::{EdgeIndex, NodeIndex, StableDiGraph};
use petgraph::visit::EdgeRef;
use petgraph::Direction::{Incoming, Outgoing};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

#[derive(Clone, Copy)]
struct N {
    id: Id,
    host: bool,
    cat: bool,
}
#[derive(Clone, Copy)]
struct E {
    claim: Id,
    key: i64,
    status: Status,
}

#[derive(Default)]
pub struct PetgraphProj {
    g: StableDiGraph<N, E>,
    nodes: HashMap<Id, NodeIndex>,
    edges: HashMap<Id, EdgeIndex>,
    cats: Vec<NodeIndex>,
}

impl PetgraphProj {
    pub fn new() -> Self {
        Self::default()
    }
    fn node(&mut self, id: Id) -> NodeIndex {
        if let Some(n) = self.nodes.get(&id) {
            return *n;
        }
        let n = self.g.add_node(N { id, host: false, cat: false });
        self.nodes.insert(id, n);
        n
    }
    fn add_edge(&mut self, e: &EdgeRow) {
        let a = self.node(e.src);
        let b = self.node(e.dst);
        let ix = self.g.add_edge(a, b, E { claim: e.claim_id, key: e.key, status: e.status });
        self.edges.insert(e.claim_id, ix);
    }
    fn live_out(&self, n: NodeIndex) -> impl Iterator<Item = (NodeIndex, Id)> + '_ {
        self.g.edges_directed(n, Outgoing).filter(|e| e.weight().status != Status::Retracted).map(|e| (e.target(), e.weight().claim))
    }
    fn bfs(&self, seeds: &[NodeIndex], limit: Option<u32>) -> HashMap<NodeIndex, u32> {
        let mut d: HashMap<NodeIndex, u32> = HashMap::new();
        let mut q = VecDeque::new();
        for s in seeds {
            if d.insert(*s, 0).is_none() {
                q.push_back(*s);
            }
        }
        while let Some(n) = q.pop_front() {
            let dn = d[&n];
            if limit.is_some_and(|l| dn >= l) {
                continue;
            }
            for (m, _) in self.live_out(n) {
                if let std::collections::hash_map::Entry::Vacant(v) = d.entry(m) {
                    v.insert(dn + 1);
                    q.push_back(m);
                }
            }
        }
        d
    }
}

impl PetgraphProj {
    /// The original estimate (12-byte map entries, map capacity not rounded to buckets), kept
    /// for the F12 negative control.
    pub fn legacy_est_bytes(&self) -> u64 {
        let node = std::mem::size_of::<N>() + 16;
        let edge = std::mem::size_of::<E>() + 16;
        let map = |cap: usize, kv: usize| (cap * (kv + 1)) as u64;
        (self.g.capacity().0 * node + self.g.capacity().1 * edge) as u64 + map(self.nodes.capacity(), 12) + map(self.edges.capacity(), 12) + (self.cats.capacity() * 4) as u64
    }
}

impl Projection for PetgraphProj {
    fn name(&self) -> String {
        "petgraph".into()
    }
    fn version(&self) -> String {
        "petgraph 0.8 (StableDiGraph)".into()
    }

    fn build(&mut self, nodes: &[NodeRow], edges: &[EdgeRow]) -> Result<()> {
        *self = PetgraphProj::default();
        self.g.reserve_nodes(nodes.len());
        self.g.reserve_edges(edges.len());
        self.nodes.reserve(nodes.len());
        self.edges.reserve(edges.len());
        for n in nodes {
            let ix = self.g.add_node(N { id: n.id, host: n.kind == KIND_HOST, cat: n.kind == KIND_CATEGORY });
            self.nodes.insert(n.id, ix);
            if n.kind == KIND_CATEGORY {
                self.cats.push(ix);
            }
        }
        for e in edges {
            self.add_edge(e);
        }
        Ok(())
    }

    fn apply_delta(&mut self, removed: &[Id], added: &[EdgeRow]) -> Result<()> {
        for c in removed {
            if let Some(ix) = self.edges.remove(c) {
                self.g.remove_edge(ix);
            }
        }
        for e in added {
            self.add_edge(e);
        }
        Ok(())
    }

    fn apply_delta_nodes(&mut self, removed: &[Id], added: &[EdgeRow], nodes: &[NodeRow]) -> Result<()> {
        for n in nodes {
            let (host, cat) = (n.kind == KIND_HOST, n.kind == KIND_CATEGORY);
            let ix = match self.nodes.get(&n.id) {
                Some(ix) => *ix,
                None => {
                    let ix = self.g.add_node(N { id: n.id, host, cat });
                    self.nodes.insert(n.id, ix);
                    ix
                }
            };
            let w = &mut self.g[ix];
            w.host = host;
            w.cat = cat;
            if cat && !self.cats.contains(&ix) {
                self.cats.push(ix);
            }
        }
        self.apply_delta(removed, added)
    }

    fn node_flags(&self) -> Vec<(Id, bool, bool)> {
        let mut v: Vec<(Id, bool, bool)> = self.nodes.values().map(|ix| (self.g[*ix].id, self.g[*ix].host, self.g[*ix].cat)).collect();
        v.sort();
        v
    }

    fn set_status(&mut self, claim: Id, status: Status) -> Result<()> {
        if let Some(ix) = self.edges.get(&claim) {
            if let Some(w) = self.g.edge_weight_mut(*ix) {
                w.status = status;
            }
        }
        Ok(())
    }

    fn edge_status(&self, claims: &[Id]) -> Result<HashMap<Id, Status>> {
        Ok(claims.iter().filter_map(|c| self.edges.get(c).map(|ix| (*c, self.g[*ix].status))).collect())
    }

    fn paths(&self, start: Id, max_hops: u32, deadline: Option<Instant>) -> Result<Vec<Vec<Id>>> {
        let Some(&s) = self.nodes.get(&start) else { return Ok(vec![]) };
        let mut out = Vec::new();
        let mut on: HashSet<NodeIndex> = HashSet::from([s]);
        let mut claims: Vec<Id> = Vec::new();
        // explicit stack of (node, outgoing live edges)
        let mut stack: Vec<(NodeIndex, Vec<(NodeIndex, Id)>, usize)> = vec![(s, self.live_out(s).collect(), 0)];
        let mut steps = 0u64;
        while let Some(top) = stack.last_mut() {
            steps += 1;
            if steps % 65_536 == 0 && deadline.is_some_and(|d| Instant::now() > d) {
                return Err(anyhow::Error::new(Timeout));
            }
            if claims.len() as u32 >= max_hops || top.2 >= top.1.len() {
                let (n, _, _) = stack.pop().unwrap();
                if n != s {
                    on.remove(&n);
                    claims.pop();
                }
                continue;
            }
            let (m, c) = top.1[top.2];
            top.2 += 1;
            if on.contains(&m) {
                continue;
            }
            on.insert(m);
            claims.push(c);
            if self.g[m].host {
                out.push(claims.clone());
            }
            stack.push((m, self.live_out(m).collect(), 0));
        }
        Ok(out)
    }

    fn reach(&self, start: Id, max_hops: u32) -> Result<Vec<Id>> {
        let Some(&s) = self.nodes.get(&start) else { return Ok(vec![]) };
        let d = self.bfs(&[s], Some(max_hops));
        let mut v: Vec<Id> = d.iter().filter(|(n, d)| **d > 0 && self.g[**n].host).map(|(n, _)| self.g[*n].id).collect();
        v.sort();
        Ok(v)
    }

    fn leaks(&self) -> Result<Vec<Leak>> {
        let mut out = Vec::new();
        for &c in &self.cats {
            let mut prev: HashMap<NodeIndex, (NodeIndex, Id, u32)> = HashMap::new();
            let mut q = VecDeque::from([(c, 0u32)]);
            let mut seen: HashSet<NodeIndex> = HashSet::from([c]);
            while let Some((n, d)) = q.pop_front() {
                for (m, cl) in self.live_out(n) {
                    if seen.insert(m) {
                        prev.insert(m, (n, cl, d + 1));
                        q.push_back((m, d + 1));
                    }
                }
            }
            for (&n, &(_, _, d)) in &prev {
                if self.g[n].host {
                    let mut path = Vec::with_capacity(d as usize);
                    let mut x = n;
                    while let Some(&(p, cl, _)) = prev.get(&x) {
                        path.push(cl);
                        x = p;
                    }
                    path.reverse();
                    out.push(Leak { category: self.g[c].id, host: self.g[n].id, dist: d, path });
                }
            }
        }
        out.sort_by_key(|l| (l.category, l.host));
        Ok(out)
    }

    fn downstream(&self, seeds: &[Id], max_hops: u32) -> Result<Vec<Id>> {
        let mut s: Vec<NodeIndex> = Vec::new();
        let mut out: Vec<Id> = Vec::new();
        for id in seeds {
            match self.nodes.get(id) {
                Some(ix) => s.push(*ix),
                None => out.push(*id), // a seed with no edge at this snapshot is still affected
            }
        }
        out.extend(self.bfs(&s, Some(max_hops)).keys().map(|n| self.g[*n].id));
        out.sort();
        out.dedup();
        Ok(out)
    }

    fn within(&self, entity: Id, hops: u32) -> Result<Vec<Id>> {
        let Some(&s) = self.nodes.get(&entity) else { return Ok(vec![entity]) };
        let mut d: HashMap<NodeIndex, u32> = HashMap::from([(s, 0)]);
        let mut q = VecDeque::from([s]);
        while let Some(n) = q.pop_front() {
            let dn = d[&n];
            if dn >= hops {
                continue;
            }
            let nb = self
                .g
                .edges_directed(n, Outgoing)
                .filter(|e| e.weight().status != Status::Retracted)
                .map(|e| e.target())
                .chain(self.g.edges_directed(n, Incoming).filter(|e| e.weight().status != Status::Retracted).map(|e| e.source()));
            let nb: Vec<NodeIndex> = nb.collect();
            for m in nb {
                if let std::collections::hash_map::Entry::Vacant(v) = d.entry(m) {
                    v.insert(dn + 1);
                    q.push_back(m);
                }
            }
        }
        let mut v: Vec<Id> = d.keys().map(|n| self.g[*n].id).collect();
        v.sort();
        Ok(v)
    }

    fn category_reachable_edges(&self) -> Result<Vec<EdgeRow>> {
        let r = self.bfs(&self.cats, None);
        let mut out = Vec::new();
        for n in r.keys() {
            for e in self.g.edges_directed(*n, Outgoing) {
                let w = e.weight();
                out.push(EdgeRow { claim_id: w.claim, key: w.key, src: self.g[*n].id, dst: self.g[e.target()].id, status: w.status });
            }
        }
        out.sort();
        Ok(out)
    }

    fn edges(&self) -> Result<Vec<EdgeRow>> {
        let mut v: Vec<EdgeRow> = self
            .g
            .edge_indices()
            .map(|ix| (ix, self.g.edge_endpoints(ix).unwrap()))
            .map(|(ix, (a, b))| {
                let w = self.g[ix];
                EdgeRow { claim_id: w.claim, key: w.key, src: self.g[a].id, dst: self.g[b].id, status: w.status }
            })
            .collect();
        v.sort();
        Ok(v)
    }

    fn node_count(&self) -> u64 {
        self.g.node_count() as u64
    }
    fn edge_count(&self) -> u64 {
        self.g.edge_count() as u64
    }
    fn est_bytes(&self) -> u64 {
        // StableGraph slots: Option<weight> plus two next links (nodes), or plus two next links
        // and two endpoints (edges). hashbrown maps: buckets = next power of two of capacity * 8/7,
        // each (key, value) entry padded to its alignment (an (i64, u32) entry is 16 bytes) plus
        // one control byte. E3 fix F12; checked against a counting allocator in the self-test.
        let node = std::mem::size_of::<Option<N>>() + 8;
        let edge = std::mem::size_of::<Option<E>>() + 16;
        let map = |cap: usize, entry: usize| -> u64 {
            if cap == 0 {
                return 0;
            }
            let buckets = ((cap * 8).div_ceil(7)).next_power_of_two();
            (buckets * (entry + 1)) as u64
        };
        let entry = std::mem::size_of::<(Id, NodeIndex)>();
        (self.g.capacity().0 * node + self.g.capacity().1 * edge) as u64 + map(self.nodes.capacity(), entry) + map(self.edges.capacity(), entry) + (self.cats.capacity() * std::mem::size_of::<NodeIndex>()) as u64
    }
}
