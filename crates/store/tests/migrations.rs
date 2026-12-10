use appintel_store::SqliteStore;
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn opening_an_empty_database_migrates_once_and_preserves_records() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    drop(SqliteStore::open(&path).unwrap());
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let version: u32 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 4);
    db.execute(
        "INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'abc')",
        [],
    )
    .unwrap();
    drop(db);
    drop(SqliteStore::open(&path).unwrap());
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    let snapshot: String = db
        .query_row("SELECT snapshot FROM manifest", [], |r| r.get(0))
        .unwrap();
    assert_eq!(snapshot, "abc");
}

#[test]
fn a_newer_schema_is_refused_without_downgrading_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    db.execute_batch("PRAGMA user_version = 42").unwrap();
    let error = SqliteStore::open(&path)
        .err()
        .expect("refuse a future schema");
    assert!(error.to_string().contains("42"), "{error}");
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
            .unwrap(),
        42
    );
}

#[test]
fn failed_migration_rolls_back_ddl_and_schema_version() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let db = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    // Simulate a DDL failure after the first CREATE TABLE has succeeded.
    db.execute_batch("CREATE TABLE unit_version (existing TEXT)")
        .unwrap();
    assert!(SqliteStore::open(&path).is_err());
    let version: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 0);
    assert!(db.prepare("SELECT * FROM manifest").is_err());
    assert!(db.prepare("SELECT existing FROM unit_version").is_ok());
}

#[test]
#[cfg(target_os = "macos")]
fn an_open_store_has_no_tcp_socket() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    let _store = SqliteStore::open(&path).unwrap();
    let files = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-p", &std::process::id().to_string(), "-Ftn"])
        .output()
        .unwrap();
    assert!(
        files.status.success(),
        "{}",
        String::from_utf8_lossy(&files.stderr)
    );
    let entries = String::from_utf8(files.stdout).unwrap();
    // Positive control: lsof could actually inspect this process and its open store.
    let database = format!("n{}", path.join("knowledge.sqlite3").display());
    assert!(entries.lines().any(|entry| entry == database));
    assert!(
        !entries
            .lines()
            .any(|entry| matches!(entry, "tIPv4" | "tIPv6"))
    );
}

#[test]
fn a_reader_can_open_a_current_schema_while_another_connection_is_writing() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap();
    drop(SqliteStore::open(&path).unwrap());
    let writer = Connection::open(path.join("knowledge.sqlite3")).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE; INSERT INTO manifest (repository, snapshot) VALUES ('shop', 'pending');").unwrap();
    SqliteStore::open(&path).unwrap();
}
