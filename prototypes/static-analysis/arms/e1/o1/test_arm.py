"""Exercise the frozen native rules, trace coordinates and unknown outcomes under Seatbelt."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from run import answer, steps
from common import read_jsonl, write_jsonl


def span(path, line, text, needle):
    start = text.index(needle) + 1
    return {"path": path, "sl": line, "sc": start, "el": line, "ec": start + len(needle)}


class Arm(unittest.TestCase):
    def test_order_of_source_and_sink_calls(self):
        def n(kind, children=()):
            return {"kind": kind, "children": children}
        source = n("source_in_call", [n("source_in_call", [n("source"), n("return")]), n("return")])
        sink = n("sink_in_call", [n("parameter"), n("sink")])
        kinds = [step["kind"] for step in steps([source, n("through_call", [n("through")]), sink])]
        self.assertEqual(kinds, ["source", "return", "source_in_call", "return", "source_in_call",
                                 "through_call", "through", "sink_in_call", "parameter", "sink"])

    def test_unknown_reasons(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a.ts").write_text("variable\n")
            s = {"span": span("a.ts", 1, "variable", "variable")}
            c = {"candidate_id": "c", "source": s, "sink": s}
            for state, failures, global_reason, expected in [
                    ({}, {}, None, "missing_anchor"), ({"a.ts": "not_seen"}, {}, None, "skipped"),
                    ({"a.ts": "parsed"}, {}, "bound_hit", "bound_hit"),
                    ({"a.ts": "parsed"}, {"a.ts": "timeout"}, None, "timeout")]:
                self.assertEqual(answer(c, ([], state, failures, global_reason), root)["unknown_reason"], expected)

    def test_engine(self):
        # Each helper is a separate static fixture. The value sent to console is
        # the candidate's sink. The fixture code is never executed.
        cases = [
            ("", "s", True),
            ('import b from "bcryptjs";', "await b.hash(s, 10)", False),
            ('import {hash as h} from "bcryptjs";', "await h(s, 10)", False),
            ('import {v5 as v} from "uuid";', 'v(s, "namespace")', False),
            ('import {v5 as v} from "uuid";', 'v("name", s)', True),
            ('import clean from "sanitize-html";', "clean(s)", False),
            ("", "await globalThis.crypto.subtle.encrypt(algorithm, key, s)", False),
            ("", "other.hash(s, 10)", True),
            ("", "[s].slice(0, 4)", True),
            ("", "s.slice(0, 4)", False),
            ("", "s.substring(0, s.length)", True),
            ('import lib from "bcryptjs";', "lib.hash(s, 10)", True),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            folder = tmp / "corpus/codu"
            folder.mkdir(parents=True)
            candidates = []
            for i, (imports, expr, _) in enumerate(cases):
                file = f"sample{i}.ts"
                lines = [imports, "export async function POST(req: Request) {",
                         "  const s: string = await req.json();",
                         ("  const lib = other; " if "lib.hash" in expr else "") + f"  const value = {expr};",
                         '  const a = "🌱"; console.log({field: value});', "}"]
                (folder / file).write_text("\n".join(lines))
                candidates.append({"candidate_id": str(i), "repo": "codu",
                                   "source": {"span": span(file, 3, lines[2], "await req.json()")},
                                   "sink": {"span": span(file, 5, lines[4], "value")}})
            write_jsonl(tmp / "candidates.jsonl", candidates)
            subprocess.run([HERE / "run.sh", tmp / "corpus", tmp / "candidates.jsonl", tmp / "out"],
                           check=True, stdout=subprocess.DEVNULL)
            rows = read_jsonl(tmp / "out/rows.jsonl")
            self.assertEqual([r["outcome"] for r in rows],
                             ["confirmed" if ok else "not_confirmed" for _, _, ok in cases])


if __name__ == "__main__":
    unittest.main()
