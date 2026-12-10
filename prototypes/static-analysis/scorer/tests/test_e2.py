"""R2 fixtures for the E2 scorer, HTTP stitch scorer, identity check and E2 selection."""
import json
import os
import sys
import unittest

BASE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path[:0] = [os.path.join(BASE, "kit"), os.path.join(BASE, "scorer")]
import decide  # noqa: E402
import e2  # noqa: E402
import identity  # noqa: E402
import stitch  # noqa: E402


def sp(path, sl, sc, el, ec):
    return {"path": path, "sl": sl, "sc": sc, "el": el, "ec": ec}


def fact(cls, unit, needs_types=False, repo="r", status="accepted", attrs=None, **key):
    return {"repo": repo, "class": cls, "unit": unit, "key": key, "needs_types": needs_types,
            "status": status, "attrs": attrs or {}}


SAMPLE = {"r": {"a.ts": {"path": "a.ts", "edges_and_imports": True},
                "b.ts": {"path": "b.ts", "edges_and_imports": False}}}


def cls_result(res, cls):
    c = res["classes"][cls]
    return (c["matched"], c["pred"], c["gold"])


class Matching(unittest.TestCase):
    def test_same_line_siblings_need_two_predictions(self):
        g = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A"), fact("env_key", sp("a.ts", 3, 20, 3, 36), name="A")]
        p = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        self.assertEqual(cls_result(e2.score(g, p, SAMPLE), "env_key"), (1, 1, 2))

    def test_duplicate_prediction_matches_once(self):
        g = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        p = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A"), fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        r = e2.score(g, p, SAMPLE)["classes"]["env_key"]
        self.assertEqual((r["matched"], r["pred"]), (1, 2))
        self.assertEqual(r["precision"]["rate"], 0.5)

    def test_renamed_default_import(self):
        unit = sp("a.ts", 1, 8, 1, 11)
        g = [fact("import_resolution", unit, target="repo:lib/x.ts#default")]
        wrong = [fact("import_resolution", unit, target="repo:lib/x.ts#Foo")]
        right = [fact("import_resolution", unit, target="repo:lib/x.ts#default")]
        self.assertEqual(cls_result(e2.score(g, wrong, SAMPLE), "import_resolution"), (0, 1, 1))
        self.assertEqual(cls_result(e2.score(g, right, SAMPLE), "import_resolution"), (1, 1, 1))

    def test_router_mounted_at_two_prefixes(self):
        u = sp("a.ts", 9, 1, 9, 11)
        g = [fact("route_handler", u, framework="express", method="GET", path="/api/v1/users"),
             fact("route_handler", u, framework="express", method="GET", path="/admin/users")]
        p = [fact("route_handler", u, framework="express", method="GET", path="/admin/users"),
             fact("route_handler", u, framework="express", method="GET", path="/api/v1/users")]
        self.assertEqual(cls_result(e2.score(g, p, SAMPLE), "route_handler"), (2, 2, 2))

    def test_case_is_preserved(self):
        u = sp("a.ts", 5, 1, 5, 19)
        g = [fact("orm_site", u, orm="prisma", model="User", op="create")]
        p = [fact("orm_site", u, orm="prisma", model="user", op="create")]
        self.assertEqual(cls_result(e2.score(g, p, SAMPLE), "orm_site"), (0, 1, 1))

    def test_unresolved_on_either_side(self):
        u = sp("a.ts", 7, 1, 7, 9)
        g = [fact("call_edge", u, target="unresolved"), fact("call_edge", sp("a.ts", 8, 1, 8, 4), target="repo:a.ts#f")]
        p = [fact("call_edge", u, target="repo:a.ts#g"), fact("call_edge", sp("a.ts", 8, 1, 8, 4), target="unresolved")]
        r = e2.score(g, p, SAMPLE)["classes"]["call_edge"]
        self.assertEqual((r["matched"], r["gold"], r["gold_unresolved"], r["pred"], r["pred_unresolved"]), (0, 1, 1, 1, 1))

    def test_zero_denominators(self):
        g = [fact("server_action", sp("a.ts", 2, 14, 2, 20), name="update")]
        r = e2.score(g, [], SAMPLE)["classes"]
        self.assertIsNone(r["server_action"]["precision"]["rate"])
        self.assertIsNone(r["outbound_call"]["recall"]["rate"])

    def test_sample_and_edge_subset_filters(self):
        g = [fact("call_edge", sp("b.ts", 1, 1, 1, 3), target="repo:a.ts#f")]
        p = [fact("call_edge", sp("b.ts", 1, 1, 1, 3), target="repo:a.ts#f"),
             fact("env_key", sp("c.ts", 1, 1, 1, 9), name="X")]
        r = e2.score(g, p, SAMPLE)["classes"]
        self.assertEqual((r["call_edge"]["gold"], r["call_edge"]["pred"], r["env_key"]["pred"]), (0, 0, 0))

    def test_needs_types_subset_and_not_parsed(self):
        g = [fact("outbound_call", sp("a.ts", 4, 1, 4, 30), needs_types=True, client="sdk", package="stripe",
                  operation="customers.create")]
        p = [fact("outbound_call", sp("a.ts", 4, 1, 4, 30), client="sdk", package="stripe", operation="customers.create")]
        r = e2.score(g, p, SAMPLE, manifest=[{"repo": "r", "path": "a.ts", "status": "parsed"}])
        self.assertEqual(r["classes"]["outbound_call"]["types_recall"]["rate"], 1.0)
        self.assertEqual(r["not_parsed_sample_files"], ["r:b.ts"])

    def test_fetch_has_empty_package_and_operation(self):
        u = sp("a.ts", 6, 1, 6, 6)
        g = [fact("outbound_call", u, client="fetch", package="", operation="")]
        self.assertEqual(cls_result(e2.score(g, list(g), SAMPLE), "outbound_call"), (1, 1, 1))


class Stitch(unittest.TestCase):
    def setUp(self):
        self.route_a, self.route_b = sp("server/r.ts", 10, 1, 10, 12), sp("server/r.ts", 20, 1, 20, 12)
        self.call1, self.call2, self.call3 = sp("client/x.ts", 5, 3, 5, 13), sp("client/x.ts", 9, 3, 9, 13), sp("client/y.ts", 2, 3, 2, 8)
        self.gold = [
            fact("outbound_call", self.call1, repo="ecom", attrs={"target_route": self.route_a}, client="axios", package="axios", operation="post"),
            fact("outbound_call", self.call2, repo="ecom", attrs={"target_route": self.route_b}, client="axios", package="axios", operation="get"),
            fact("outbound_call", self.call3, repo="ecom", attrs={"target_route": "external"}, client="fetch", package="", operation=""),
        ]

    def test_false_stitch_and_duplicates(self):
        pred = [{"client_unit": self.call1, "route_unit": self.route_a},   # correct
                {"client_unit": self.call1, "route_unit": self.route_a},   # duplicate: false
                {"client_unit": self.call2, "route_unit": self.route_a},   # wrong route: false
                {"client_unit": self.call3, "route_unit": self.route_b},   # external call stitched: false
                {"client_unit": sp("client/z.ts", 1, 1, 1, 5), "route_unit": self.route_b}]  # outside sample
        r = stitch.score_pairs(self.gold, "ecom", pred)
        self.assertEqual((r["pair_precision"]["k"], r["pair_precision"]["n"]), (1, 4))
        self.assertEqual((r["pair_recall"]["k"], r["pair_recall"]["n"]), (1, 2))
        self.assertEqual((r["false_stitches"], r["ignored_predictions"]), (3, 1))

    def test_end_to_end_needs_both_halves_and_the_pair(self):
        pair = {"id": "x1", "client_call": self.call1, "route": self.route_a}
        halves = [{"candidate_id": "c1", "half": "client", "pair": pair, "status": "accepted"},
                  {"candidate_id": "c2", "half": "server", "pair": pair, "status": "accepted"}]
        pred = [{"client_unit": self.call1, "route_unit": self.route_a}]
        self.assertEqual(stitch.end_to_end(halves, {"c1": "credited", "c2": "credited"}, pred)["k"], 1)
        self.assertEqual(stitch.end_to_end(halves, {"c1": "credited", "c2": "missed"}, pred)["k"], 0)
        self.assertEqual(stitch.end_to_end(halves, {"c1": "credited", "c2": "credited"}, [])["k"], 0)


class Identity(unittest.TestCase):
    def test_overloads_merges_and_collisions(self):
        d = lambda sl, qn, kind, role="implementation": {"repo": "r", "span": sp("a.ts", sl, 1, sl, 20),  # noqa: E731
                                                       "qualified_name": qn, "kind": kind, "receiver": "", "decl_role": role}
        decls = [d(1, "f", "function", "overload_signature"), d(2, "f", "function", "overload_signature"), d(3, "f", "function"),
                 d(10, "Opts", "interface", "declaration"), d(20, "Opts", "interface", "declaration"),
                 d(30, "<anon>", "function"), d(40, "<anon>", "function"), d(40, "<anon>", "function")]
        r = identity.check(decls)
        self.assertEqual(r["emitted_definitions"], 5)  # f, Opts x2, anon x2 (duplicate span collapsed)
        self.assertEqual(r["merged_declarations"], 2)
        self.assertEqual((r["collision_rate"]["k"], r["collision_rate"]["n"]), (2, 5))


class SelectE2(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(BASE, "config", "e2.json"), encoding="utf-8") as f:
            self.cfg = json.load(f)

    def _scores(self, spec):
        """spec: {class: (matched, pred, gold)}; other classes get 0/0/25 (fails)."""
        out = {"classes": {}}
        for cls in self.cfg["classes"]:
            m, p, g = spec.get(cls, (0, 0, 25))
            out["classes"][cls] = {"matched": m, "pred": p, "gold": g}
        return out

    def test_cheapest_covering_combination(self):
        good = (23, 24, 25)
        scores = {"X": self._scores({"route_handler": good, "env_key": good}),
                  "T": self._scores({"route_handler": good}),
                  "X+C6": self._scores({"route_handler": good, "env_key": good, "call_edge": good})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["selected"], "X+C6")
        self.assertEqual(d["per_class"]["call_edge"], "supported by X+C6")

    def test_no_cover_most_classes_then_cost(self):
        good = (23, 24, 25)
        scores = {"X": self._scores({"route_handler": good, "env_key": good}),
                  "X+C6": self._scores({"call_edge": good, "orm_site": good})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["selected"], "X")
        self.assertEqual(d["per_class"]["call_edge"], "achievable only with X+C6")
        self.assertEqual(d["per_class"]["server_action"], "partial")

    def test_insufficient_and_partial(self):
        scores = {"X": self._scores({"server_action": (10, 10, 12)})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["per_class"]["server_action"], "insufficient (provisional)")
        self.assertEqual(d["per_class"]["route_handler"], "partial")
        self.assertTrue(d["structural_route_to_80"])


if __name__ == "__main__":
    unittest.main()
