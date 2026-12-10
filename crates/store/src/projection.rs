//! In-memory petgraph projection of one snapshot's relations (decision 0001, as amended by
//! 0014 and 0015). It is never authoritative: it is built from the store and updated from it.

use super::{Snapshot, SqliteStore, StoreError, manifest::ENTRIES};
use petgraph::{
    Direction::{Incoming, Outgoing},
    stable_graph::{EdgeIndex, NodeIndex, StableDiGraph},
    visit::EdgeRef,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, btree_map, hash_map::Entry},
    sync::RwLock,
};

/// One claim occurrence: a claim inside an immutable run.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClaimRef {
    pub run_id: String,
    pub claim_no: i64,
}

/// The claims around an entity, and their endpoints with their kinds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Neighbourhood {
    /// Natural key to entity kind.
    pub entities: BTreeMap<String, String>,
    /// One per visible claim, named by its least occurrence.
    pub claims: BTreeSet<ClaimRef>,
}

/// A claim's identity across runs, as the store keeps it unique within a run. The projection
/// shows each visible claim once, by this key (model section 7).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct ClaimKey {
    subject: String,
    predicate: String,
    object: String,
    scope: String,
}

/// A visible claim between two entities, with both endpoints' kinds and every visible
/// occurrence of it.
struct Relation {
    key: ClaimKey,
    subject: (String, String),
    object: (String, String),
    occurrences: BTreeSet<ClaimRef>,
}

struct Node {
    key: String,
    kind: String,
}

/// The relations visible at one snapshot. Nodes are the endpoints of those relations; each
/// edge is one claim key, weighted by its least occurrence.
#[derive(Default)]
pub struct Projection {
    graph: StableDiGraph<Node, ClaimRef>,
    nodes: HashMap<String, NodeIndex>,
    edges: HashMap<ClaimKey, (EdgeIndex, BTreeSet<ClaimRef>)>,
    /// Each visible occurrence's claim key.
    keys: HashMap<ClaimRef, ClaimKey>,
}

impl Projection {
    /// Build from the store in one read transaction.
    pub fn build(store: &SqliteStore, snapshot: &Snapshot) -> Result<Self, StoreError> {
        let mut projection = Self::default();
        for relation in relations(store, snapshot)? {
            projection.add(relation)?;
        }
        Ok(projection)
    }

    fn node(&mut self, (key, kind): (String, String)) -> Result<NodeIndex, StoreError> {
        if let Some(&index) = self.nodes.get(&key) {
            let known = &self.graph[index].kind;
            if *known != kind {
                return Err(StoreError::InvalidData(format!(
                    "entity {key} has kinds {known} and {kind}"
                )));
            }
            return Ok(index);
        }
        let index = self.graph.add_node(Node {
            key: key.clone(),
            kind,
        });
        self.nodes.insert(key, index);
        Ok(index)
    }

    fn add(&mut self, relation: Relation) -> Result<(), StoreError> {
        let subject = self.node(relation.subject)?;
        let object = self.node(relation.object)?;
        let least = relation
            .occurrences
            .first()
            .expect("a visible claim occurs");
        let edge = self.graph.add_edge(subject, object, least.clone());
        for claim in &relation.occurrences {
            self.keys.insert(claim.clone(), relation.key.clone());
        }
        self.edges
            .insert(relation.key, (edge, relation.occurrences));
        Ok(())
    }

    /// Remove a claim's edge, and any endpoint it leaves without edges.
    fn remove(&mut self, key: &ClaimKey) {
        let Some((edge, occurrences)) = self.edges.remove(key) else {
            return;
        };
        for claim in &occurrences {
            self.keys.remove(claim);
        }
        let (subject, object) = self.graph.edge_endpoints(edge).expect("indexed edge");
        self.graph.remove_edge(edge);
        for node in [subject, object] {
            if self.graph.neighbors_undirected(node).next().is_none()
                && let Some(removed) = self.graph.remove_node(node)
            {
                self.nodes.remove(&removed.key);
            }
        }
    }

    /// Change the graph in place to hold exactly `relations`; returns the claims (by key)
    /// removed and added. A claim that stays but gains or loses occurrences counts as neither.
    fn update(&mut self, relations: Vec<Relation>) -> Result<(usize, usize), StoreError> {
        let wanted: HashSet<&ClaimKey> = relations.iter().map(|r| &r.key).collect();
        let gone: Vec<ClaimKey> = (self.edges.keys())
            .filter(|key| !wanted.contains(key))
            .cloned()
            .collect();
        for key in &gone {
            self.remove(key);
        }
        let mut added = 0;
        for relation in relations {
            match self.edges.get(&relation.key) {
                Some((_, occurrences)) if *occurrences == relation.occurrences => {}
                Some(_) => {
                    self.remove(&relation.key);
                    self.add(relation)?;
                }
                None => {
                    self.add(relation)?;
                    added += 1;
                }
            }
        }
        Ok((gone.len(), added))
    }

    /// Every visible occurrence of the claim that `claim` is an occurrence of, each with its
    /// own run's evidence; empty when that claim is not visible.
    pub fn occurrences(&self, claim: &ClaimRef) -> BTreeSet<ClaimRef> {
        (self.keys.get(claim))
            .map(|key| self.edges[key].1.clone())
            .unwrap_or_default()
    }

    /// Visible claims with an endpoint fewer than `hops` undirected steps from `entity`.
    pub fn neighbourhood(&self, entity: &str, hops: u32) -> Neighbourhood {
        let mut out = Neighbourhood::default();
        let Some(&start) = self.nodes.get(entity) else {
            return out;
        };
        if hops == 0 {
            return out;
        }
        let mut distance = HashMap::from([(start, 0)]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            let d = distance[&node];
            let incident = self
                .graph
                .edges_directed(node, Outgoing)
                .chain(self.graph.edges_directed(node, Incoming));
            for edge in incident {
                out.claims.insert(edge.weight().clone());
                for end in [edge.source(), edge.target()] {
                    let n = &self.graph[end];
                    out.entities.insert(n.key.clone(), n.kind.clone());
                    if d + 1 < hops && !distance.contains_key(&end) {
                        distance.insert(end, d + 1);
                        queue.push_back(end);
                    }
                }
            }
        }
        out
    }

    /// A shortest directed path of visible claims from one entity to another.
    pub fn path(&self, from: &str, to: &str, max_hops: u32) -> Option<Vec<ClaimRef>> {
        let (&start, &goal) = (self.nodes.get(from)?, self.nodes.get(to)?);
        // Breadth first; each reached node keeps the edge it was first reached by.
        let mut reached_by: HashMap<NodeIndex, Option<EdgeIndex>> = HashMap::from([(start, None)]);
        let mut frontier = vec![start];
        for _ in 0..max_hops {
            if reached_by.contains_key(&goal) {
                break;
            }
            let mut next = Vec::new();
            for node in frontier {
                for edge in self.graph.edges_directed(node, Outgoing) {
                    if let Entry::Vacant(slot) = reached_by.entry(edge.target()) {
                        slot.insert(Some(edge.id()));
                        next.push(edge.target());
                    }
                }
            }
            frontier = next;
        }
        let mut path = Vec::new();
        let mut at = goal;
        while let Some(edge) = *reached_by.get(&at)? {
            path.push(self.graph[edge].clone());
            at = self.graph.edge_endpoints(edge)?.0;
        }
        path.reverse();
        Some(path)
    }
}

/// The projection served for one named ref of one repository, shared between threads.
#[derive(Default)]
pub struct ServedProjection {
    served: RwLock<Option<Served>>,
    /// Run by `read` after the head is checked and before it is read (fix 3's test).
    #[cfg(test)]
    after_check: std::sync::Mutex<Option<Box<dyn Fn() + Send>>>,
}

struct Served {
    ref_name: String,
    head: Snapshot,
    graph: Projection,
}

/// What a ref update did to the served projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    /// The update was for a ref this projection does not serve.
    Ignored,
    /// Claims removed from and added to the graph, which was not rebuilt.
    Advanced { removed: usize, added: usize },
}

impl ServedProjection {
    /// Build `head` in full and serve it as `ref_name`. This is also the rebuild path.
    pub fn serve(
        &self,
        store: &SqliteStore,
        ref_name: &str,
        head: &Snapshot,
    ) -> Result<(), StoreError> {
        let graph = Projection::build(store, head)?;
        *self.served.write().expect("projection lock") = Some(Served {
            ref_name: ref_name.into(),
            head: head.clone(),
            graph,
        });
        Ok(())
    }

    /// Report that `ref_name` now points at `head`, or that runs were recorded at its head.
    /// Only the served ref moves the projection, from its served head to `head` by the
    /// difference between the two, so a merge is applied in place like any other commit.
    pub fn ref_updated(
        &self,
        store: &SqliteStore,
        ref_name: &str,
        head: &Snapshot,
    ) -> Result<Update, StoreError> {
        let serves = |served: &Option<Served>| {
            served
                .as_ref()
                .is_some_and(|s| s.ref_name == ref_name && s.head.repository == head.repository)
        };
        if !serves(&self.served.read().expect("projection lock")) {
            return Ok(Update::Ignored);
        }
        // Read outside the lock so that readers continue meanwhile.
        let relations = relations(store, head)?;
        let mut guard = self.served.write().expect("projection lock");
        if !serves(&guard) {
            return Ok(Update::Ignored);
        }
        let served = guard.as_mut().expect("checked above");
        match served.graph.update(relations) {
            Ok((removed, added)) => {
                served.head = head.clone();
                Ok(Update::Advanced { removed, added })
            }
            Err(error) => {
                // A partly applied update matches no head: stop serving.
                *guard = None;
                Err(error)
            }
        }
    }

    /// Run `f` on the projection at `at`, or at the served head when `at` is `None`. The head
    /// is chosen, checked and read under one read guard, so no update lands in between.
    /// Returns the head answered for, or `None` when `at` is not served; build a
    /// [`Projection`] for other snapshots.
    pub fn read<T>(
        &self,
        at: Option<&Snapshot>,
        f: impl FnOnce(&Projection) -> T,
    ) -> Option<(Snapshot, T)> {
        let guard = self.served.read().expect("projection lock");
        let served = guard.as_ref()?;
        if at.is_some_and(|at| *at != served.head) {
            return None;
        }
        #[cfg(test)]
        if let Some(hook) = &*self.after_check.lock().unwrap() {
            hook();
        }
        Some((served.head.clone(), f(&served.graph)))
    }
}

/// Entity-to-entity claims visible at `snapshot`, read in one transaction. A claim is visible
/// when every member of its dependency set is in the snapshot's basis (model section 6): each
/// unit version it rests on is in the snapshot's manifest, and each input version it rests on
/// was recorded for the snapshot's basis. Claims from every run count: there is no latest-run
/// rule, and a later run that omits a claim does not hide it (model section 7). Withdrawn and
/// literal-valued claims are not relations.
fn relations(store: &SqliteStore, snapshot: &Snapshot) -> Result<Vec<Relation>, StoreError> {
    let tx = store.connection.unchecked_transaction()?;
    let args = [&snapshot.repository, &snapshot.revision];
    let found = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM manifest WHERE repository = $1 AND snapshot = $2)",
        args,
        |r| r.get::<_, bool>(0),
    )?;
    if !found {
        return Err(StoreError::InvalidData(format!(
            "no manifest for {}@{}",
            snapshot.repository, snapshot.revision
        )));
    }
    let relations = tx
        .prepare_cached(&format!(
            "{ENTRIES}
            SELECT c.run_id, c.claim_no, c.subject, s.kind, c.object_key, o.kind,
                   c.predicate, c.scope
            FROM claim c
            JOIN entity s ON s.run_id = c.run_id AND s.natural_key = c.subject
            JOIN entity o ON o.run_id = c.run_id AND o.natural_key = c.object_key
            WHERE c.standing <> 'withdrawn' AND NOT EXISTS (
                SELECT 1 FROM claim_unit u
                WHERE u.run_id = c.run_id AND u.claim_no = c.claim_no AND NOT EXISTS (
                    SELECT 1 FROM entries e WHERE u.repository = $1
                    AND e.unit_path = u.unit_path AND e.content_hash = u.content_hash))
            AND NOT EXISTS (
                SELECT 1 FROM claim_input i
                WHERE i.run_id = c.run_id AND i.claim_no = c.claim_no AND NOT EXISTS (
                    SELECT 1 FROM basis_input b WHERE b.repository = $1 AND b.snapshot = $2
                    AND b.kind = i.kind AND b.input_key = i.input_key
                    AND b.input_version = i.input_version))"
        ))?
        .query_map(args, |r| {
            Ok(Relation {
                key: ClaimKey {
                    subject: r.get(2)?,
                    predicate: r.get(6)?,
                    object: r.get(4)?,
                    scope: r.get(7)?,
                },
                subject: (r.get(2)?, r.get(3)?),
                object: (r.get(4)?, r.get(5)?),
                occurrences: BTreeSet::from([ClaimRef {
                    run_id: r.get(0)?,
                    claim_no: r.get(1)?,
                }]),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    tx.commit()?;
    // One relation per claim key, with every occurrence (model section 7).
    let mut claims: BTreeMap<ClaimKey, Relation> = BTreeMap::new();
    for relation in relations {
        match claims.entry(relation.key.clone()) {
            btree_map::Entry::Vacant(slot) => {
                slot.insert(relation);
            }
            btree_map::Entry::Occupied(mut slot) => {
                let known = slot.get_mut();
                if (&known.subject, &known.object) != (&relation.subject, &relation.object) {
                    return Err(StoreError::InvalidData(format!(
                        "claim {:?} has endpoints of different kinds in different runs",
                        relation.key
                    )));
                }
                known.occurrences.extend(relation.occurrences);
            }
        }
    }
    Ok(claims.into_values().collect())
}

#[cfg(test)]
mod tests;
