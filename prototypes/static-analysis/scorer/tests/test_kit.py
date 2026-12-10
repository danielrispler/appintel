"""Fixtures for the labelling kit: spans, sampler, validator, agreement and the flow draw."""
import os
import sys
import unittest

BASE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path[:0] = [os.path.join(BASE, "kit"), os.path.join(BASE, "scorer")]
import agree  # noqa: E402
import draw  # noqa: E402
import sample  # noqa: E402
import validate  # noqa: E402
from common import load_json, read_source, sha256_text, span_text  # noqa: E402

FIX = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixture_corpus")
F = "src/app/actions.ts"


def sp(sl, sc, el, ec, path=F):
    return {"path": path, "sl": sl, "sc": sc, "el": el, "ec": ec}


def text(s):
    return span_text(read_source(os.path.join(FIX, "chadnext"), s["path"]), s)


class Spans(unittest.TestCase):
    def test_coordinates(self):
        self.assertEqual(text(sp(6, 17, 6, 38)), 'formData.get("email")')
        self.assertEqual(text(sp(7, 34, 7, 39)), "email")
        self.assertEqual(text(sp(5, 23, 5, 34)), "updateEmail")
        self.assertEqual(text(sp(5, 1, 6, 8)), "export async function updateEmail(formData: FormData) {\n  const")
        self.assertIsNone(text(sp(99, 1, 99, 2)))


def flow_label(**over):
    src, snk = sp(6, 17, 6, 38), sp(7, 34, 7, 39)
    lab = {"id": "f1", "kind": "flow", "repo": "chadnext", "labeller": "codex", "polarity": "positive", "stratum": "P1",
           "source": {"kind": "expression", "span": src, "text_sha256": sha256_text(text(src)), "field": "email",
                      "expr": 'formData.get("email")'},
           "sink": {"kind": "argument_property", "span": snk, "text_sha256": sha256_text(text(snk)), "field": "email",
                    "callee": "db.user.update"},
           "allowed_transformation": "unchanged", "forbidden_spans": [], "required_crossings": [], "hops": [],
           "reason": "", "reason_spans": [], "cross_file": False, "intra_function": True}
    lab.update(over)
    return lab


class Validator(unittest.TestCase):
    def setUp(self):
        self.cx = validate.Corpus(FIX)
        self.sample = {F: {"path": F, "stratum": "server_action", "edges_and_imports": True}}

    def test_good_flow(self):
        self.assertEqual(validate.validate_flow(self.cx, flow_label()), [])

    def test_bad_hash_and_flags(self):
        lab = flow_label(cross_file=True)
        lab["sink"] = dict(lab["sink"], text_sha256="0" * 64)
        errs = validate.validate_flow(self.cx, lab)
        self.assertTrue(any("hash mismatch" in e for e in errs))
        self.assertTrue(any("cross_file" in e for e in errs))

    def test_negative_needs_reason(self):
        errs = validate.validate_flow(self.cx, flow_label(polarity="negative", stratum="N2"))
        self.assertTrue(any("reason" in e for e in errs))

    def test_fact_checks(self):
        u = sp(5, 23, 5, 34)
        good = {"id": "a1", "kind": "fact", "repo": "chadnext", "labeller": "agy", "class": "server_action", "unit": u,
                "unit_text_sha256": sha256_text(text(u)), "key": {"name": "updateEmail"}, "needs_types": False}
        self.assertEqual(validate.validate_fact(self.cx, good, self.sample), [])
        wrong = dict(good, key={"name": "update"})
        self.assertTrue(validate.validate_fact(self.cx, wrong, self.sample))
        imp_unit = sp(3, 8, 3, 12)
        imp = dict(good, **{"class": "import_resolution", "unit": imp_unit, "unit_text_sha256": sha256_text(text(imp_unit)),
                            "key": {"target": "repo:src/app/hash.ts#default"}})
        self.assertEqual(validate.validate_fact(self.cx, imp, self.sample), [])
        missing = dict(imp, key={"target": "repo:src/app/hash.ts#nothere"})
        self.assertTrue(any("not found" in e for e in validate.validate_fact(self.cx, missing, self.sample)))
        outside = {"src/other.ts": {"path": "src/other.ts", "edges_and_imports": True}}
        self.assertTrue(any("not in the sample" in e for e in validate.validate_fact(self.cx, good, outside)))


class Sampler(unittest.TestCase):
    def test_strata_quotas_and_determinism(self):
        files = [("app/api/x%d/route.ts" % i, "") for i in range(10)] + \
                [("lib/act%d.ts" % i, "// c\n'use server';\n") for i in range(3)] + \
                [("server/db/q%d.ts" % i, "") for i in range(20)] + [("misc/m%d.tsx" % i, "") for i in range(40)]
        a, b = sample.draw("r", files), sample.draw("r", files)
        self.assertEqual(a, b)
        self.assertEqual(len(a), sample.SAMPLE_SIZE)
        count = lambda s: sum(1 for r in a if r["stratum"] == s)  # noqa: E731
        self.assertEqual((count("next_route"), count("server_action"), count("data_access")), (4, 3, 6))
        self.assertEqual(count("other"), sample.SAMPLE_SIZE - 13)
        self.assertEqual(sum(r["edges_and_imports"] for r in a), sample.EDGE_SUBSET)

    def test_short_repo_takes_everything(self):
        files = [("x%d.ts" % i, "") for i in range(7)]
        self.assertEqual(len(sample.draw("r", files)), 7)


class Agreement(unittest.TestCase):
    def test_facts_and_finalize(self):
        u = sp(5, 23, 5, 34)
        base = {"kind": "fact", "repo": "chadnext", "class": "server_action", "unit": u, "needs_types": False}
        a = [dict(base, id="a1", labeller="codex", key={"name": "updateEmail"})]
        b = [dict(base, id="b1", labeller="agy", key={"name": "updateEmail"}),
             dict(base, id="b2", labeller="agy", unit=sp(8, 13, 8, 17), key={"name": "hash"})]
        ag, adj = agree.facts(a, b)
        self.assertEqual([r["id"] for r in ag], ["a1"])
        self.assertEqual([r["id"] for r in adj], ["b2"])
        acc, unres, esc = agree.finalize(ag, [{"id": "b2", "decision": "reject", "reasoning": "not exported"}], adj)
        self.assertEqual([(r["id"], r["provenance"]) for r in acc], [("a1", "agreed-unreviewed")])
        acc, unres, esc = agree.finalize(ag, [{"id": "a1", "decision": "unresolved", "reasoning": "x"},
                                              {"id": "b2", "decision": "reject", "reasoning": "y"}], adj)
        self.assertEqual(([r["id"] for r in unres], esc), (["a1"], []))

    def test_flow_verdicts_and_blind_packets(self):
        p = flow_label(hops=[sp(7, 3, 7, 44)])
        ok = agree.flows([p], [{"id": "f1", "verdict": "flow", "hops": [sp(7, 1, 7, 5)]}])
        self.assertEqual(len(ok[0]), 1)
        bad = agree.flows([p], [{"id": "f1", "verdict": "no_flow", "hops": []}])
        self.assertEqual(bad[1][0]["disagreement"], "polarity")
        pk = agree.packets([p])[0]
        self.assertNotIn("polarity", pk)
        self.assertNotIn("stratum", pk)
        self.assertNotIn("hops", pk)


class Draw(unittest.TestCase):
    def test_pairs_quota_and_provisional(self):
        alloc = {"seed": "t", "max_items_per_source_span": 2, "buckets": [
            {"split": "held_out", "polarity": "positive", "strata": ["P1"], "repos": ["chadnext"], "count": 2, "cross_file_only": True},
            {"split": "held_out", "polarity": "positive", "strata": ["X"], "repos": ["ecom"], "count": 1, "cross_file_only": False}]}
        pool = [flow_label(id="p%d" % i, cross_file=True, status="accepted",
                           sink=dict(flow_label()["sink"], span=sp(1, 1, 1, i + 2, path="src/app/hash.ts")))
                for i in range(3)]
        pool.append(flow_label(id="p9", cross_file=False, status="accepted"))
        pair = {"id": "x1", "client_call": sp(1, 1, 1, 5), "route": sp(2, 1, 2, 5)}
        pool += [flow_label(id="h1", repo="ecom", stratum="X", half="client", pair=pair, status="accepted"),
                 flow_label(id="h2", repo="ecom", stratum="X", half="server", pair=pair, status="accepted",
                            source=dict(flow_label()["source"], span=sp(2, 1, 2, 9)))]
        chosen, rep = draw.draw(pool, alloc)
        ids = sorted(r["id"] for r in chosen)
        self.assertEqual(len([i for i in ids if i.startswith("p")]), 2)  # capped at 2 per source span
        self.assertNotIn("p9", ids)  # not cross-file
        self.assertIn("h1", ids)
        self.assertIn("h2", ids)
        self.assertEqual(rep["provisional_strata"], [])
        gt, cands = draw.candidates_for(chosen, "held_out", "t")
        self.assertTrue(all("polarity" not in c and "forbidden_spans" not in c for c in cands))
        self.assertEqual(sorted(c["candidate_id"] for c in cands), sorted(g["candidate_id"] for g in gt))


class Lock(unittest.TestCase):
    def test_lock_and_allocation_are_consistent(self):
        lk = load_json(os.path.join(BASE, "corpus.json"))
        names = {r["name"]: r["split"] for r in lk["repos"]}
        alloc = load_json(os.path.join(BASE, "labelling", "allocation.json"))
        for b in alloc["buckets"]:
            for r in b["repos"] or []:
                self.assertEqual(names[r], b["split"])
        held = [b for b in alloc["buckets"] if b["split"] == "held_out" and not b.get("optional")]
        pos = sum(b["count"] for b in held if b["polarity"] == "positive" and b["strata"] != ["X"])
        neg = sum(b["count"] for b in held if b["polarity"] == "negative")
        xf = sum(b["count"] for b in held if b["polarity"] == "positive" and b["cross_file_only"])
        self.assertEqual((pos, neg), (30, 20))
        self.assertGreaterEqual(xf / pos, 0.40)


if __name__ == "__main__":
    unittest.main()
