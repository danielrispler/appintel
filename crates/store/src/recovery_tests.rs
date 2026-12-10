use super::*;
use std::{
    env, fs,
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const CHILD_FOLDER: &str = "APPINTEL_TEST_CRASH_WRITER_FOLDER";

fn snapshot(revision: &str) -> Snapshot {
    Snapshot {
        repository: "shop".into(),
        revision: revision.into(),
    }
}

#[test]
fn killed_manifest_writer_recovers_the_committed_snapshot_and_passes_integrity_check() {
    if let Some(folder) = env::var_os(CHILD_FOLDER) {
        write_until_killed(Path::new(&folder));
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    let original = Manifest::from([("stable.ts".into(), "stable-hash".into())]);
    SqliteStore::open(&folder)
        .unwrap()
        .write_manifest(&snapshot("committed"), &original, None)
        .unwrap();

    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "recovery_tests::killed_manifest_writer_recovers_the_committed_snapshot_and_passes_integrity_check"])
        .env(CHILD_FOLDER, &folder)
        .stdin(Stdio::piped())
        .spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !folder.join("uncommitted-write").exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "writer exited before the write"
        );
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("timed out waiting for the uncommitted write");
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap(); // SIGKILL on the PoC platform.
    assert!(!child.wait().unwrap().success());
    assert!(
        fs::metadata(folder.join("knowledge.sqlite3-wal"))
            .unwrap()
            .len()
            > 32
    );
    let store = SqliteStore::open(&folder).unwrap();
    assert_eq!(
        store.manifest(&snapshot("committed")).unwrap(),
        Some(original)
    );
    assert_eq!(store.manifest(&snapshot("interrupted")).unwrap(), None);
    let result: String = store
        .connection
        .pragma_query_value(None, "integrity_check", |r| r.get(0))
        .unwrap();
    assert_eq!(result, "ok");
}

fn write_until_killed(folder: &Path) {
    let mut store = SqliteStore::open(folder).unwrap();
    // Force dirty pages to spill into WAL before the commit. Pause inside the
    // production write transaction only after thousands of rows were inserted.
    store
        .connection
        .pragma_update(None, "cache_size", 8)
        .unwrap();
    let marker = folder.join("uncommitted-write");
    let mut entries = 0;
    store
        .connection
        .update_hook(Some(move |_, _: &str, table: &str, _| {
            if table == "manifest_entry" {
                entries += 1;
                if entries == 4_000 {
                    fs::write(&marker, []).unwrap();
                    let _ = std::io::stdin().read(&mut [0]); // EOF if the parent exits.
                }
            }
        }))
        .unwrap();
    let units = (0..5_000)
        .map(|i| (format!("{i}.ts"), format!("hash-{i}")))
        .collect();
    store
        .write_manifest(&snapshot("interrupted"), &units, Some("committed"))
        .unwrap();
}
