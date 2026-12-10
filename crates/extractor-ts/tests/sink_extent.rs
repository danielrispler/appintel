//! Sink sites carry the end of their whole call, so a candidate flow can be
//! anchored on the arguments that receive data.
#![cfg(unix)]

use appintel_extractor_ts::extract;
use std::fs;

const SOURCE: &str = r#"import { drizzle } from "drizzle-orm/node-postgres";
import { pgTable } from "drizzle-orm/pg-core";
const users = pgTable("users", {});
const db = drizzle(process.env.DATABASE_URL);
export async function save(email: string) {
  await db.insert(users)
    .values({ email })
    .returning();
  await fetch("https://api.example.test/v1", { method: "POST", body: email });
}
"#;

#[test]
fn orm_and_outbound_sites_record_the_end_of_their_call_chain() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"drizzle-orm":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("store.ts"), SOURCE).unwrap();
    let extraction = extract(root, "r", &[]).unwrap();
    let mut sites: Vec<(String, &str)> = extraction
        .facts
        .iter()
        .filter(|f| f.attrs.contains_key("call_end"))
        .map(|f| {
            let end = f.attrs["call_end"].as_u64().unwrap() as usize;
            (
                serde_json::to_value(&f.key).unwrap()["class"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                &SOURCE[f.unit.start_byte..end],
            )
        })
        .collect();
    sites.sort();
    assert_eq!(
        sites,
        [
            (
                "orm_site".to_owned(),
                "db.insert(users)\n    .values({ email })\n    .returning()"
            ),
            (
                "outbound_call".to_owned(),
                r#"fetch("https://api.example.test/v1", { method: "POST", body: email })"#
            ),
        ]
    );
}

/// A promise callback is not part of the call that receives data, so the
/// extent ends before `.then`, `.catch` and `.finally`.
#[test]
fn the_call_extent_ends_before_promise_callbacks() {
    const CHAINED: &str = r#"import { PrismaClient } from "@prisma/client";
const prisma = new PrismaClient();
export async function list(email: string) {
  await prisma.user.findMany({ where: { email } }).then((rows) => {
    console.log(email);
    return rows;
  });
  await fetch("https://api.example.test/v1", { body: email })
    .catch(() => console.log(email))
    .finally(() => console.log(email));
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"@prisma/client":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("store.ts"), CHAINED).unwrap();
    let extraction = extract(root, "r", &[]).unwrap();
    let mut sites: Vec<&str> = extraction
        .facts
        .iter()
        .filter(|f| f.attrs.contains_key("call_end"))
        .map(|f| &CHAINED[f.unit.start_byte..f.attrs["call_end"].as_u64().unwrap() as usize])
        .collect();
    sites.sort();
    assert_eq!(
        sites,
        [
            r#"fetch("https://api.example.test/v1", { body: email })"#,
            "prisma.user.findMany({ where: { email } })",
        ]
    );
}

/// A function expression passed to an ORM call is not part of its extent: the
/// site records each outermost one in `call_callbacks`.
#[test]
fn an_orm_site_records_the_callbacks_inside_its_call() {
    const QUERY: &str = r#"import { drizzle } from "drizzle-orm/node-postgres";
import { pgTable } from "drizzle-orm/pg-core";
const users = pgTable("users", {});
const db = drizzle(process.env.DATABASE_URL, { schema: { users } });
export async function find(email: string) {
  await db.query.users.findFirst({ columns: { email: true }, where: (u, { eq }) => eq(u.email, () => email) });
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"drizzle-orm":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("store.ts"), QUERY).unwrap();
    let extraction = extract(root, "r", &[]).unwrap();
    let callbacks: Vec<Vec<&str>> = extraction
        .facts
        .iter()
        .filter_map(|f| f.attrs.get("call_callbacks"))
        .map(|ranges| {
            ranges
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    &QUERY
                        [r["start"].as_u64().unwrap() as usize..r["end"].as_u64().unwrap() as usize]
                })
                .collect()
        })
        .collect();
    assert_eq!(callbacks, [["(u, { eq }) => eq(u.email, () => email)"]]);
}
