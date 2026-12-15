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
        r#"{"dependencies":{"@prisma/client":"*","drizzle-orm":"*","pg":"*","postgres":"*","mysql2":"*","@prisma/adapter-pg":"*","@neondatabase/serverless":"*","@acme/db":"*","axios":"*","next":"*"}}"#,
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
            "$queryRaw $executeRaw $queryRawUnsafe $executeRawUnsafe $queryRawTyped $runCommandRaw",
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
        [
            json!({"orm":"drizzle","container":"shop.posts","field":"$.authorId","references":"shop.users"})
        ]
    );
    let sites = keys("orm_site");
    assert_eq!(sites.len(), 3);
    assert!(sites.iter().all(|k| k["model"] == "shop.users"));
}

/// The ORM sites in `source`, each as `<text> <orm>/<model>/<op>`, sorted.
/// `db` and the tables come from `./tables`.
fn sites_in(source: &str, tables: &str) -> Vec<String> {
    let (_dir, e) = fixture(source, tables);
    let mut sites: Vec<String> = class(&e, "orm_site")
        .into_iter()
        .filter(|(f, _)| f.unit.path == "sites.ts")
        .map(|(f, k)| {
            let part = |name: &str| k[name].as_str().unwrap().to_owned();
            format!(
                "{} {}/{}/{}",
                text(f, source),
                part("orm"),
                part("model"),
                part("op")
            )
        })
        .collect();
    sites.sort();
    sites
}

/// Two schemas, or a schema and the default one, can each hold a `users`
/// table: deleting from one says nothing about the other.
const SCHEMAS: &str = r#"import { pgSchema, pgTable, text } from "drizzle-orm/pg-core";
import { drizzle } from "drizzle-orm/node-postgres";
export const db = drizzle(url);
export const authUsers = pgSchema("auth").table("users", { id: text("id") });
export const users = pgTable("users", { id: text("id") });
export const posts = pgTable("posts", {
  a: text("a").references(() => authUsers.id, { onDelete: "cascade" }),
  b: text("b").references(() => users.id, { onDelete: "cascade" }),
});
export const hidden = pgSchema(process.env.SCHEMA).table("users", { secret: text("secret") });
"#;

#[test]
fn a_table_of_another_schema_is_another_container() {
    let source = "import { authUsers, db, hidden, users } from './tables'; db.delete(authUsers); db.insert(users); db.update(hidden);";
    assert_eq!(
        sites_in(source, SCHEMAS),
        [
            "db.delete drizzle/auth.users/delete",
            "db.insert drizzle/users/create",
            "db.update drizzle/unresolved/update",
        ]
    );
    let (_dir, e) = fixture("", SCHEMAS);
    let mut fields: Vec<String> = class(&e, "data_field")
        .into_iter()
        .filter(|(f, _)| f.unit.path == "tables.ts")
        .map(|(_, k)| k["container"].as_str().unwrap().to_owned())
        .collect();
    fields.sort();
    assert_eq!(fields, ["auth.users", "posts", "posts", "users"]);
    let mut parents: Vec<String> = class(&e, "cascade_relation")
        .into_iter()
        .filter(|(f, _)| f.unit.path == "tables.ts")
        .map(|(_, k)| k["references"].as_str().unwrap().to_owned())
        .collect();
    parents.sort();
    assert_eq!(parents, ["auth.users", "users"]);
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
mysql.end();"#;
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

/// Each shape in which a listed driver's client reaches its query method.
/// `./tables` exports a cached pool, a function that connects and the drivers'
/// own clients.
#[test]
fn a_driver_client_keeps_its_queries_however_it_is_obtained() {
    let tables = r#"import { Pool } from "pg";
import mysql from "mysql2/promise";
import postgres from "postgres";
export const cached = globalThis.pool ?? new Pool();
export const connect = async () => (await cached.connect());
export const mysqlPool = mysql.createPool(url).promise();
export const sql = globalThis.sql ?? postgres(url);
"#;
    let raw = "unresolved/unresolved/raw";
    for (source, site) in [
        // pg
        (
            "import { Client } from 'pg'; const c = new Client(); c.query(q);",
            "c.query",
        ),
        (
            "import { Pool } from 'pg'; const p = new Pool(); async function x() { const c = await p.connect(); c.query(q); }",
            "c.query",
        ),
        (
            "import { Pool } from 'pg'; let p; function x() { p = new Pool(); p.query(q); }",
            "p.query",
        ),
        (
            "import { Pool } from 'pg'; class R { constructor() { this.pool = new Pool(); } x() { this.pool.query(q); } }",
            "this.pool.query",
        ),
        (
            "import type { PoolClient } from 'pg'; function x(c: PoolClient) { c.query(q); }",
            "c.query",
        ),
        (
            "import { cached } from './tables'; cached.query(q);",
            "cached.query",
        ),
        (
            "import { connect } from './tables'; async function x() { const c = await connect(); c.query(q); }",
            "c.query",
        ),
        (
            "import { cached } from './tables'; cached.connect((e, c) => c.query(q));",
            "c.query",
        ),
        (
            "import { cached } from './tables'; const open = () => cached.connect(); async function x() { const c = await open(); c.query(q); }",
            "c.query",
        ),
        (
            "import { cached } from './tables'; function open() { return cached.connect(); } async function x() { const c = await open(); c.query(q); }",
            "c.query",
        ),
        (
            "import { Pool } from 'pg'; globalThis.pool = new Pool(); globalThis.pool.query(q);",
            "globalThis.pool.query",
        ),
        (
            "import * as t from './tables'; t.cached.query(q);",
            "t.cached.query",
        ),
        // mysql2
        (
            "import { createPoolCluster } from 'mysql2'; createPoolCluster().query(q);",
            "createPoolCluster().query",
        ),
        (
            "import { createPool } from 'mysql2/promise'; async function x() { const c = await createPool(u).getConnection(); c.execute(q); }",
            "c.execute",
        ),
        (
            "import { mysqlPool } from './tables'; mysqlPool.execute(q);",
            "mysqlPool.execute",
        ),
        // postgres
        (
            "import postgres from 'postgres'; postgres(u).begin((tx) => tx`delete from users`);",
            "tx",
        ),
        (
            "import { sql } from './tables'; sql.begin((tx) => tx.unsafe(q));",
            "tx.unsafe",
        ),
        (
            "import { sql } from './tables'; sql`delete from users`;",
            "sql",
        ),
        (
            "import postgres from 'postgres'; const sql = postgres(u); sql.file('a.sql');",
            "sql.file",
        ),
        // neon
        (
            "import { neon } from '@neondatabase/serverless'; const sql = neon(u); sql('delete from users');",
            "sql",
        ),
        (
            "import { neon } from '@neondatabase/serverless'; const sql = neon(u); sql.query(q);",
            "sql.query",
        ),
        (
            "import { neon } from '@neondatabase/serverless'; const sql = neon(u); sql.transaction((tx) => [tx`delete from users`]);",
            "tx",
        ),
        (
            "import { Pool } from '@neondatabase/serverless'; new Pool().query(q);",
            "new Pool().query",
        ),
    ] {
        assert_eq!(
            sites_in(source, tables),
            [format!("{site} {raw}")],
            "{source}"
        );
    }
    // Not queries: a fragment helper, events, wiring, and an unknown client
    // that nothing ties to a driver.
    for source in [
        "import postgres from 'postgres'; const sql = postgres(u); sql(columns); sql.end();",
        "import { cached } from './tables'; import { drizzle } from 'drizzle-orm/node-postgres'; import { PrismaPg } from '@prisma/adapter-pg'; cached.on('error', log); drizzle(cached); new PrismaPg(cached);",
        "import { cached } from './tables'; api.query(q); trpc.post.execute(q); css`a`;",
        "import { Pool } from 'pg'; new Set().query(q); String.raw`a`;",
    ] {
        assert_eq!(sites_in(source, tables), [""; 0], "{source}");
    }
}

const PRISMA: &str = "import { PrismaClient } from '@prisma/client'; export const prisma = new PrismaClient(); export class Service extends PrismaClient {}";

fn assert_sites(tables: &str, cases: &[(&str, &[&str])]) {
    let found: Vec<(&str, Vec<String>)> = (cases.iter())
        .map(|(source, _)| (*source, sites_in(source, tables)))
        .collect();
    let expected: Vec<(&str, Vec<String>)> = (cases.iter())
        .map(|(source, sites)| (*source, sites.iter().map(|s| (*s).to_owned()).collect()))
        .collect();
    let wrong: Vec<_> = (found.iter().zip(&expected))
        .filter(|(f, e)| f != e)
        .collect();
    assert!(wrong.is_empty(), "(found, expected): {wrong:#?}");
}

#[test]
fn a_prisma_client_from_any_package_entry_is_a_client() {
    let deleted: &[&str] = &["p.user.delete prisma/User/delete"];
    assert_sites(
        PRISMA,
        &[
            (
                "import { PrismaClient } from '@prisma/client/edge'; const p = new PrismaClient(); p.user.delete({ where: { id } });",
                deleted,
            ),
            (
                "import Prisma from '@prisma/client'; const p = new Prisma.PrismaClient(); p.user.delete({ where: { id } });",
                deleted,
            ),
            (
                "import { PrismaClient } from '@prisma/client/edge'; const p = globalThis.p ?? new PrismaClient(); p.user.delete({ where: { id } });",
                deleted,
            ),
        ],
    );
}

/// A client another package makes or wraps may be a Prisma client.
#[test]
fn a_prisma_call_on_a_packages_value_or_a_subclass_is_unresolved() {
    assert_sites(
        PRISMA,
        &[
            (
                "import { db } from '@acme/db'; db.user.delete({ where: { id } }); db.$executeRaw`delete from users`;",
                &[
                    "db.$executeRaw unresolved/unresolved/raw",
                    "db.user.delete unresolved/User/delete",
                ],
            ),
            (
                "import { enhance } from '@acme/db'; import { prisma } from './tables'; const p = enhance(prisma); p.user.delete({ where: { id } });",
                &["p.user.delete unresolved/User/delete"],
            ),
            (
                "import { PrismaClient } from '@prisma/client'; class S extends PrismaClient { x() { this.$executeRaw`delete from users`; this.user.delete({ where: { id } }); } }",
                &[
                    "this.$executeRaw unresolved/unresolved/raw",
                    "this.user.delete unresolved/User/delete",
                ],
            ),
            (
                "import { Service } from './tables'; new Service().$executeRawUnsafe(q);",
                &["new Service().$executeRawUnsafe unresolved/unresolved/raw"],
            ),
        ],
    );
}

/// A model's delegate can be held under another name. Through a known client
/// the call keeps its model; otherwise a call shaped like Prisma's stays, with
/// its model unresolved.
#[test]
fn a_prisma_delegate_reached_indirectly_keeps_its_deletion() {
    let known = |source: &str| format!("import {{ prisma }} from './tables'; {source}");
    for (source, site) in [
        (known("const users = prisma.user; users.delete({ where: { id } });"), "users.delete prisma/User/delete"),
        (known("const { user } = prisma; user.delete({ where: { id } });"), "user.delete prisma/User/delete"),
        (known("(prisma.user as any).delete({ where: { id } });"), "(prisma.user as any).delete prisma/User/delete"),
        (known("const del = prisma.user.delete; del({ where: { id } });"), "del prisma/User/delete"),
        (known("(prisma as any)[m].deleteMany({});"), "(prisma as any)[m].deleteMany unresolved/unresolved/delete"),
        (known("prisma.$transaction((tx) => tx[m].updateMany({ data }));"), "tx[m].updateMany unresolved/unresolved/update"),
        ("function x(client: any) { const users = client.user; users.delete({ where: { id } }); }".into(), "users.delete unresolved/unresolved/delete"),
        ("function x({ user }: any) { user.update({ where: { id }, data }); }".into(), "user.update unresolved/unresolved/update"),
        ("function x(client: any) { (client.user as any).delete({}); }".into(), "(client.user as any).delete unresolved/User/delete"),
    ] {
        assert_sites(PRISMA, &[(&source, &[site])]);
    }
    assert_sites(
        PRISMA,
        &[(
            "function x(api: any, list: Set<any>) { api.update({ id }); api.delete(id); api.remove({ where: { id } }); api.findMany({ where: { id } }); list.delete({ where: 1 }); }",
            &[],
        )],
    );
}

#[test]
fn a_prisma_write_that_may_delete_related_records_is_marked() {
    let marked = |receiver: &str, call: &str| {
        let source = format!(
            "import {{ prisma }} from './tables'; import {{ tx }} from '@acme/db'; const team = tx.team; {receiver}.{call};"
        );
        let (_dir, e) = fixture(&source, PRISMA);
        let sites: Vec<_> = class(&e, "orm_site")
            .into_iter()
            .filter(|(f, _)| f.unit.path == "sites.ts")
            .map(|(f, _)| f.attrs.contains_key("may_delete_related"))
            .collect();
        assert_eq!(sites.len(), 1, "{receiver}.{call}");
        sites[0]
    };
    for call in [
        "update({ where, data: { posts: { deleteMany: {} } } })",
        "update({ where, data: { posts: { 'delete': { id } } } })",
        "update({ where, data: { org: { update: { data: { posts: { delete: { id } } } } } } })",
        "update({ where, data: { posts: all ? { deleteMany: {} } : undefined } })",
        "update({ where, data: { name, ...rest } })",
        "update({ where, data: { [relation]: change } })",
        "update({ where, data })",
        "update({ where, ...args })",
        "update({ where, [key]: change })",
        "upsert({ where, create: {}, update: { posts: { deleteMany: {} } } })",
    ] {
        // A known client, an unknown one, and a delegate whose model is unknown.
        for receiver in ["prisma.user", "tx.user", "team"] {
            assert!(marked(receiver, call), "{receiver}.{call}");
        }
    }
    assert!(marked("prisma.user", "update(args)"));
    for call in [
        "update({ where, data: { name, posts: { create: { title } } } })",
        "updateMany({ where, data })",
        "upsert({ where, create: data, update: {} })",
        "create({ data })",
        "update(id, change)",
    ] {
        assert!(!marked("prisma.user", call), "{call}");
    }
    let drizzle = "import { eq } from 'drizzle-orm'; export function f(db: any, t: any) { db.update(t).set({}).where(eq(t.id, 1)); }";
    let (_dir, e) = fixture(drizzle, "");
    let sites = class(&e, "orm_site");
    assert!(!sites.is_empty());
    assert!(
        sites
            .iter()
            .all(|(f, _)| !f.attrs.contains_key("may_delete_related"))
    );
}

const DRIZZLE: &str = "import { drizzle } from 'drizzle-orm/node-postgres'; import { pgTable, text } from 'drizzle-orm/pg-core'; export const db = drizzle(url); export const users = pgTable('users', { id: text('id') });";

#[test]
fn a_drizzle_write_on_a_packages_value_counts_when_its_table_could_be_one() {
    let with = |source: &str| format!("import {{ eq }} from 'drizzle-orm'; {source}");
    let unresolved = "db.delete unresolved/unresolved/delete";
    for source in [
        "import { db, schema } from '@acme/db'; db.delete(schema.users);",
        "import { db } from '@acme/db'; function x(t: any) { db.delete(t).where(eq(t.id, 1)); }",
        "import { withReplicas } from 'drizzle-orm/pg-core'; const db = withReplicas(a, [b]); function x(t: any) { db.delete(t); }",
    ] {
        assert_sites(DRIZZLE, &[(&with(source), &[unresolved])]);
    }
    assert_sites(
        DRIZZLE,
        &[(
            &with("import axios from 'axios'; axios.delete(url); axios.create({}).delete(url);"),
            &[],
        )],
    );
}

/// Functions of the repository's own classes and modules are read themselves.
#[test]
fn a_prisma_method_name_on_the_repositorys_own_code_is_no_site() {
    let tables = "export function deleteMany() {} export class Users { deleteMany() {} }";
    let source =
        "import * as users from './tables'; users.deleteMany(); new users.Users().deleteMany();";
    assert_sites(tables, &[(source, &[])]);
}

#[test]
fn a_drizzle_table_ties_an_unknown_write_to_drizzle() {
    let source = "import * as schema from './tables'; function x(db: any, k: string) { db.delete((schema as any)[k]); }";
    assert_sites(
        DRIZZLE,
        &[(source, &["db.delete unresolved/unresolved/delete"])],
    );
    let source =
        "import { users } from './tables'; function x(db: any, table: any) { db.delete(table); }";
    assert_sites(
        DRIZZLE,
        &[(source, &["db.delete unresolved/unresolved/delete"])],
    );
}

/// Ordinary calls with a Drizzle write's name, in a file that uses Drizzle.
#[test]
fn a_delete_or_update_on_a_platform_value_is_not_a_drizzle_write() {
    for source in [
        // Collections, however they are held or typed.
        "import { users } from './tables'; new Set().delete(users);",
        "class C { m = new Map(); private s: Set<string>; x(k) { this.m.delete(k); this.s.delete(k); } }",
        "let s: Set<string> | undefined; function x(k) { s = load(); s?.delete(k); }",
        "function x(k, s = new Set()) { s.delete(k); }",
        "function x(k, s: Map<string, string> | null = null) { s.delete(k); }",
        // Web and Node objects.
        "new URL(u).searchParams.delete(k);",
        "function x(url: URL, req: Request, res: Response, k) { url.searchParams.delete(k); req.headers.delete(k); res.headers.delete(k); }",
        "import { cookies } from 'next/headers'; async function x(k) { (await cookies()).delete(k); }",
        "import { createHash } from 'node:crypto'; createHash('sha256').update(v);",
        // The repository's own code.
        "class Repo { delete(t) {} } function x(t) { new Repo().delete(t); }",
        // HTTP clients and other calls that pass no table.
        "function x(cache) { cache.delete(); cache.update({ id }); }",
        "function x(api, id) { api.delete(`/users/${id}`); api.delete('/users/' + id); api.delete('/users'); }",
    ] {
        let source = format!("import {{ eq }} from 'drizzle-orm'; {source}");
        assert_sites(DRIZZLE, &[(&source, &[])]);
    }
    // A type that admits anything else proves nothing.
    assert_sites(
        DRIZZLE,
        &[(
            "import { eq } from 'drizzle-orm'; function x(a: Set<string> | Database, b: Database, t) { a.delete(t); b.delete(t); } class Map { delete(t) {} } function y(m: Map, t) { m.delete(t); globalThis.db.delete(t); }",
            &[
                "a.delete unresolved/unresolved/delete",
                "b.delete unresolved/unresolved/delete",
                "globalThis.db.delete unresolved/unresolved/delete",
                "m.delete unresolved/unresolved/delete",
            ],
        )],
    );
}

/// Middleware hangs a client on the request, so only a platform value's own
/// collections are collections.
#[test]
fn a_client_on_a_request_keeps_its_deletions() {
    assert_sites(
        DRIZZLE,
        &[(
            "import { eq } from 'drizzle-orm'; import { users } from './tables'; function x(req: Request, res: Response, id) { (req as any).db.delete(users).where(eq(users.id, id)); (res as any).db.delete(t); }",
            &[
                "(req as any).db.delete drizzle/users/delete",
                "(res as any).db.delete unresolved/unresolved/delete",
            ],
        )],
    );
}

/// A database cached on `globalThis` is not resolved, so what is called on it
/// counts when the module it comes from uses Drizzle.
#[test]
fn a_cached_drizzle_database_keeps_its_writes_in_another_file() {
    let tables = "import { drizzle } from 'drizzle-orm/node-postgres'; export const db = globalThis.db ?? drizzle(url);";
    assert_sites(
        tables,
        &[(
            "import { db } from './tables'; db.delete(byName[k]); db.execute(q); other.delete(t); other.execute(q);",
            &[
                "db.delete unresolved/unresolved/delete",
                "db.execute unresolved/unresolved/raw",
            ],
        )],
    );
}

/// Raw SQL names its table only in one plain statement on a known table.
#[test]
fn raw_sql_through_drizzle_names_its_table_only_when_it_is_certain() {
    let tables = format!(
        "{DRIZZLE} import {{ pgSchema }} from 'drizzle-orm/pg-core'; export const a = pgSchema('zone').table('sessions', {{ id: text('id') }}); export const b = pgTable('sessions', {{ id: text('id') }}); export const c = pgSchema('auth').table('tokens', {{ id: text('id') }});"
    );
    for (sql, table) in [
        ("delete from users where id = ${id}", "users"),
        ("DELETE FROM users;", "users"),
        ("delete from \"users\" where id = ${id}", "users"),
        ("insert into \"users\" (\"id\") select id", "users"),
        ("delete from \"USERS\"", "unresolved"),
        ("select id,\n name from users", "users"),
        ("update users set name = 'x'", "users"),
        ("delete from public.users", "unresolved"),
        ("delete from auth.users", "unresolved"),
        ("delete from \"public\".\"users\"", "unresolved"),
        ("delete from only users", "unresolved"),
        ("delete from USERS", "unresolved"),
        (
            "delete from users where id = ${id}; delete from posts",
            "unresolved",
        ),
        ("delete from sessions", "unresolved"),
        ("delete from tokens", "unresolved"),
        ("delete from elsewhere", "unresolved"),
        ("delete from ${t}", "unresolved"),
    ] {
        let source = format!(
            "import {{ db }} from './tables'; import {{ sql }} from 'drizzle-orm'; db.execute(sql`{sql}`);"
        );
        let expected = format!("db.execute drizzle/{table}/raw");
        assert_sites(&tables, &[(&source, &[&expected])]);
    }
}

#[test]
fn each_way_to_run_raw_sql_through_drizzle_is_a_site() {
    let with = |source: &str| {
        format!("import {{ db }} from './tables'; import {{ sql }} from 'drizzle-orm'; {source}")
    };
    for (source, site) in [
        (
            "db.run(sql`delete from users`);",
            "db.run drizzle/users/raw",
        ),
        ("db.all(q);", "db.all drizzle/unresolved/raw"),
        ("db.values(q);", "db.values drizzle/unresolved/raw"),
        (
            "globalThis.db.execute(q);",
            "globalThis.db.execute unresolved/unresolved/raw",
        ),
        (
            "db.$client.execute(q);",
            "db.$client.execute unresolved/unresolved/raw",
        ),
        (
            "function x(tx) { tx.get(sql`delete from users`); }",
            "tx.get drizzle/users/raw",
        ),
        (
            "function x(tx) { tx.execute(q); }",
            "tx.execute unresolved/unresolved/raw",
        ),
        (
            "function x(tx) { tx.run(sql.raw(q)); }",
            "tx.run drizzle/unresolved/raw",
        ),
        (
            "db.$client.query(q);",
            "db.$client.query unresolved/unresolved/raw",
        ),
        (
            "db.$client`delete from users`;",
            "db.$client unresolved/unresolved/raw",
        ),
    ] {
        assert_sites(DRIZZLE, &[(&with(source), &[site])]);
    }
    assert_sites(
        DRIZZLE,
        &[(
            &with(
                "function x(job, cache) { job.run(q); cache.get(k); job.execute({ id }); job.execute(); db.$client.end(); } class Job { execute(q) {} } new Job().execute(q);",
            ),
            &[],
        )],
    );
}
