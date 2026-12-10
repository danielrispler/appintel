"""Fixtures for the labelling kit: spans, sampler, validator, agreement and the flow draw."""
import os
import sys
import unittest

BASE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path[:0] = [os.path.join(BASE, "kit"), os.path.join(BASE, "scorer")]
import agree  # noqa: E402
import completion  # noqa: E402
import draw  # noqa: E402
import ingest  # noqa: E402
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

    def test_rank_and_frozen_shrink(self):
        files = [("app/api/x%d/route.ts" % i, "") for i in range(10)] + [("server/db/q%d.ts" % i, "") for i in range(20)] + \
                [("misc/m%d.tsx" % i, "") for i in range(40)]
        rows = sample.draw("r", files)
        self.assertEqual(sorted(r["rank"] for r in rows), list(range(1, 31)))
        first4 = sorted((r["rank"], r["stratum"]) for r in rows)[:3]
        self.assertEqual([s for _, s in first4], ["next_route", "data_access", "other"])  # round-robin over strata
        small = sample.shrink({"repo": "r", "files": rows}, 15, "test")
        self.assertEqual(len(small["files"]), 15)
        self.assertEqual(sum(r["edges_and_imports"] for r in small["files"]), sample.EDGE_SUBSET)
        # (10 edge files + (n - 10) ordinary files) x 5 repositories <= 480 minutes
        self.assertEqual(sample.shrink_size(3.0, 3.0), 30)
        self.assertEqual(sample.shrink_size(5.0, 5.0), 19)
        self.assertEqual(5 * sample.repo_minutes(15, 8.0, 2.0), 450)  # Codex's case: the floor fits
        self.assertEqual(sample.shrink_size(8.0, 2.0), 18)            # 5 x (80 + 16) = 480
        self.assertEqual(sample.shrink_size(6.0, 2.0), 28)            # 5 x (60 + 36) = 480
        self.assertIsNone(sample.shrink_size(10.0, 2.0))              # 5 x (100 + 10) = 550 at the floor


def dec(i, d="accept", why="read the code"):
    return {"id": i, "decision": d, "reasoning": why}


class Agreement(unittest.TestCase):
    def setUp(self):
        u = sp(5, 23, 5, 34)
        self.base = {"kind": "fact", "repo": "chadnext", "class": "server_action", "unit": u, "needs_types": False}

    def test_facts_roster_and_finalize(self):
        a = [dict(self.base, id="a1", labeller="codex", key={"name": "updateEmail"})]
        b = [dict(self.base, id="b1", labeller="agy", key={"name": "updateEmail"}),
             dict(self.base, id="b2", labeller="agy", unit=sp(8, 13, 8, 17), key={"name": "hash"})]
        ag, adj = agree.facts(a, b)
        self.assertEqual(([r["id"] for r in ag], [r["id"] for r in adj]), (["a1"], ["b2"]))
        roster = agree.audit_roster(ag)
        self.assertEqual([r["id"] for r in roster], ["a1"])  # at least one per class
        with self.assertRaises(agree.Refused):  # the roster item has no decision
            agree.finalize(ag, adj, roster, [dec("b2", "reject")])
        acc, unres = agree.finalize(ag, adj, roster, [dec("a1"), dec("b2", "reject")])
        self.assertEqual([(r["id"], r["provenance"]) for r in acc], [("a1", "agreed-validated")])
        acc, unres = agree.finalize(ag, adj, roster, [dec("a1", "unresolved"), dec("b2", "reject")])
        self.assertEqual([r["id"] for r in unres], ["a1"])

    def test_decision_attributes_must_agree(self):
        u = sp(6, 17, 6, 38)
        call = {"kind": "fact", "repo": "ecom", "class": "outbound_call", "unit": u, "needs_types": False,
                "key": {"client": "axios", "package": "axios", "operation": "post"}}
        a = [dict(call, id="a1", attrs={"target_route": sp(1, 1, 1, 5, path="s.ts"), "method": "POST"})]
        b = [dict(call, id="b1", attrs={"target_route": "external", "method": "POST"})]
        ag, adj = agree.facts(a, b)
        self.assertEqual((ag, adj[0]["disagreement"]), ([], "attributes"))
        b = [dict(call, id="b1", needs_types=True, attrs=a[0]["attrs"])]
        self.assertEqual(agree.facts(a, b)[1][0]["disagreement"], "attributes")

    def test_every_batch_needs_its_roster(self):
        ag = [dict(self.base, id="a1", labeller="codex", key={"name": "updateEmail"}, provenance="agreed")]
        good = {"agreed": ag, "adjudicate": [], "roster": agree.audit_roster(ag)}
        acc, _ = agree.finalize_batches([good], [dec("a1")])
        self.assertEqual([r["id"] for r in acc], ["a1"])
        with self.assertRaises(agree.Refused):  # the second batch's roster is missing
            agree.finalize_batches([good, {"agreed": [dict(ag[0], id="a2")], "adjudicate": [], "roster": None}],
                                   [dec("a1"), dec("a2")])
        with self.assertRaises(agree.Refused):  # a trimmed roster
            agree.finalize_batches([dict(good, roster=[])], [dec("a1")])

    def test_escalation(self):
        rows = [dict(self.base, id="a%d" % i, labeller="codex", key={"name": "n%d" % i},
                     unit=sp(i + 1, 1, i + 1, 3)) for i in range(10)]
        ag = [dict(r, provenance="agreed") for r in rows]
        roster = agree.audit_roster(ag)
        self.assertEqual(len(roster), 2)
        with self.assertRaises(agree.Refused) as cx:
            agree.finalize(ag, [], roster, [dec(roster[0]["id"], "reject"), dec(roster[1]["id"])])
        self.assertIn("escalate", str(cx.exception))

    def test_flow_verdicts_and_blind_packets(self):
        p = flow_label(hops=[sp(7, 3, 7, 44)])
        ok = agree.flows([p], [{"id": "f1", "verdict": "flow", "hops": [sp(7, 1, 7, 5)]}])
        self.assertEqual(len(ok[0]), 1)
        bad = agree.flows([p], [{"id": "f1", "verdict": "no_flow", "hops": []}])
        self.assertEqual(bad[1][0]["disagreement"], "polarity")
        n2 = flow_label(polarity="negative", stratum="N2")
        self.assertEqual(len(agree.flows([n2], [{"id": "f1", "verdict": "transformed"}])[0]), 1)
        self.assertEqual(agree.flows([n2], [{"id": "f1", "verdict": "no_flow"}])[1][0]["disagreement"], "negative_kind")
        pk = agree.packets([p])[0]
        self.assertNotIn("polarity", pk)
        self.assertNotIn("stratum", pk)
        self.assertNotIn("hops", pk)


class Completion(unittest.TestCase):
    def test_check_and_merge(self):
        samples = {"r": {"a.ts": {"edges_and_imports": True}, "b.ts": {"edges_and_imports": False}}}
        rows = completion.roster(samples, "codex")
        self.assertEqual(len(rows), 7 + 5)  # edge classes only in the edge subset
        for r in rows:
            r.update(status="complete", count=0)
        lab = {"repo": "r", "class": "env_key", "unit": {"path": "a.ts"}}
        errs = completion.check(samples, rows, [lab])
        self.assertTrue(any("count 0 != 1" in e for e in errs))
        for r in rows:
            if (r["path"], r["class"]) == ("a.ts", "env_key"):
                r["count"] = 1
        self.assertEqual(completion.check(samples, rows, [lab]), [])
        other = [dict(r, labeller="agy") for r in rows]
        other[0]["status"] = "incomplete"
        merged = completion.merge(rows + other)
        self.assertEqual(sum(m["status"] == "complete" for m in merged), len(rows) - 1)
        self.assertTrue(all(m["status"] == "incomplete" for m in completion.merge(rows)))  # one family is never enough


class Ingest(unittest.TestCase):
    def test_snap_and_completion(self):
        root = os.path.join(FIX, "chadnext")
        src = read_source(root, F)
        self.assertEqual(ingest.snap(src, 'formData.get("email")', 7, 3), (6, 17, 6, 38))  # within +-3 lines
        self.assertIsNone(ingest.snap(src, 'formData.get("email")', 12, 1))               # too far away
        self.assertEqual(ingest.snap(src, "email", 7, 30), (7, 34, 7, 39))                # nearest occurrence
        answer = {"labels": [
            {"class": "server_action", "unit": {"path": F, "line": 5, "col": 1, "text": "updateEmail"},
             "key": {"name": "updateEmail"}, "needs_types": False},
            {"class": "env_key", "unit": {"path": F, "line": 2, "col": 1, "text": "process.env.NOPE"},
             "key": {"name": "NOPE"}, "needs_types": False}],
            "completion": [{"class": c, "status": "complete", "count": 0} for c in schema_classes()]}
        labels, rows, rejects = ingest.ingest(root, "chadnext", F, "codex", answer, True)
        self.assertEqual(labels[0]["unit"], sp(5, 23, 5, 34))
        self.assertEqual(validate.validate_fact(validate.Corpus(FIX), labels[0], {F: {"path": F, "edges_and_imports": True}}), [])
        st = {r["class"]: (r["status"], r["count"]) for r in rows}
        self.assertEqual(st["server_action"], ("complete", 1))
        self.assertEqual(st["env_key"], ("incomplete", None))  # a rejected quote makes the class incomplete
        self.assertEqual(len(rejects), 1)
        self.assertEqual(ingest.extract_json('noise {"labels": []} tail'), {"labels": []})


def schema_classes():
    from schema import FACT_CLASSES
    return FACT_CLASSES


class RosterOnly(unittest.TestCase):
    def test_pair_client_call_outside_the_sample(self):
        u = sp(2, 10, 2, 16, path="src/app/hash.ts")  # 'String', in a file outside the sample
        f = {"id": "r1", "kind": "fact", "repo": "chadnext", "labeller": "codex", "class": "outbound_call", "unit": u,
             "unit_text_sha256": sha256_text(text(u)), "needs_types": False,
             "key": {"client": "axios", "package": "axios", "operation": "post"},
             "attrs": {"target_route": sp(1, 1, 1, 5), "roster_only": True}}
        sample_ = {F: {"path": F, "edges_and_imports": True}}
        cx = validate.Corpus(FIX)
        self.assertEqual(validate.validate_fact(cx, f, sample_), [])
        unflagged = dict(f, attrs={"target_route": sp(1, 1, 1, 5)})
        self.assertTrue(any("not in the sample" in e for e in validate.validate_fact(cx, unflagged, sample_)))
        external = dict(f, attrs={"target_route": "external", "roster_only": True})
        self.assertTrue(any("internal target_route" in e for e in validate.validate_fact(cx, external, sample_)))


class Scope(unittest.TestCase):
    def test_edge_scope_is_validated(self):
        u = sp(8, 13, 8, 17)
        base = {"id": "e1", "kind": "fact", "repo": "chadnext", "labeller": "codex", "class": "call_edge", "unit": u,
                "unit_text_sha256": sha256_text(text(u)), "needs_types": False}
        sample_ = {F: {"path": F, "edges_and_imports": True}}
        cross = dict(base, key={"target": "repo:src/app/hash.ts#default"}, attrs={"edge_scope": "cross_file"})
        self.assertEqual(validate.validate_fact(validate.Corpus(FIX), cross, sample_), [])
        wrong = dict(cross, attrs={"edge_scope": "same_file"})
        self.assertTrue(any("edge_scope" in e for e in validate.validate_fact(validate.Corpus(FIX), wrong, sample_)))


class Draw(unittest.TestCase):
    def test_pairs_quota_and_provisional(self):
        alloc = {"seed": "t", "max_items_per_source_span": 2, "buckets": [
            {"split": "held_out", "polarity": "positive", "strata": ["P1"], "repos": ["chadnext"], "count": 2, "cross_file_only": True},
            {"split": "held_out", "polarity": "positive", "strata": ["X"], "repos": ["ecom"], "count": 1, "cross_file_only": False}]}
        pool = [flow_label(id="p%d" % i, cross_file=True, status="accepted",
                           sink=dict(flow_label()["sink"], span=sp(1, 1, 1, i + 2, path="src/app/hash.ts")))
                for i in range(3)]
        pool.append(flow_label(id="p9", cross_file=False, status="accepted"))
        pair = {"id": "x1", "client_call": sp(1, 1, 1, 5), "route": sp(2, 1, 2, 5),
                "route_key": {"method": "POST", "path": "/api/v1/users"}, "wire_field": "email"}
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
        hidden = ("polarity", "forbidden_spans", "required_crossings", "half", "item", "pair", "stratum")
        self.assertTrue(all(not any(h in c for h in hidden) for c in cands))
        self.assertEqual({tuple(sorted(c)) for c in cands}, {("candidate_id", "repo", "sink", "source")})
        # same endpoints, different required crossings: refuse rather than keep the first id
        cross = pool + [dict(pool[0], id="z0", required_crossings=[sp(7, 3, 7, 44)])]
        with self.assertRaises(draw.Refused):
            draw.draw(cross, alloc)
        self.assertEqual(sorted(c["candidate_id"] for c in cands), sorted(g["candidate_id"] for g in gt))
        # the same endpoints accepted with different polarity: refuse
        clash = pool + [flow_label(id="z1", polarity="negative", stratum="N3", cross_file=True, status="accepted",
                                   sink=pool[0]["sink"])]
        with self.assertRaises(draw.Refused):
            draw.draw(clash, alloc)
        # halves that disagree on the wire field: refuse
        bad_pair = [r for r in pool if r["id"] != "h2"] + [
            flow_label(id="h2", repo="ecom", stratum="X", half="server", status="accepted",
                       pair=dict(pair, wire_field="userId"), source=dict(flow_label()["source"], span=sp(2, 1, 2, 9), field="userId"))]
        with self.assertRaises(draw.Refused):
            draw.draw(bad_pair, alloc)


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
