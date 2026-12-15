//! Erasure facts (#152): the where-clause fields of delete and update sites,
//! and cascading relations in Prisma schemas and Drizzle tables.
#![cfg(unix)]

use appintel_extractor_ts::{Extraction, extract};
use appintel_model::Fact;
use serde_json::{Value, json};
use std::fs;

const SCHEMA: &str = "model User {\n  id Int @id\n  posts Post[]\n}\nmodel Post {\n  id Int @id\n  authorId Int\n  author User @relation(fields: [authorId], references: [id], onDelete: Cascade)\n  editor User? @relation(\"editor\", fields: [authorId], references: [id], onDelete: SetNull)\n}\n";

const SITES: &str = r#"import { PrismaClient } from "@prisma/client";
const prisma = new PrismaClient();
export async function removeUser(id: number) {
  await prisma.user.delete({ where: { id } });
}
export async function purge(before: Date) {
  await prisma.user.deleteMany({ where: { createdAt: { lt: before }, "active": false } });
}
export async function wipe() {
  await prisma.user.deleteMany();
}
export async function rename(email: string) {
  await prisma.user.update({ where: { email }, data: { name: "x" } });
}
export async function dynamic(filter: object) {
  await prisma.user.deleteMany({ where: filter });
}
export async function read(id: number) {
  await prisma.user.findMany({ where: { id } });
}
"#;

const TABLES: &str = r#"import { and, eq, gt } from "drizzle-orm";
import { drizzle } from "drizzle-orm/node-postgres";
import { integer, pgTable, serial } from "drizzle-orm/pg-core";
export const users = pgTable("users", { id: serial("id").primaryKey() });
export const posts = pgTable("posts", {
  id: serial("id").primaryKey(),
  authorId: integer("author_id").notNull().references(() => users.id, { onDelete: "cascade" }),
  editorId: integer("editor_id").references(() => users.id, { onDelete: "set null" }),
});
const db = drizzle(process.env.DATABASE_URL);
export async function dropUser(id: number) {
  await db.delete(users).where(eq(users.id, id));
}
export async function trim(email: string) {
  await db.update(users).set({}).where(and(eq(users.email, email), gt(users.age, 1)));
}
export async function clear() {
  await db.delete(users);
}
"#;

fn extraction() -> (tempfile::TempDir, Extraction) {
    fixture(SITES, TABLES)
}

fn fixture(sites: &str, tables: &str) -> (tempfile::TempDir, Extraction) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"@prisma/client":"*","drizzle-orm":"*","pg":"*","postgres":"*","mysql2":"*","@prisma/adapter-pg":"*","@neondatabase/serverless":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("schema.prisma"), SCHEMA).unwrap();
    fs::write(root.join("sites.ts"), sites).unwrap();
    fs::write(root.join("tables.ts"), tables).unwrap();
    let extraction = extract(
        root,
        "r",
        &[],
        &appintel_pack::Catalogue::embedded().packages,
    )
    .unwrap();
    (dir, extraction)
}

fn class<'a>(e: &'a Extraction, c: &str) -> Vec<(&'a Fact, Value)> {
    e.facts
        .iter()
        .filter_map(|f| {
            let key = serde_json::to_value(&f.key).unwrap();
            (key["class"] == c).then(|| (f, key["key"].clone()))
        })
        .collect()
}

fn text<'a>(fact: &Fact, source: &'a str) -> &'a str {
    &source[fact.unit.start_byte..fact.unit.end_byte]
}

#[test]
fn delete_and_update_sites_carry_the_paths_of_their_where_clause() {
    let (_dir, e) = extraction();
    let mut sites: Vec<(String, String, Option<Value>)> = class(&e, "orm_site")
        .into_iter()
        .map(|(f, key)| {
            (
                format!(
                    "{}/{}",
                    key["orm"].as_str().unwrap(),
                    key["op"].as_str().unwrap()
                ),
                f.function.as_ref().unwrap().symbol.clone(),
                f.attrs.get("where_fields").cloned(),
            )
        })
        .collect();
    sites.sort_by_key(|s| (s.0.clone(), s.1.clone()));
    let expected = [
        ("drizzle/delete", "clear", Some(json!([]))),
        ("drizzle/delete", "dropUser", Some(json!(["$.id"]))),
        ("drizzle/update", "trim", Some(json!(["$.age", "$.email"]))),
        ("prisma/delete", "dynamic", None),
        (
            "prisma/delete",
            "purge",
            Some(json!(["$.active", "$.createdAt"])),
        ),
        ("prisma/delete", "removeUser", Some(json!(["$.id"]))),
        ("prisma/delete", "wipe", Some(json!([]))),
        ("prisma/read", "read", None),
        ("prisma/update", "rename", Some(json!(["$.email"]))),
    ]
    .map(|(a, b, c)| (a.to_owned(), b.to_owned(), c));
    assert_eq!(sites, expected);
}

#[test]
fn cascade_relations_are_located_at_the_cascade_setting() {
    let (_dir, e) = extraction();
    let mut found: Vec<(Value, &str)> = class(&e, "cascade_relation")
        .into_iter()
        .map(|(f, key)| {
            let source = if f.unit.path == "schema.prisma" {
                SCHEMA
            } else {
                TABLES
            };
            (key, text(f, source))
        })
        .collect();
    found.sort_by_key(|(key, _)| key.to_string());
    assert_eq!(
        found,
        [
            (
                json!({"orm":"drizzle","container":"posts","field":"$.authorId","references":"users"}),
                r#"onDelete: "cascade""#
            ),
            (
                json!({"orm":"prisma","container":"Post","field":"$.author","references":"User"}),
                "onDelete: Cascade"
            ),
        ]
    );
}

#[test]
fn an_unknown_prisma_receiver_preserves_each_operation_and_raw_query() {
    let mut source = String::from("function run(client: any) {\n");
    let mut expected = Vec::new();
    for (op, methods) in [
        (
            "read",
            "findUnique findUniqueOrThrow findFirst findFirstOrThrow findMany count aggregate groupBy",
        ),
        ("create", "create createMany createManyAndReturn"),
        ("update", "update updateMany updateManyAndReturn"),
        ("delete", "delete deleteMany"),
        ("upsert", "upsert"),
        (
            "raw",
            "$queryRaw $executeRaw $queryRawUnsafe $executeRawUnsafe",
        ),
    ] {
        for method in methods.split_whitespace() {
            let (receiver, model) = if op == "raw" {
                ("client", "unresolved")
            } else {
                ("client.user", "User")
            };
            let callee = format!("{receiver}.{method}");
            source.push_str(&format!("{callee}({{}});\n"));
            expected.push((callee, json!({"orm":"unresolved","model":model,"op":op})));
        }
    }
    source.push_str("client.$queryRaw`select 1`; client.widget.delete({}); }");
    expected.push((
        "client.$queryRaw".into(),
        json!({"orm":"unresolved","model":"unresolved","op":"raw"}),
    ));
    let (_dir, extraction) = fixture(&source, "");
    let mut found: Vec<_> = class(&extraction, "orm_site")
        .into_iter()
        .map(|(f, k)| (text(f, &source).to_owned(), k))
        .collect();
    found.sort_by_key(|s| s.0.clone());
    expected.sort_by_key(|s| s.0.clone());
    assert_eq!(found, expected);
}

#[test]
fn schema_scoped_tables_supply_fields_cascades_and_site_models() {
    let tables = TABLES
        .replace("pgTable, serial", "pgSchema, serial")
        .replace(
            "export const users = pgTable",
            "const schema = pgSchema('shop');\nexport const users = schema.table",
        )
        .replace("posts = pgTable", "posts = pgSchema('shop').table");
    let (_dir, e) = fixture("", &tables);
    let keys = |kind| {
        class(&e, kind)
            .into_iter()
            .filter(|(f, _)| f.unit.path == "tables.ts")
            .map(|(_, k)| k)
            .collect::<Vec<_>>()
    };
    assert_eq!(keys("data_field").len(), 4);
    assert_eq!(
        keys("cascade_relation"),
        [json!({"orm":"drizzle","container":"posts","field":"$.authorId","references":"users"})]
    );
    let sites = keys("orm_site");
    assert_eq!(sites.len(), 3);
    assert!(sites.iter().all(|k| k["model"] == "users"));
}

#[test]
fn unknown_drizzle_writes_are_local_to_drizzle_and_skip_collection_methods() {
    let tables = r#"import { eq } from "drizzle-orm";
function purge(connection: any, table: any, items: Set<string>) {
  items.delete(table);
  connection.delete(table);
  connection.update(table);
  const keys = new Map();
  const alias = keys;
  alias.delete(table);
  new Set().delete(table);
  new URLSearchParams().delete(table);
}"#;
    let (_dir, e) = fixture(
        "function elsewhere(db: any, table: any) { db.delete(table); }",
        tables,
    );
    let mut sites: Vec<_> = class(&e, "orm_site")
        .into_iter()
        .map(|(f, k)| {
            assert_eq!(f.unit.path, "tables.ts");
            (text(f, tables), k)
        })
        .collect();
    sites.sort_by_key(|s| s.0);
    assert_eq!(
        sites,
        [
            (
                "connection.delete",
                json!({"orm":"unresolved","model":"unresolved","op":"delete"})
            ),
            (
                "connection.update",
                json!({"orm":"unresolved","model":"unresolved","op":"update"})
            ),
        ]
    );
}

#[test]
fn driver_queries_emit_raw_sites_and_driver_construction_and_adapter_wiring_emit_none() {
    let source = r#"import pg from "pg";
import postgres from "postgres";
import { createPool } from "mysql2/promise";
import { createConnection } from "mysql2";
import { neon } from "@neondatabase/serverless";
import { drizzle } from "drizzle-orm/node-postgres";
import { PrismaPg } from "@prisma/adapter-pg";
const pool = new pg.Pool();
pool.query("delete from users");
const sql = postgres(url);
sql`delete from users`;
sql.unsafe(statement);
const mysql = createPool(url);
mysql.execute(statement);
const conn = createConnection(url);
conn.query(statement);
const query = neon(url);
query`delete from users`;
drizzle(pool);
new PrismaPg(pool);
pool.end();
mysql.end();
someOtherClient.query(statement);"#;
    let (_dir, e) = fixture(source, "");
    let mut sites: Vec<_> = class(&e, "orm_site")
        .into_iter()
        .map(|(f, k)| {
            assert_eq!(
                k,
                json!({"orm":"unresolved","model":"unresolved","op":"raw"})
            );
            text(f, source)
        })
        .collect();
    sites.sort();
    assert_eq!(
        sites,
        [
            "conn.query",
            "mysql.execute",
            "pool.query",
            "query",
            "sql",
            "sql.unsafe"
        ]
    );
}

#[test]
fn imported_cache_fallbacks_keep_the_prisma_site_and_identifier() {
    let sites = "import { primary, replica } from './tables'; primary.user.delete({where:{id}}); replica.user.update({where:{id}});";
    let tables = "import { PrismaClient } from '@prisma/client'; const cache = globalThis; export const primary = cache.primary ?? new PrismaClient(); export const replica = cache.replica || new PrismaClient();";
    let (_dir, e) = fixture(sites, tables);
    let mut found: Vec<_> = class(&e, "orm_site")
        .into_iter()
        .map(|(f, k)| {
            assert_eq!(k["orm"], "prisma");
            assert_eq!(k["model"], "User");
            assert_eq!(f.attrs["where_fields"], json!(["$.id"]));
            text(f, sites)
        })
        .collect();
    found.sort();
    assert_eq!(found, ["primary.user.delete", "replica.user.update"]);
}

#[test]
fn importing_a_drizzle_database_keeps_unknown_transaction_writes_in_scope() {
    let (_dir, e) = fixture(
        "import { db } from './tables'; db.transaction(tx => tx.delete(lookupTable()));",
        "import { drizzle } from 'drizzle-orm/node-postgres'; export const db = drizzle(url);",
    );
    let sites = class(&e, "orm_site");
    assert_eq!(sites.len(), 1);
    assert_eq!(
        sites[0].1,
        json!({"orm":"unresolved","model":"unresolved","op":"delete"})
    );
}
