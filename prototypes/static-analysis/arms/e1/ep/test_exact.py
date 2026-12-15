"""External-response handling on synthetic code. usage: test_exact.py OPENGREP_BINARY"""
import json
import sys
import tempfile
from pathlib import Path

ENGINE = Path(sys.argv[1]).resolve(strict=True)
sys.path.insert(0, str(Path(__file__).resolve().parent))
from exact import ko, ruleset

# (name, code, expected without handling, expected with it). Source: first `e: string`. Sink: the last `S(...)` argument.
CASES = [
    ("fetch response, awaited twice", "async function f(e: string) { const r = await fetch(`/u/${e}`); const d: T = await r.json(); const i = d.data.id; S(i) }", True, False),
    ("fetch response, then chain", "async function f(e: string) { const i = await fetch('/u/' + e).then((r) => r.json()); S(i) }", None, False),
    ("fetch response, destructured", "async function f(e: string) { const { id } = await (await fetch('/u', { body: JSON.stringify({ e }) })).json(); S(id) }", True, False),
    ("globalThis.fetch response", "async function f(e: string) { const r = await globalThis.fetch(e); S(r.status) }", True, False),
    ("axios method response", "import axios from 'axios'; async function f(e: string) { const { data } = await axios.post('/u', { e }); S(data.id) }", True, False),
    ("axios call response", "import http from 'axios'; async function f(e: string) { const r = await http({ data: e }); S(r.data) }", True, False),
    ("prisma read", "async function f(e: string) { const u = await prisma.user.findUnique({ where: { email: e } }); S(u.id) }", True, False),
    ("drizzle query read", "async function f(e: string) { const u = await ctx.db.query.user.findFirst({ where: eq(user.email, e) }); S(u.id) }", True, False),
    ("value after a fetch that used it", "async function f(e: string) { const r = await fetch('/u', { body: e }); if (r.ok) S(e) }", True, True),
    ("value after a read that used it", "async function f(e: string) { const u = await prisma.user.findUnique({ where: { email: e } }); if (!u) S({ to: e }) }", True, True),
    ("value beside a response", "async function f(e: string) { const r = await fetch('/u/' + e); const d = await r.json(); S({ id: d.id, to: e }) }", True, True),
    ("value through a pure call", "async function f(e: string) { const x = encodeURIComponent(e); S(x) }", True, True),
    ("value through zod", "async function f(e: string) { const x = schema.parse({ e }); S(x.e) }", True, True),
    ("sink is the fetch argument", "async function f(e: string) { await S(JSON.stringify({ e })) }", True, True),
    ("own function named like a client method", "import axios from 'axios'; const id = (x) => x; async function f(e: string) { S(id(e)) }", True, True),
]


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp).resolve()
        folder = tmp / "corpus/codu"
        folder.mkdir(parents=True)
        queries = []
        for i, (_, code, _, _) in enumerate(CASES):
            code = code.replace("S(", "fetch(" if "fetch argument" in CASES[i][0] else "sink(")
            (folder / f"c{i}.ts").write_text(code + "\n")
            a = code.index("e: string")
            b = code.rindex("fetch(" if "fetch argument" in CASES[i][0] else "sink(")
            b = code.index("(", b) + 1
            depth, e = 1, b
            while depth:
                depth += {"(": 1, ")": -1}.get(code[e], 0)
                e += 1
            end = lambda lo, hi: {"kind": "x", "span": {"path": f"c{i}.ts", "sl": 1, "sc": lo + 1, "el": 1, "ec": hi + 1}}
            queries.append({"candidate_id": f"c{i}", "repo": "codu", "source": end(a, a + 9), "sink": end(b, e - 1)})
        env = {"PATH": "/usr/bin:/bin", "HOME": str(tmp), "TMPDIR": str(tmp)}
        bad = 0
        for responses in (False, True):
            rulefile = tmp / f"r{responses}.json"
            rulefile.write_text(json.dumps(ruleset(queries, folder, responses)))
            result = ko.o1.scan(tmp / "corpus", "codu", tmp / f"out{responses}", ENGINE, rulefile, env, queries)
            for case, q in zip(CASES, queries):
                want, got = case[2 + responses], ko.o1.answer(q, result, folder)["outcome"] == "confirmed"
                if want is not None and want != got:
                    bad += 1
                    print("handling" if responses else "plain", case[0], "expected", want, "got", got)
        assert not bad, f"{bad} differ"
        print(len(CASES), "cases pass")


if __name__ == "__main__":
    main()
