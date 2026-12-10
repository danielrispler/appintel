//! E3 bounded fixture transfer (protocol section 7, N6): the SQLite fixture (W1 + history +
//! refs) copied table by table into a new managed PostgreSQL cluster through the existing
//! backends' schema, then checked with the same reference oracle: row counts, refs, every
//! history commit wholly present, claim statuses, and reads at the history heads, the Q2 pairs
//! (parents, branch heads, merges), runs and blobs. This measures the one-time data move only;
//! recurring adapter maintenance and hosted operations are reported separately.

use super::*;
use crate::harness::Op;
use rusqlite::types::Value as SV;

fn esc(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}

pub fn migrate(size: &str, seed: u64, out: &Path) -> Result<Value> {
    let ds = load_dataset(size, seed, false)?;
    let src_path = sqlite_path(&fixture_name(Cand::Sqlite { sync_full: true }, size))?;
    if !src_path.exists() {
        bail!("SQLite fixture missing: run `e3 fixture --cand sqlite --size {size}` first");
    }
    let src = rusqlite::Connection::open_with_flags(&src_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let name = format!("mig-{size}");
    let t0 = Instant::now();
    let (mut pg, _) = open_pg(&name, true)?;
    pg.exec_batch(PgStore::schema_sql())?;
    let tables: Vec<String> = {
        let mut st = src.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
        let rows = st.query_map([], |r| r.get(0))?;
        rows.collect::<std::result::Result<_, _>>()?
    };
    let mut counts = serde_json::Map::new();
    for t in &tables {
        let cols = pg.column_types(t)?;
        if cols.is_empty() {
            bail!("table {t} missing in the PostgreSQL schema");
        }
        let names: Vec<String> = cols.iter().map(|c| c.0.clone()).collect();
        let mut st = src.prepare(&format!("SELECT {} FROM \"{t}\"", names.join(", ")))?;
        let mut rows = st.query([])?;
        let mut buf = String::new();
        let mut n = 0u64;
        while let Some(r) = rows.next()? {
            for (i, (_, ty)) in cols.iter().enumerate() {
                if i > 0 {
                    buf.push('\t');
                }
                match r.get::<_, SV>(i)? {
                    SV::Null => buf.push_str("\\N"),
                    SV::Integer(x) => buf.push_str(&x.to_string()),
                    SV::Real(x) => buf.push_str(&format!("{x:?}")),
                    SV::Text(s) => esc(&s, &mut buf),
                    SV::Blob(b) => {
                        if ty != "bytea" {
                            bail!("blob in non-bytea column {t}");
                        }
                        buf.push_str("\\\\x");
                        for x in b {
                            buf.push_str(&format!("{x:02x}"));
                        }
                    }
                }
            }
            buf.push('\n');
            n += 1;
            if buf.len() > 64 << 20 {
                pg.copy_in_text(t, buf.as_bytes())?;
                buf.clear();
            }
        }
        if !buf.is_empty() {
            pg.copy_in_text(t, buf.as_bytes())?;
        }
        let want: i64 = src.query_row(&format!("SELECT count(*) FROM \"{t}\""), [], |r| r.get(0))?;
        let got = pg.count(t)?;
        counts.insert(t.clone(), json!({"sqlite": want, "pg": got, "copied": n}));
    }
    pg.exec_batch(PgStore::indexes_sql())?;
    pg.analyze()?;
    let transfer_s = t0.elapsed().as_secs_f64();
    // verification with the reference oracle
    let mut o = Oracle::new(&ds);
    for c in &ds.history {
        o.wrote(c);
    }
    let mut problems: Vec<String> = vec![];
    // every table's full content (refs, blobs, status history included), order-independent
    drop(src);
    let mut s2 = open_sqlite(&fixture_name(Cand::Sqlite { sync_full: true }, size), true, false)?;
    let mut digests = serde_json::Map::new();
    for t in &tables {
        let a = super::rows::table_digest(&mut s2, t)?;
        let b = super::rows::table_digest(&mut pg, t)?;
        if a != b {
            problems.push(format!("table {t} content differs"));
        }
        digests.insert(t.clone(), json!({"rows": a.0, "equal": a == b}));
    }
    pg.set_graph_variant("step");
    for (i, r) in ds.params.repos.iter().enumerate() {
        if pg.ref_get(*r, "main")? != Some(ds.snap_hist[i]) {
            problems.push(format!("main ref of repo {r}"));
        }
    }
    for c in &ds.history {
        let pr = pg.presence(c)?;
        if !pr.whole(c) {
            problems.push(format!("commit {} not whole: {pr:?}", c.commit.id));
        }
    }
    let ids: Vec<Id> = ds.history.iter().flat_map(|c| c.claims.iter().map(|x| x.id)).collect();
    let st = pg.claim_status(&ids)?;
    let wrong_status = ds.history.iter().flat_map(|c| c.claims.iter()).filter(|x| st.get(&x.id) != Some(&x.status)).count();
    if wrong_status > 0 {
        problems.push(format!("{wrong_status} claim statuses differ"));
    }
    let p = &ds.params;
    let mut ops: Vec<(Op, Vec<Id>)> = vec![];
    let snaps: Vec<Vec<Id>> = std::iter::once(ds.snap_hist.clone()).chain(p.q2_pairs.iter().flat_map(|x| [x.1.clone(), x.2.clone()])).collect();
    for s in &snaps {
        for c in &p.categories {
            ops.push((Op::Q1Paths(*c, 6), s.clone()));
        }
        ops.push((Op::Q5, s.clone()));
    }
    for s in &snaps {
        for r in &p.requirements {
            ops.push((Op::Q3(*r), s.clone()));
        }
    }
    for e in &p.entities {
        ops.push((Op::Q6N(*e), ds.snap_hist.clone()));
    }
    for i in 0..p.q2_pairs.len() {
        ops.push((Op::Q2Edge(i), vec![]));
        ops.push((Op::Q2Flow(i), vec![]));
    }
    for (a, b) in &p.run_pairs {
        ops.push((Op::Q7(*a, *b), vec![]));
    }
    for r in &p.repos {
        ops.push((Op::Q8Runs(*r), vec![]));
    }
    for e in &p.blob_evidence {
        ops.push((Op::Q8Blob(*e), vec![]));
    }
    let mut checked = 0;
    for (op, s) in &ops {
        checked += 1;
        let out = call_raw(&mut pg, op, s, &ds)?;
        // Q5 is compared with its witness paths: each must be a valid path at that snapshot
        if let Out::Leaks(l) = &out {
            if o.invalid_witnesses(l, s) > 0 {
                problems.push(format!("Q5 witness path invalid at {s:?}"));
            }
        }
        if out.digest() != Some(o.digest(op, s, &ds)?) {
            problems.push(format!("{op:?} at {s:?}"));
        }
    }
    let _ = pg.destroy();
    let res = json!({"size": size, "tables": counts, "table_content": digests, "transfer_s": transfer_s, "reads_checked": checked, "commits_checked": ds.history.len(), "problems": problems, "verified": problems.is_empty(),
        "env": env_meta(), "scope": "one-time data move SQLite -> PostgreSQL through the existing schema; not recurring adapter maintenance; not hosted operations"});
    write_json(&out.join("migrate").join(format!("{size}.json")), &res)?;
    Ok(res)
}
