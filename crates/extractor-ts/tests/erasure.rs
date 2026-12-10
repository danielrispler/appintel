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
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("package.json"),
        r#"{"dependencies":{"@prisma/client":"*","drizzle-orm":"*"}}"#,
    )
    .unwrap();
    fs::write(root.join("schema.prisma"), SCHEMA).unwrap();
    fs::write(root.join("sites.ts"), SITES).unwrap();
    fs::write(root.join("tables.ts"), TABLES).unwrap();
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
