"""Create source-only fixtures and exercise X through its public launcher on macOS."""
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

ARM = Path(__file__).resolve().parents[1]

with TemporaryDirectory(prefix="appintel-x-") as tmp:
    base = Path(tmp)
    repo = base / "corpus" / "fixture"
    def source(path, text):
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    source("package.json", json.dumps({
        "workspaces": ["packages/*"],
        "dependencies": {p: "*" for p in ("express", "stripe", "@reduxjs/toolkit", "@trpc/client", "@prisma/client", "drizzle-orm")}
    }))
    source("tsconfig.json", '{"compilerOptions":{"baseUrl":".","paths":{"~/*":["src/*"]}}}')
    source("packages/p/package.json", '{"name":"@fixture/records","exports":{"./logic":"./logic.ts"}}')
    source("packages/p/logic.ts", 'export default function convert() { return 1; }')
    source("src/barrel.ts", 'export {default as transform} from "@fixture/records/logic";')
    source("src/entry.ts", '''import {transform as execute} from "~/barrel.js";
import * as ns from "src/barrel";
const unicode = "🧪"; execute(); ns.transform();
async function later() { const {transform: op} = await import("./barrel"); op(); }
export const [leftPart, rightPart] = [1, 2];
''')
    source("v1.cjs", '''const {Router} = require("express");
const local = Router();
local.post("/x", () => {});
module.exports = local;
''')
    source("v2.mjs", '''import {Router} from "express";
export const child = Router();
child.post("/y", () => {});
''')
    source("server.js", '''import express from "express";
import {child} from "./v2.mjs";
const server = express();
server.use("/first", child);
server.use("/second", child);
const old = require("./v1.cjs");
server.use("/legacy", old);
''')
    source("app/(grp)/x/[id]/route.ts", '''const handle = () => {};
export {handle as GET};
''')
    source("actions.ts", '''"use server";
declare function wrap(f: () => Promise<void>): () => Promise<void>;
export const persist = wrap(async () => {});
''')
    source("schema.prisma", 'model Record {\n id Int @id\n}\n')
    source("lib.ts", '''import {PrismaClient} from "@prisma/client";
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
''')
    source("clients.ts", '''import {createApi, fetchBaseQuery} from "@reduxjs/toolkit/query/react";
import {createTRPCClient} from "@trpc/client";
export const slice = createApi({
  baseQuery: fetchBaseQuery({baseUrl: "/first"}),
  endpoints: b => ({ save: b.mutation({query: item => ({url: "/y", body: item, method: "POST"})}) })
});
const client = createTRPCClient({});
client.records.load.query();
''')
    source("invalid.ts", "const unfinished =")
    source("pages/ignored.js", 'fetch("/ignored");')

    out = base / "result"
    subprocess.run([ARM / "run.sh", repo.parent, out, repo.name], check=True)
    rows = [json.loads(s) for s in (out / "pred.jsonl").read_text().splitlines()]
    def facts(cls):
        return [r for r in rows if r["class"] == cls]
    def values(cls, key):
        return {r["key"][key] for r in facts(cls)}
    assert values("route_handler", "path") == {"/legacy/x","/first/y", "/second/y", "/x/:id"}, facts("route_handler")
    assert values("server_action", "name") == {"persist"}
    assert values("orm_site", "model") == {"Record", "record_rows"}
    assert values("env_key", "name") == {"ACCESS_KEY", "PUBLIC_NAME"}
    assert values("outbound_call", "operation") == {"", "new", "checkout.sessions.create", "rtk-query", "trpc"}
    assert sum(r["key"]["operation"] == "" for r in facts("outbound_call")) == 1
    check = next(r for r in facts("outbound_call") if r["key"]["operation"] == "rtk-query")
    assert check["attrs"]["method"] == "POST" and check["attrs"]["url_template"] == "/first/y"
    assert check["attrs"]["target_route"]["path"] == "v2.mjs"
    assert any(r["key"]["package"] == "unresolved" for r in facts("outbound_call"))
    assert "repo:packages/p/logic.ts#default" in values("import_resolution", "target")
    edges = [r for r in facts("call_edge") if r["key"]["target"] == "repo:packages/p/logic.ts#convert"]
    assert len(edges) == 3, edges
    assert any(r["unit"]["sl"] == 3 and r["unit"]["sc"] == 22 for r in edges), edges
    statuses = {x["path"]: x["status"] for x in map(json.loads, (out / "manifest.jsonl").read_text().splitlines())}
    assert statuses["invalid.ts"] == "parse_error" and statuses["pages/ignored.js"] == "excluded"
    defs = [json.loads(s) for s in (out / "declarations.jsonl").read_text().splitlines()]
    elements = [d["span"] for d in defs if d["qualified_name"] in {"leftPart", "rightPart"}]
    assert len(elements) == 2 and elements[0] != elements[1]
    print("X smoke fixture passed")
