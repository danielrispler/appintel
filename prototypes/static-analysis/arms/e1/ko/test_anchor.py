"""Anchored rules on synthetic code, one case per endpoint form the segment plans contain.

usage: test_anchor.py OPENGREP_BINARY
"""
import os
import sys
import tempfile
from pathlib import Path

ENGINE = Path(sys.argv.pop(1)).resolve(strict=True)
sys.path.insert(0, str(Path(__file__).resolve().parent))
from run import anchored_rule, o1
import json

# (source text, sink text, code, expected). The source is the first occurrence, the sink the last.
CASES = [
    ("a: string", "a", "function f(a: string) { g(a) }", True),
    ("a: string", "a", "function f(a: string) { g({ to: 1, a }) }", True),
    ("a: string", "{ to: a }", "function f(a: string) { g({ to: a }) }", True),
    ("a: string", "`x/${a}`", "function f(a: string) { g(`x/${a}`, 1) }", True),
    ("a: string", "a", "function f(b, a: string) { const é = 'é'; g(é, a) }", True),
    ("a?: R<string, string>", "a", "function f(b: string, a?: R<string, string>) { g({ a }) }", True),
    ("c: M", "to", "function f(c: M) { const { to } = c; g({ to, x: 1 }) }", True),
    ("s.user.id", "s.user.id", "function f(s) { g(s.user.id) }", True),
    ("s.user.id", "{ u: s.user.id }", "function f(s) { g({ u: s.user.id }) }", True),
    ("await r.json()", "email", "async function f(r) { const { email } = await r.json(); g(email) }", True),
    ("a: string", "b", "function f(a: string, b: string) { g(a, b) }", False),
    ("a: string", "'x'", "function f(a: string) { g(a, 'x') }", False),
    ("a: string", "h", "import b from 'bcryptjs'; async function f(a: string) { const h = await b.hash(a, 10); g(h) }", False),
]


def main():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp).resolve()
        folder = tmp / "corpus/codu"
        folder.mkdir(parents=True)
        queries = []
        for i, (source, sink, code, _) in enumerate(CASES):
            (folder / f"c{i}.ts").write_text("// é\n" + code + "\n")

            def end(at, text):
                return {"kind": "x", "span": {"path": f"c{i}.ts", "sl": 2, "sc": at + 1, "el": 2, "ec": at + 1 + len(text)}}
            queries.append({"candidate_id": f"c{i}", "repo": "codu", "source": end(code.index(source), source),
                            "sink": end(code.rindex(sink), sink)})
        rulefile = tmp / "rules.json"
        rulefile.write_text(json.dumps({"rules": [anchored_rule(q, folder) for q in queries]}))
        env = {"PATH": "/usr/bin:/bin", "HOME": str(tmp), "TMPDIR": str(tmp)}
        result = o1.scan(tmp / "corpus", "codu", tmp / "out", ENGINE, rulefile, env, queries)
        wrong = [(CASES[i], o1.answer(q, result, folder)) for i, q in enumerate(queries)
                 if (o1.answer(q, result, folder)["outcome"] == "confirmed") != CASES[i][3]]
        for case in wrong:
            print(case)
        assert not wrong, f"{len(wrong)} of {len(CASES)} cases differ"
        print(len(CASES), "cases pass")


if __name__ == "__main__":
    main()
