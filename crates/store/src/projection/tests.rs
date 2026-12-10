use super::*;
use crate::{
    Claim, ClaimTarget, Evidence, InputVersion, KnowledgeStore, Manifest, Run, UnitVersion,
};
use appintel_model::{Locator, Origin};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const REPO: &str = "shop";

fn snap(revision: &str) -> Snapshot {
    Snapshot {
        repository: REPO.into(),
        revision: revision.into(),
    }
}

fn claim_ref(run_id: &str, claim_no: i64) -> ClaimRef {
    ClaimRef {
        run_id: run_id.into(),
        claim_no,
    }
}

fn kind(key: &str) -> &'static str {
    match key.split(':').next() {
        Some("fn") => "function",
        Some("host") => "external_host",
        Some("field") => "data_field",
        other => panic!("no kind for {other:?}"),
    }
}

/// `subject predicate object`, resting on the given (path, hash) unit versions.
fn relation(subject: &str, predicate: &str, object: &str, units: &[(&str, &str)]) -> Claim {
    Claim {
        subject: subject.into(),
        predicate: predicate.into(),
        target: ClaimTarget::Entity(object.into()),
        scope: format!("code:{REPO}"),
        standing: "supported".into(),
        confidence: "high".into(),
        units: units
            .iter()
            .map(|(path, hash)| UnitVersion {
                repository: REPO.into(),
                path: path.to_string(),
                content_hash: hash.to_string(),
            })
            .collect(),
        inputs: Default::default(),
        evidence: Vec::new(),
        verification: Vec::new(),
    }
}

fn run(id: &str, revision: &str, mut claims: Vec<Claim>) -> Run {
    let mut entities = BTreeMap::new();
    for claim in &mut claims {
        claim.evidence = vec![Evidence {
            origin: Origin::StaticObservation,
            role: "supports".into(),
            source: snap(revision),
            locator: Locator::from_source("a.ts", "call()", 0..6).unwrap().into(),
        }];
        entities.insert(claim.subject.clone(), kind(&claim.subject).to_string());
        if let ClaimTarget::Entity(object) = &claim.target {
            entities.insert(object.clone(), kind(object).to_string());
        }
    }
    Run {
        id: id.into(),
        snapshot: snap(revision),
        started_at: "2026-12-10T12:00:00Z".into(),
        analyser_fingerprint: "test".into(),
        entities,
        claims,
        coverage: Default::default(),
        questions: Default::default(),
    }
}

fn manifest(entries: &[(&str, &str)]) -> Manifest {
    entries
        .iter()
        .map(|(path, hash)| (path.to_string(), hash.to_string()))
        .collect()
}

struct Fixture {
    _dir: TempDir,
    folder: PathBuf,
    store: SqliteStore,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let store = SqliteStore::open(&folder).unwrap();
        Self {
            _dir: dir,
            folder,
            store,
        }
    }

    fn write(&mut self, revision: &str, entries: &[(&str, &str)], base: Option<&str>) {
        self.store
            .write_manifest(&snap(revision), &manifest(entries), base)
            .unwrap();
    }

    fn record(&mut self, run: Run) {
        self.store.record_run(&run).unwrap();
    }

    fn reference(&self, revision: &str) -> Reference {
        Reference::at(&self.folder, &self.store, &snap(revision))
    }
}

const A: &[(&str, &str)] = &[
    ("a.ts", "a1"),
    ("b.ts", "b1"),
    ("c.ts", "c1"),
    ("d.ts", "d1"),
];
/// Feature commit on `a`: edits b.ts and adds e.ts.
const F: &[(&str, &str)] = &[
    ("a.ts", "a1"),
    ("b.ts", "b2"),
    ("c.ts", "c1"),
    ("d.ts", "d1"),
    ("e.ts", "e1"),
];
/// Merge of `f` into main at `a`, which also deletes d.ts.
const M: &[(&str, &str)] = &[
    ("a.ts", "a1"),
    ("b.ts", "b2"),
    ("c.ts", "c1"),
    ("e.ts", "e1"),
];

/// r1 at `a`. Claim numbers are positions in this list.
fn r1() -> Run {
    let mut withdrawn = relation("fn:b", "calls", "host:x", &[("b.ts", "b1")]);
    withdrawn.standing = "withdrawn".into();
    let mut literal = relation("fn:a", "named", "fn:a", &[("a.ts", "a1")]);
    literal.target = ClaimTarget::Value("literal".into());
    // Also rests on an input recorded for the bases of `a` and `f` only.
    let mut resolved = relation("fn:a", "imports", "fn:b", &[("a.ts", "a1")]);
    resolved.inputs.insert(RESOLVED.clone());
    run(
        "r1",
        "a",
        vec![
            relation("fn:a", "calls", "fn:b", &[("a.ts", "a1")]),
            relation("fn:b", "calls", "fn:c", &[("b.ts", "b1")]),
            relation("fn:c", "calls", "host:x", &[("c.ts", "c1")]),
            relation("fn:a", "calls", "fn:c", &[("a.ts", "a1")]),
            relation("fn:c", "calls", "fn:a", &[("c.ts", "c1")]),
            relation("fn:d", "reads", "field:email", &[("d.ts", "d1")]),
            relation(
                "field:email",
                "sent_to",
                "host:x",
                &[("d.ts", "d1"), ("c.ts", "c1")],
            ),
            withdrawn,
            resolved,
            literal,
            // Visible only where e.ts is at e1.
            relation("fn:d", "calls", "fn:a", &[("e.ts", "e1")]),
        ],
    )
}

/// r2 at `f`: a new host appears behind the edited b.ts.
fn r2() -> Run {
    run(
        "r2",
        "f",
        vec![
            relation("fn:b", "calls", "host:y", &[("b.ts", "b2")]),
            relation("fn:b", "calls", "fn:c", &[("b.ts", "b2")]),
        ],
    )
}

/// r3 at `m`: one claim on an unchanged unit, one on the merged-in unit, and r1#2 again.
fn r3() -> Run {
    run(
        "r3",
        "m",
        vec![
            relation("fn:c", "calls", "host:z", &[("c.ts", "c1")]),
            relation("fn:e", "calls", "fn:b", &[("e.ts", "e1")]),
            relation("fn:c", "calls", "host:x", &[("c.ts", "c1")]),
        ],
    )
}

static RESOLVED: std::sync::LazyLock<InputVersion> = std::sync::LazyLock::new(|| InputVersion {
    kind: "resolver_inputs".into(),
    key: REPO.into(),
    version: "r-a".into(),
});

/// The manifests of `a`, `f` and `m`, written first because r1 already rests on e.ts at e1,
/// and the bases that hold `RESOLVED`.
fn manifests() -> Fixture {
    let mut fx = Fixture::new();
    fx.write("a", A, None);
    fx.write("f", F, Some("a"));
    fx.write("m", M, Some("a"));
    for revision in ["a", "f"] {
        fx.store
            .record_basis_inputs(&snap(revision), &BTreeSet::from([RESOLVED.clone()]))
            .unwrap();
    }
    fx
}

/// Every manifest and run of the fixture recorded.
fn full_fixture() -> Fixture {
    let mut fx = manifests();
    fx.record(r1());
    fx.record(r2());
    fx.record(r3());
    fx
}

const ENTITIES: &[&str] = &[
    "fn:a",
    "fn:b",
    "fn:c",
    "fn:d",
    "fn:e",
    "host:x",
    "host:y",
    "host:z",
    "field:email",
    "fn:missing",
];

/// Graph answers computed in SQL from the store's tables, independently of the projection's
/// own visibility query: the manifest comes through `KnowledgeStore::manifest`.
struct Reference {
    db: Connection,
}

impl Reference {
    fn at(folder: &Path, store: &SqliteStore, snapshot: &Snapshot) -> Self {
        let db = Connection::open(folder.join("knowledge.sqlite3")).unwrap();
        db.execute_batch(
            "CREATE TEMP TABLE manifest_ref (unit_path TEXT, content_hash TEXT);
             CREATE TEMP TABLE ref_edges (run_id TEXT, claim_no INTEGER, subject TEXT,
                 subject_kind TEXT, object TEXT, object_kind TEXT, predicate TEXT, scope TEXT);",
        )
        .unwrap();
        for (path, hash) in store.manifest(snapshot).unwrap().unwrap() {
            db.execute("INSERT INTO manifest_ref VALUES (?1, ?2)", [path, hash])
                .unwrap();
        }
        db.execute(
            "INSERT INTO ref_edges
             SELECT c.run_id, c.claim_no, c.subject, s.kind, c.object_key, o.kind,
                    c.predicate, c.scope
             FROM claim c
             JOIN entity s ON s.run_id = c.run_id AND s.natural_key = c.subject
             JOIN entity o ON o.run_id = c.run_id AND o.natural_key = c.object_key
             WHERE c.standing <> 'withdrawn'
               AND (SELECT COUNT(*) FROM claim_unit u
                    WHERE u.run_id = c.run_id AND u.claim_no = c.claim_no)
                 = (SELECT COUNT(*) FROM claim_unit u JOIN manifest_ref m
                      ON m.unit_path = u.unit_path AND m.content_hash = u.content_hash
                    WHERE u.run_id = c.run_id AND u.claim_no = c.claim_no
                      AND u.repository = ?1)
               AND (SELECT COUNT(*) FROM claim_input i
                    WHERE i.run_id = c.run_id AND i.claim_no = c.claim_no)
                 = (SELECT COUNT(*) FROM claim_input i JOIN basis_input b
                      ON b.kind = i.kind AND b.input_key = i.input_key
                     AND b.input_version = i.input_version
                    WHERE i.run_id = c.run_id AND i.claim_no = c.claim_no
                      AND b.repository = ?1 AND b.snapshot = ?2)",
            [&snapshot.repository, &snapshot.revision],
        )
        .unwrap();
        // One edge per claim key, kept as its least occurrence.
        db.execute(
            "DELETE FROM ref_edges WHERE EXISTS (
                 SELECT 1 FROM ref_edges e
                 WHERE (e.subject, e.predicate, e.object, e.scope)
                     = (ref_edges.subject, ref_edges.predicate, ref_edges.object, ref_edges.scope)
                   AND (e.run_id, e.claim_no) < (ref_edges.run_id, ref_edges.claim_no))",
            [],
        )
        .unwrap();
        Self { db }
    }

    fn neighbourhood(&self, entity: &str, hops: u32) -> Neighbourhood {
        let mut out = Neighbourhood::default();
        let mut query = self
            .db
            .prepare(
                "WITH RECURSIVE undirected(a, b) AS (
                     SELECT subject, object FROM ref_edges
                     UNION ALL SELECT object, subject FROM ref_edges
                 ), near(node, d) AS (
                     SELECT ?1, 0 WHERE ?2 > 0
                     UNION
                     SELECT u.b, near.d + 1 FROM near JOIN undirected u ON u.a = near.node
                     WHERE near.d + 1 < ?2
                 )
                 SELECT run_id, claim_no, subject, subject_kind, object, object_kind
                 FROM ref_edges
                 WHERE subject IN (SELECT node FROM near) OR object IN (SELECT node FROM near)",
            )
            .unwrap();
        let mut rows = query.query(params![entity, hops]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            out.claims.insert(claim_ref(
                &r.get::<_, String>(0).unwrap(),
                r.get(1).unwrap(),
            ));
            out.entities.insert(r.get(2).unwrap(), r.get(3).unwrap());
            out.entities.insert(r.get(4).unwrap(), r.get(5).unwrap());
        }
        out
    }
}

#[test]
fn neighbourhood_matches_the_sql_reference_at_every_snapshot() {
    let fx = full_fixture();
    for revision in ["a", "f", "m"] {
        let projection = Projection::build(&fx.store, &snap(revision)).unwrap();
        let reference = fx.reference(revision);
        for entity in ENTITIES {
            for hops in 0..=3 {
                assert_eq!(
                    projection.neighbourhood(entity, hops),
                    reference.neighbourhood(entity, hops),
                    "{entity} within {hops} at {revision}"
                );
            }
        }
    }
    // Hand-checked: fn:d -> fn:a rests on e.ts, which `a` lacks and `f` has.
    let at = |revision| Projection::build(&fx.store, &snap(revision)).unwrap();
    let data_field = ("field:email".to_string(), "data_field".to_string());
    assert_eq!(
        at("a").neighbourhood("fn:d", 1),
        Neighbourhood {
            entities: BTreeMap::from([("fn:d".into(), "function".into()), data_field.clone()]),
            claims: BTreeSet::from([claim_ref("r1", 5)]),
        }
    );
    assert_eq!(
        at("f").neighbourhood("fn:d", 1).claims,
        BTreeSet::from([claim_ref("r1", 5), claim_ref("r1", 10)])
    );
}

impl Reference {
    /// Shortest directed distance within `max_hops`.
    fn distance(&self, from: &str, to: &str, max_hops: u32) -> Option<u32> {
        self.db
            .query_row(
                "WITH RECURSIVE reach(node, d) AS (
                     SELECT ?1, 0
                     UNION
                     SELECT e.object, r.d + 1 FROM reach r JOIN ref_edges e ON e.subject = r.node
                     WHERE r.d < ?3
                 )
                 SELECT MIN(d) FROM reach WHERE node = ?2",
                params![from, to, max_hops],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// (subject, object) of a visible claim.
    fn endpoints(&self, claim: &ClaimRef) -> Option<(String, String)> {
        self.db
            .query_row(
                "SELECT subject, object FROM ref_edges WHERE run_id = ?1 AND claim_no = ?2",
                params![claim.run_id, claim.claim_no],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap()
    }

    /// A path is correct when it is a chain of visible claims from `from` to `to` whose
    /// length is the shortest distance, and absent exactly when there is no such distance.
    fn check_path(&self, from: &str, to: &str, max_hops: u32, path: Option<Vec<ClaimRef>>) {
        let context = format!("{from} -> {to} within {max_hops}: {path:?}");
        let distance = self.distance(from, to, max_hops);
        let Some(path) = path else {
            assert_eq!(distance, None, "{context}");
            return;
        };
        assert_eq!(Some(path.len() as u32), distance, "{context}");
        let mut at = from.to_string();
        for claim in &path {
            let (subject, object) = self.endpoints(claim).expect(&context);
            assert_eq!(subject, at, "{context}");
            at = object;
        }
        assert_eq!(at, to, "{context}");
    }
}

#[test]
fn path_between_entities_matches_the_sql_reference_at_every_snapshot() {
    let fx = full_fixture();
    for revision in ["a", "f", "m"] {
        let projection = Projection::build(&fx.store, &snap(revision)).unwrap();
        let reference = fx.reference(revision);
        for from in ENTITIES {
            for to in ENTITIES.iter().filter(|to| *to != from) {
                for max_hops in [1, 2, 4] {
                    reference.check_path(from, to, max_hops, projection.path(from, to, max_hops));
                }
            }
        }
    }
    // Hand-checked: the only two-step route from fn:a to host:x at `a`.
    let at_a = Projection::build(&fx.store, &snap("a")).unwrap();
    assert_eq!(
        at_a.path("fn:a", "host:x", 4),
        Some(vec![claim_ref("r1", 3), claim_ref("r1", 2)])
    );
    assert_eq!(at_a.path("fn:a", "host:x", 1), None);
    assert_eq!(at_a.path("fn:a", "host:y", 4), None);
}

// ---- The served projection and decision 0001's four fixes ----
//
// Each fix's test runs its scenario on the fixed code and, as the negative control from the
// E3 self-test (`prototypes/storage-bench/src/e3/selftest.rs`), on the original behaviour,
// which is re-implemented below through the module's internals. The control must fail for
// the named reason.

/// The edges (claim, subject, object) and node kinds, for rebuild-equality checks.
type Canonical = (
    BTreeSet<(ClaimRef, String, String)>,
    BTreeMap<String, String>,
);

fn canonical(p: &Projection) -> Canonical {
    let edges = p
        .graph
        .edge_indices()
        .map(|e| {
            let (s, o) = p.graph.edge_endpoints(e).unwrap();
            (
                p.graph[e].clone(),
                p.graph[s].key.clone(),
                p.graph[o].key.clone(),
            )
        })
        .collect();
    let nodes = p
        .graph
        .node_indices()
        .map(|n| (p.graph[n].key.clone(), p.graph[n].kind.clone()))
        .collect();
    (edges, nodes)
}

/// The served head, and whether the served graph equals a fresh build at `expected`, the head
/// this test tracked itself.
fn served_state(served: &ServedProjection, store: &SqliteStore, expected: &str) -> (String, bool) {
    let fresh = canonical(&Projection::build(store, &snap(expected)).unwrap());
    let (head, graph) = served.read(None, canonical).unwrap();
    (head.revision, graph == fresh)
}

type Notify = fn(&ServedProjection, &SqliteStore, &str, &Snapshot) -> Result<Update, StoreError>;

fn fixed(
    served: &ServedProjection,
    store: &SqliteStore,
    ref_name: &str,
    head: &Snapshot,
) -> Result<Update, StoreError> {
    served.ref_updated(store, ref_name, head)
}

/// The original update rule: advance on any snapshot whose first parent is the served head,
/// whatever ref it was recorded for.
fn any_child(
    served: &ServedProjection,
    store: &SqliteStore,
    _ref: &str,
    head: &Snapshot,
) -> Result<Update, StoreError> {
    let base: Option<String> = store
        .connection
        .query_row(
            "SELECT base_snapshot FROM manifest WHERE repository = $1 AND snapshot = $2",
            [&head.repository, &head.revision],
            |r| r.get(0),
        )
        .unwrap();
    let served_ref = {
        let guard = served.served.read().unwrap();
        let s = guard.as_ref().unwrap();
        (Some(&s.head.revision) == base.as_ref()).then(|| s.ref_name.clone())
    };
    match served_ref {
        Some(served_ref) => served.ref_updated(store, &served_ref, head),
        None => Ok(Update::Ignored),
    }
}

/// `main` served at `a`; a feature commit `f` on `a` is recorded for ref `feature`.
fn feature_commit(notify: Notify) -> (String, bool) {
    let mut fx = manifests();
    fx.record(r1());
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    fx.record(r2());
    notify(&served, &fx.store, "feature", &snap("f")).unwrap();
    served_state(&served, &fx.store, "a")
}

/// `main` served at `m`; a merge `g` on `m` is recorded for ref `release`.
fn off_branch_merge(notify: Notify) -> (String, bool) {
    let mut fx = full_fixture();
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("m")).unwrap();
    fx.write("g", &[("a.ts", "a2")], Some("m"));
    notify(&served, &fx.store, "release", &snap("g")).unwrap();
    served_state(&served, &fx.store, "m")
}

/// Fix 1, tie the projection to a branch (E3 F1).
#[test]
fn f1_commits_on_other_refs_leave_the_served_head() {
    assert_eq!(feature_commit(fixed), ("a".into(), true));
    assert_eq!(off_branch_merge(fixed), ("m".into(), true));
    // Negative control: the feature commit and the off-branch merge take over.
    assert_eq!(feature_commit(any_child).0, "f");
    assert_eq!(off_branch_merge(any_child).0, "g");
}

/// `main` served at `a` with r1; a feature commit `f`, then its merge `m` into main.
fn merge(notify: Notify) -> (Update, (String, bool)) {
    let mut fx = manifests();
    fx.record(r1());
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    fx.record(r2());
    notify(&served, &fx.store, "feature", &snap("f")).unwrap();
    fx.record(r3());
    let update = notify(&served, &fx.store, "main", &snap("m")).unwrap();
    (update, served_state(&served, &fx.store, "m"))
}

/// Fix 2, update merges incrementally (E3 F2).
#[test]
fn f2_a_merge_advances_the_served_head_in_place() {
    // Hand-checked against the fixture, counting claim keys. Removed: r1#5..6 (d.ts deleted)
    // and r1#8 (`m`'s basis lacks its input). Added: r1#10 (e.ts arrives), r2#0 (b.ts at b2)
    // and both r3 claims. `fn:b calls fn:c` stays, its occurrence moving from r1#1 to r2#1.
    assert_eq!(
        merge(fixed),
        (
            Update::Advanced {
                removed: 3,
                added: 4
            },
            ("m".into(), true)
        )
    );
    // Negative control: the feature commit took over, so the merge is missed.
    let (update, (head, _)) = merge(any_child);
    assert_eq!((update, head.as_str()), (Update::Ignored, "f"));
    assert_eq!(fast_forward(fixed), ("h".into(), true));
    // Negative control: `h`'s first parent is `f`, not the served head, so main goes stale.
    assert_eq!(fast_forward(any_child).0, "a");
}

/// `main` served at `a` fast-forwards over `f` to `h`, which edits c.ts.
fn fast_forward(notify: Notify) -> (String, bool) {
    let mut fx = manifests();
    fx.record(r1());
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    fx.record(r2());
    let mut h = F.to_vec();
    h[2] = ("c.ts", "c2");
    fx.write("h", &h, Some("f"));
    notify(&served, &fx.store, "main", &snap("h")).unwrap();
    served_state(&served, &fx.store, "h")
}

/// Not one of the four fixes: a run recorded at the served head reaches the projection
/// through the same incremental path, because the update compares claims, not manifests.
#[test]
fn a_run_recorded_at_the_served_head_is_added_in_place() {
    let mut fx = manifests();
    fx.record(r1());
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    fx.record(r3()); // r3#0 rests on c.ts at c1, which `a` has.
    let update = served.ref_updated(&fx.store, "main", &snap("a")).unwrap();
    assert_eq!(
        update,
        Update::Advanced {
            removed: 0,
            added: 1
        }
    );
    assert_eq!(served_state(&served, &fx.store, "a"), ("a".into(), true));
}

/// The original delta path: added claims' endpoints arrive without their entity rows, so
/// nodes new to the graph get no kind.
fn without_new_kinds(
    served: &ServedProjection,
    store: &SqliteStore,
    _ref: &str,
    head: &Snapshot,
) -> Result<Update, StoreError> {
    let mut relations = relations(store, head)?;
    let mut guard = served.served.write().unwrap();
    let s = guard.as_mut().unwrap();
    for relation in &mut relations {
        for (key, kind) in [&mut relation.subject, &mut relation.object] {
            if !s.graph.nodes.contains_key(key) {
                kind.clear();
            }
        }
    }
    let (removed, added) = s.graph.update(relations)?;
    s.head = head.clone();
    Ok(Update::Advanced { removed, added })
}

/// `main` served at `a`; it moves to `f`, whose r2 claim reaches the new entity host:y.
fn new_entity(notify: Notify) -> (Option<String>, (String, bool)) {
    let mut fx = manifests();
    fx.record(r1());
    let served = ServedProjection::default();
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    fx.record(r2());
    notify(&served, &fx.store, "main", &snap("f")).unwrap();
    let (_, kind) = served
        .read(None, |p| {
            p.neighbourhood("fn:b", 1).entities.get("host:y").cloned()
        })
        .unwrap();
    (kind, served_state(&served, &fx.store, "f"))
}

/// Fix 4, set node attributes on delta adds (E3 F4; host and category flags there, the
/// entity kind here).
#[test]
fn f4_entities_added_by_an_update_carry_their_kind() {
    assert_eq!(
        new_entity(fixed),
        (Some("external_host".into()), ("f".into(), true))
    );
    // Negative control: host:y has no kind, so the graph differs from a fresh build.
    assert_eq!(
        new_entity(without_new_kinds),
        (Some(String::new()), ("f".into(), false))
    );
}

/// The original read: the head is chosen and checked under one lock acquisition and read
/// under another, with the test hook run in the gap.
fn split_read<T>(
    served: &ServedProjection,
    at: Option<&Snapshot>,
    f: impl FnOnce(&Projection) -> T,
) -> Option<(Snapshot, T)> {
    let head = {
        let guard = served.served.read().unwrap();
        let s = guard.as_ref()?;
        if at.is_some_and(|at| *at != s.head) {
            return None;
        }
        s.head.clone()
    };
    if let Some(hook) = &*served.after_check.lock().unwrap() {
        hook();
    }
    let guard = served.served.read().unwrap();
    Some((head, f(&guard.as_ref()?.graph)))
}

/// Serve `main` at `a`, then call `read` with the after-check hook set to move `main` to `m`
/// on another thread and wait up to a second for the move to finish.
fn race<T>(
    fx: &Fixture,
    read: impl FnOnce(&ServedProjection) -> Option<(Snapshot, T)>,
) -> Option<(Snapshot, T)> {
    let served = std::sync::Arc::new(ServedProjection::default());
    served.serve(&fx.store, "main", &snap("a")).unwrap();
    let (go, go_rx) = std::sync::mpsc::channel::<()>();
    let (done_tx, done) = std::sync::mpsc::channel::<()>();
    let mover = {
        let served = served.clone();
        let folder = fx.folder.clone();
        std::thread::spawn(move || {
            let store = SqliteStore::open(&folder).unwrap();
            if go_rx.recv().is_ok() {
                served.ref_updated(&store, "main", &snap("m")).unwrap();
                let _ = done_tx.send(()); // The hook may have timed out.
            }
        })
    };
    *served.after_check.lock().unwrap() = Some(Box::new(move || {
        go.send(()).unwrap();
        let _ = done.recv_timeout(std::time::Duration::from_secs(1));
    }));
    let answer = read(&served);
    *served.after_check.lock().unwrap() = None;
    mover.join().unwrap();
    assert_eq!(
        served.read(None, |_| ()).unwrap().0,
        snap("m"),
        "the move ran"
    );
    answer
}

/// Fix 3, check freshness under the read lock (E3 F3), with the latest head chosen under the
/// same guard. A ref move is forced between the check and the read.
#[test]
fn f3_the_head_is_chosen_checked_and_read_under_one_guard() {
    let fx = full_fixture();
    let query = |p: &Projection| (p.neighbourhood("fn:d", 1), p.path("fn:e", "host:x", 4));
    let at_a = query(&Projection::build(&fx.store, &snap("a")).unwrap());
    let at_m = query(&Projection::build(&fx.store, &snap("m")).unwrap());
    assert_ne!(
        at_a.0, at_m.0,
        "the neighbourhood input tells the heads apart"
    );
    assert_ne!(at_a.1, at_m.1, "the path input tells the heads apart");
    let a = snap("a");
    for at in [Some(&a), None] {
        let fixed = race(&fx, |served| served.read(at, query));
        assert_eq!(fixed, Some((a.clone(), at_a.clone())), "fixed, at {at:?}");
        // Negative control: the answer at `m`, labelled as the answer at `a`.
        let original = race(&fx, |served| split_read(served, at, query));
        assert_eq!(
            original,
            Some((a.clone(), at_m.clone())),
            "original, at {at:?}"
        );
    }
}
