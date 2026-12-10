"""Sandboxed synthetic coverage for patterns absent or infrequent in tuning gold."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

runner = Path(__file__).resolve().parents[4] / "methods/e2/run_t.py"
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp) / "corpus/demo"
    files = {
        "package.json": '{"workspaces":["packages/*"]}',
        "packages/lib/package.json": '{"name":"@example/lib","exports":{".":"./src.ts"}}',
        "packages/lib/src.ts": "export default function local() {}",
        "tsconfig.json": '{"compilerOptions":{"baseUrl":".","paths":{"@lib/*":["src/*"]}}}',
        "src/barrel.ts": "export {default as renamed} from '@example/lib';",
        "src/mount.ts": """import express from 'express'; import child from './router.js';
            const app = express(); const middle = express.Router();
            app.use('/v1', middle); app.use('/v2', middle); middle.use('/nested', child);""",
        "src/top.cjs": "const express=require('express'); const root=express(); const requireRouter=require('./child.cjs'); root.use('/cjs',requireRouter);",
        "src/child.cjs": "const express=require('express'); const r=express.Router(); r.get('/items', () => {}); module.exports=r;",
        "src/router.ts": """import { Router as makeRouter } from 'express';
            import { renamed as handler } from '@lib/barrel'; const router = makeRouter();
            router.post('/jobs', handler); handler(); export default router;""",
        "src/declarative.ts": """import { createApi, fetchBaseQuery } from '@reduxjs/toolkit/query/react';
            const base = createApi({baseQuery: fetchBaseQuery({baseUrl:'/v1'}), endpoints: () => ({})});
            base.injectEndpoints({endpoints: b => ({ load: b.query({query: () => ({
                url: '/jobs', method: 'POST', body: {url:'/ignore'}})}) }) });
            import {createTRPCReact} from '@trpc/react-query'; const client = createTRPCReact();
            client.work.enqueue.useMutation();""",
        "schema.prisma": "model Order {\n id Int @id\n}",
        "src/orm.ts": """import { PrismaClient as Client } from '@prisma/client';
            const db = new Client(); db.order.create({data: {}});
            const other = {order: {create() {}}}; other.order.create({});
            db.$transaction(async (tx) => { await tx.order.delete({where:{}}) });""",
        "src/client.ts": """import Stripe from 'stripe'; import axios from 'axios';
            const sdk = new Stripe(''); sdk.checkout.sessions.create({});
            const rest = axios.create(); rest.post('/v1/nested/jobs', {});
            function shadow(axios: any) { axios.post('fake') }
            const cb = fetch => fetch('fake');
            const emoji = '🚲'; process.env['QUEUE'];""",
        "src/actions.ts": """'use server'; export const run = client.schema({}).action(async () => {});""",
        "app/(public)/api/[...slug]/route.ts": "export const GET = () => true;",
        "src/bad.ts": "export const broken = ;",
        "src/pages/bad.ts": "fetch('/excluded');",
        "src/identity.ts": """export interface Shape {} export interface Shape {}
            function twice(x: string): string;
            function twice(x: string) { return x; }
            export const group = { work() { twice(''); } };""",
    }
    for path, code in files.items():
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(code)
    out = Path(tmp) / "out"
    subprocess.run([sys.executable, "-I", "-B", str(runner), str(root.parent), str(out),
                    "--repos", "demo"], check=True)
    def load(name):
        return [json.loads(l) for l in (out / "demo" / (name + ".jsonl")).read_text().splitlines()]
    facts = load("pred")
    def select(cls, path=None):
        return [r for r in facts if r["class"] == cls and (path is None or r["unit"]["path"] == path)]
    def keys(cls, key, path=None):
        return {r["key"][key] for r in select(cls, path)}
    assert keys("route_handler", "path") == {"/v1/nested/jobs", "/v2/nested/jobs", "/api/:slug*", "/cjs/items"}
    assert "repo:packages/lib/src.ts#default" in keys("import_resolution", "target", "src/router.ts")
    assert "repo:packages/lib/src.ts#local" in keys("call_edge", "target", "src/router.ts")
    assert keys("server_action","name") == {"run"}
    assert [(r["key"]["model"],r["key"]["op"]) for r in select("orm_site")] == [("Order","create"),("Order","delete")]
    assert keys("outbound_call","operation","src/declarative.ts") == {"rtk-query","trpc"}
    rtk, = (r for r in facts if r["key"].get("operation") == "rtk-query")
    assert rtk["attrs"]["method"] == "POST" and rtk["attrs"]["url_template"] == "/v1/jobs"
    clients = select("outbound_call","src/client.ts")
    assert [r["key"]["operation"] for r in clients] == ["new","checkout.sessions.create","post"]
    assert clients[-1]["attrs"]["target_route"]["path"] == "src/router.ts"
    env = select("env_key")[0]["unit"]
    assert env["sc"] == files["src/client.ts"].splitlines()[env["sl"]-1].index("process.env")+1
    status = {r["path"]: r["status"] for r in load("manifest")}
    assert status["src/bad.ts"] == "parse_error" and status["src/pages/bad.ts"] == "excluded"
    decls = load("declarations")
    assert sum(d["qualified_name"]=="Shape" for d in decls)==2
    assert {d["decl_role"] for d in decls if d["qualified_name"]=="twice"} == {"implementation","overload_signature"}
    assert any(d["qualified_name"]=="group.work" for d in decls)
    print("Synthetic T checks passed.")
