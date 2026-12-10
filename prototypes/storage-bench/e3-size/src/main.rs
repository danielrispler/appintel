//! Minimal binary for the E3 install measurement: opens SQLite and runs one query when built
//! with `--features sqlite`, prints a constant otherwise.

fn main() {
    #[cfg(feature = "sqlite")]
    {
        let c = rusqlite::Connection::open_in_memory().expect("open");
        let v: i64 = c.query_row("SELECT 1", [], |r| r.get(0)).expect("query");
        println!("{v}");
    }
    #[cfg(not(feature = "sqlite"))]
    println!("1");
}
