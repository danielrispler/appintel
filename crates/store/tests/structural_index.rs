//! The structural index (model section 5) through the store's public
//! interface: written per snapshot, queried by symbol, by file, callers and
//! callees.
use appintel_model::{FunctionKey, Locator};
use appintel_store::{IndexEntry, KnowledgeStore, Manifest, Snapshot, SqliteStore};
use tempfile::tempdir;

const USERS: &str = "export async function saveUser(email) {\n  return audit(email);\n}\nfunction audit(value) {}\n";
const ROUTE: &str = "import { saveUser } from \"./users\";\nexport async function POST(req) {\n  await saveUser(req.email);\n}\nsaveUser(\"boot\");\n";

fn snapshot(revision: &str) -> Snapshot {
    Snapshot {
        repository: "shop".into(),
        revision: revision.into(),
    }
}

fn at(path: &str, source: &str, text: &str) -> Locator {
    let start = source.find(text).unwrap();
    Locator::from_source(path, source, start..start + text.len()).unwrap()
}

fn function(path: &str, symbol: &str) -> FunctionKey {
    FunctionKey {
        repo: "shop".into(),
        path: path.into(),
        symbol: symbol.into(),
    }
}

/// Two files: `users.ts` defines `saveUser`, which calls `audit`; `route.ts`
/// imports `saveUser` and calls it from `POST` and from module level.
fn entries() -> Vec<IndexEntry> {
    vec![
        IndexEntry::Definition {
            symbol: "saveUser".into(),
            kind: "function".into(),
            at: at("users.ts", USERS, "saveUser"),
        },
        IndexEntry::Definition {
            symbol: "audit".into(),
            kind: "function".into(),
            at: at("users.ts", USERS, "audit(value)"),
        },
        IndexEntry::Call {
            scope: Some("saveUser".into()),
            target: "repo:users.ts#audit".into(),
            at: at("users.ts", USERS, "audit"),
        },
        IndexEntry::Import {
            scope: None,
            target: "repo:users.ts#saveUser".into(),
            at: at("route.ts", ROUTE, "saveUser"),
        },
        IndexEntry::Definition {
            symbol: "POST".into(),
            kind: "function".into(),
            at: at("route.ts", ROUTE, "POST"),
        },
        IndexEntry::Call {
            scope: Some("POST".into()),
            target: "repo:users.ts#saveUser".into(),
            at: at("route.ts", ROUTE, "saveUser(req"),
        },
        IndexEntry::Call {
            scope: None,
            target: "repo:users.ts#saveUser".into(),
            at: at("route.ts", ROUTE, "saveUser(\"boot"),
        },
    ]
}

fn indexed() -> (tempfile::TempDir, SqliteStore) {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    store
        .write_manifest(&snapshot("a"), &Manifest::new(), None)
        .unwrap();
    store.write_index(&snapshot("a"), &entries()).unwrap();
    (dir, store)
}

#[test]
fn a_symbol_query_finds_its_definitions() {
    let (_dir, store) = indexed();
    assert_eq!(
        store.index_symbol(&snapshot("a"), "saveUser").unwrap(),
        vec![entries()[0].clone()]
    );
    assert_eq!(store.index_symbol(&snapshot("a"), "missing").unwrap(), []);
    assert_eq!(store.index_symbol(&snapshot("b"), "saveUser").unwrap(), []);
}

#[test]
fn a_file_query_lists_its_definitions_imports_and_calls() {
    let (_dir, store) = indexed();
    assert_eq!(
        store.index_file(&snapshot("a"), "route.ts").unwrap(),
        entries()[3..].to_vec()
    );
    assert_eq!(store.index_file(&snapshot("a"), "missing.ts").unwrap(), []);
}

#[test]
fn callers_are_the_calls_that_target_a_function() {
    let (_dir, store) = indexed();
    let all = entries();
    assert_eq!(
        store
            .callers(&snapshot("a"), &function("users.ts", "saveUser"))
            .unwrap(),
        vec![all[5].clone(), all[6].clone()]
    );
    assert_eq!(
        store
            .callers(&snapshot("a"), &function("route.ts", "POST"))
            .unwrap(),
        []
    );
}

#[test]
fn callees_are_the_calls_made_inside_a_function() {
    let (_dir, store) = indexed();
    let all = entries();
    assert_eq!(
        store
            .callees(&snapshot("a"), &function("users.ts", "saveUser"))
            .unwrap(),
        vec![all[2].clone()]
    );
    assert_eq!(
        store
            .callees(&snapshot("a"), &function("route.ts", "POST"))
            .unwrap(),
        vec![all[5].clone()]
    );
    // The same symbol path in another file is another function.
    assert_eq!(
        store
            .callees(&snapshot("a"), &function("other.ts", "POST"))
            .unwrap(),
        []
    );
}

#[test]
fn writing_a_snapshots_index_again_replaces_it_and_survives_reopening() {
    let (dir, mut store) = indexed();
    store.write_index(&snapshot("a"), &entries()[..2]).unwrap();
    drop(store);
    let store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    assert_eq!(
        store.index_file(&snapshot("a"), "users.ts").unwrap(),
        entries()[..2].to_vec()
    );
    assert_eq!(store.index_file(&snapshot("a"), "route.ts").unwrap(), []);
}

/// The index is kept as long as its snapshot's manifest (model section 5).
#[test]
fn an_index_needs_its_snapshots_manifest() {
    let (_dir, mut store) = indexed();
    assert!(store.write_index(&snapshot("b"), &entries()).is_err());
    assert_eq!(store.index_file(&snapshot("b"), "route.ts").unwrap(), []);
}
