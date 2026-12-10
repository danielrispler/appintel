//! Public-seam test: extract a source-only fixture and read the stored facts.
#![cfg(unix)]

use appintel_extractor_ts::{Extraction, extract};
use appintel_model::{Fact, FactKey, KeyField, ParseStatus};
use serde_json::json;
use std::{fs, path::Path};

fn source(root: &Path, path: &str, text: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, text).unwrap();
}

fn fixture() -> (tempfile::TempDir, Extraction) {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("fixture");
    let r = repo.as_path();
    let deps: serde_json::Map<_, _> = [
        "express",
        "stripe",
        "@reduxjs/toolkit",
        "@trpc/client",
        "@prisma/client",
        "drizzle-orm",
    ]
    .iter()
    .map(|p| (p.to_string(), json!("*")))
    .collect();
    source(
        r,
        "package.json",
        &json!({
            "workspaces": ["packages/*"],
            "dependencies": deps
        })
        .to_string(),
    );
    source(
        r,
        "tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"~/*":["src/*"]}}}"#,
    );
    source(
        r,
        "packages/p/package.json",
        r#"{"name":"@fixture/records","exports":{"./logic":"./logic.ts"}}"#,
    );
    source(
        r,
        "packages/p/logic.ts",
        "export default function convert() { return 1; }",
    );
    source(
        r,
        "src/barrel.ts",
        r#"export {default as transform} from "@fixture/records/logic";"#,
    );
    source(
        r,
        "src/entry.ts",
        r#"import {transform as execute} from "~/barrel.js";
import * as ns from "src/barrel";
const unicode = "🧪"; execute(); ns.transform();
async function later() { const {transform: op} = await import("./barrel"); op(); }
export const [leftPart, rightPart] = [1, 2];
"#,
    );
    source(
        r,
        "v1.cjs",
        r#"const {Router} = require("express");
const local = Router();
local.post("/x", () => {});
module.exports = local;
"#,
    );
    source(
        r,
        "v2.mjs",
        r#"import {Router} from "express";
export const child = Router();
child.post("/y", () => {});
"#,
    );
    source(
        r,
        "server.js",
        r#"import express from "express";
import {child} from "./v2.mjs";
const server = express();
server.use("/first", child);
server.use("/second", child);
const old = require("./v1.cjs");
server.use("/legacy", old);
"#,
    );
    source(
        r,
        "app/(grp)/x/[id]/route.ts",
        "const handle = () => {};\nexport {handle as GET};\n",
    );
    source(
        r,
        "actions.ts",
        "\"use server\";\ndeclare function wrap(f: () => Promise<void>): () => Promise<void>;\nexport const persist = wrap(async () => {});\n",
    );
    source(r, "schema.prisma", "model Record {\n id Int @id\n}\n");
    source(
        r,
        "lib.ts",
        r#"import {PrismaClient} from "@prisma/client";
import {pgTable} from "drizzle-orm/pg-core";
import {drizzle} from "drizzle-orm/node-postgres";
import Stripe from "stripe";
const records = pgTable("record_rows", {});
new PrismaClient().record.findUnique({});
drizzle().select().from(records);
const client = new Stripe(process.env["ACCESS_KEY"]); client.checkout.sessions.create({});
async function injected(x) { x.checkout.sessions.create({}); }
function shadowed(fetch) { fetch("/shadow"); }
fetch("/x/5"); import.meta.env.PUBLIC_NAME;
"#,
    );
    source(
        r,
        "clients.ts",
        r#"import {createApi, fetchBaseQuery} from "@reduxjs/toolkit/query/react";
import {createTRPCClient} from "@trpc/client";
export const slice = createApi({
  baseQuery: fetchBaseQuery({baseUrl: "/first"}),
  endpoints: b => ({ save: b.mutation({query: item => ({url: "/y", body: item, method: "POST"})}) })
});
const client = createTRPCClient({});
client.records.load.query();
"#,
    );
    source(r, "invalid.ts", "const unfinished =");
    source(r, "pages/ignored.js", r#"fetch("/ignored");"#);
    let extraction = extract(
        &repo,
        "fixture",
        &[],
        &appintel_pack::Catalogue::embedded().packages,
    )
    .unwrap();
    (dir, extraction)
}

fn field(f: &Fact, name: &str) -> String {
    let key = serde_json::to_value(&f.key).unwrap();
    key["key"][name].as_str().unwrap().to_owned()
}

fn class(e: &Extraction, c: &str) -> Vec<Fact> {
    e.facts
        .iter()
        .filter(|f| serde_json::to_value(&f.key).unwrap()["class"] == c)
        .cloned()
        .collect()
}

fn values(e: &Extraction, c: &str, name: &str) -> std::collections::BTreeSet<String> {
    class(e, c).iter().map(|f| field(f, name)).collect()
}

fn set(items: &[&str]) -> std::collections::BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn extracts_all_seven_fact_classes_from_a_source_only_fixture() {
    let (_dir, e) = fixture();
    assert_eq!(
        values(&e, "route_handler", "path"),
        set(&["/legacy/x", "/first/y", "/second/y", "/x/:id"])
    );
    assert_eq!(values(&e, "server_action", "name"), set(&["persist"]));
    assert_eq!(
        values(&e, "orm_site", "model"),
        set(&["Record", "record_rows"])
    );
    assert_eq!(
        values(&e, "env_key", "name"),
        set(&["ACCESS_KEY", "PUBLIC_NAME"])
    );
    assert_eq!(
        values(&e, "outbound_call", "operation"),
        // `new`: the Stripe client's construction, at level construction.
        set(&["", "checkout.sessions.create", "new", "rtk-query", "trpc"])
    );
    assert!(values(&e, "import_resolution", "target").contains("repo:packages/p/logic.ts#default"));
    let edges: Vec<_> = class(&e, "call_edge")
        .into_iter()
        .filter(|f| field(f, "target") == "repo:packages/p/logic.ts#convert")
        .collect();
    assert_eq!(edges.len(), 3);
    assert!(edges.iter().any(|f| f.unit.sl == 3 && f.unit.sc == 22));
}

#[test]
fn outbound_attributes_and_locators_are_stored() {
    let (_dir, e) = fixture();
    let rtk = class(&e, "outbound_call")
        .into_iter()
        .find(|f| field(f, "operation") == "rtk-query")
        .unwrap();
    assert_eq!(rtk.attrs["method"], "POST");
    assert_eq!(rtk.attrs["url_template"], "/first/y");
    assert_eq!(rtk.attrs["target_route"]["path"], "v2.mjs");
    assert!(
        class(&e, "outbound_call")
            .iter()
            .any(|f| matches!(&f.key, FactKey::OutboundCall { package, .. } if *package == KeyField::unresolved()))
    );
    let text = fs::read(_dir.path().join("fixture").join(&rtk.unit.path)).unwrap();
    let slice = &text[rtk.unit.start_byte..rtk.unit.end_byte];
    assert_eq!(
        appintel_model::content_sha256(slice),
        rtk.unit.content_sha256
    );
}

#[test]
fn manifest_records_parse_errors_and_excluded_pages() {
    let (_dir, e) = fixture();
    let status = |p: &str| e.manifest.iter().find(|m| m.path == p).unwrap().status;
    assert_eq!(status("invalid.ts"), ParseStatus::ParseError);
    assert_eq!(status("pages/ignored.js"), ParseStatus::Excluded);
    assert_eq!(status("lib.ts"), ParseStatus::Parsed);
}

#[test]
fn installed_dependencies_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    source(dir.path(), "node_modules/x/index.js", "1");
    assert!(extract(dir.path(), "r", &[], &Default::default()).is_err());
}
