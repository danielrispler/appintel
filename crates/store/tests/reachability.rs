//! Transitive reachability over resolved call edges (#152), through the
//! store's public interface.
use appintel_model::{FunctionKey, Locator};
use appintel_store::{IndexEntry, IndexOf, KnowledgeStore, Manifest, Snapshot, SqliteStore};
use tempfile::tempdir;

const SOURCE: &str = "a();\nb();\nc();\nd();\nx();\n";

fn snapshot() -> Snapshot {
    Snapshot {
        repository: "shop".into(),
        revision: "a".into(),
    }
}

fn index(snapshot: &Snapshot) -> IndexOf<'_> {
    IndexOf {
        snapshot,
        input_set: "x",
    }
}

fn function(symbol: &str) -> FunctionKey {
    FunctionKey {
        repo: "shop".into(),
        path: "app.ts".into(),
        symbol: symbol.into(),
    }
}

fn call(scope: &str, target: &str, text: &str) -> IndexEntry {
    let start = SOURCE.find(text).unwrap();
    IndexEntry::Call {
        scope: Some(scope.into()),
        target: target.into(),
        at: Locator::from_source("app.ts", SOURCE, start..start + text.len()).unwrap(),
    }
}

/// `trigger` calls `purge` and an unresolved function; `purge` calls `erase`
/// and a package function; `erase` calls an unresolved function. `lonely`
/// calls nothing; `stray` calls itself.
fn store_with(calls: Vec<IndexEntry>) -> (tempfile::TempDir, SqliteStore) {
    let dir = tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().canonicalize().unwrap()).unwrap();
    store
        .write_manifest(&snapshot(), &Manifest::new(), None)
        .unwrap();
    store.write_index(index(&snapshot()), &calls).unwrap();
    (dir, store)
}

fn calls() -> Vec<IndexEntry> {
    vec![
        call("trigger", "repo:app.ts#purge", "a()"),
        call("trigger", "unresolved", "x()"),
        call("purge", "repo:app.ts#erase", "b()"),
        call("purge", "ext:lodash#chunk", "c()"),
        call("erase", "unresolved", "d()"),
        call("stray", "repo:app.ts#stray", "d()"),
    ]
}

#[test]
fn reachability_returns_the_call_path_and_the_unresolved_calls_met_on_the_way() {
    let (_dir, store) = store_with(calls());
    let found = store
        .reachable(index(&snapshot()), &function("trigger"), &function("erase"))
        .unwrap();
    assert_eq!(
        found.path,
        Some(vec![calls()[0].clone(), calls()[2].clone()])
    );
    assert_eq!(found.unresolved, vec![calls()[1].clone()]);
}

#[test]
fn an_unreachable_function_is_undecided_when_an_unresolved_call_was_met() {
    let (_dir, store) = store_with(calls());
    let found = store
        .reachable(index(&snapshot()), &function("trigger"), &function("stray"))
        .unwrap();
    assert_eq!(found.path, None);
    assert_eq!(
        found.unresolved,
        vec![calls()[1].clone(), calls()[4].clone()]
    );
}

#[test]
fn an_unreachable_function_is_decided_when_every_call_met_resolved() {
    let (_dir, store) = store_with(calls());
    let found = store
        .reachable(index(&snapshot()), &function("stray"), &function("erase"))
        .unwrap();
    assert_eq!(found.path, None);
    assert_eq!(found.unresolved, []);
}

#[test]
fn a_function_reaches_itself_by_the_empty_path() {
    let (_dir, store) = store_with(calls());
    let found = store
        .reachable(index(&snapshot()), &function("erase"), &function("erase"))
        .unwrap();
    assert_eq!(found.path, Some(vec![]));
}
