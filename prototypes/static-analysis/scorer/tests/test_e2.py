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
from schema import FACT_CLASSES, EDGE_CLASSES  # noqa: E402


def sp(path, sl, sc, el, ec):
    return {"path": path, "sl": sl, "sc": sc, "el": el, "ec": ec}


def fact(cls, unit, needs_types=False, repo="r", status="accepted", attrs=None, **key):
    return {"repo": repo, "class": cls, "unit": unit, "key": key, "needs_types": needs_types,
            "status": status, "attrs": attrs or {}}


SAMPLE = {"r": {"a.ts": {"path": "a.ts", "edges_and_imports": True},
                "b.ts": {"path": "b.ts", "edges_and_imports": False}}}
ALL_PARSED = [{"repo": "r", "path": p, "status": "parsed"} for p in SAMPLE["r"]]


def all_complete(samples=SAMPLE, skip=()):
    return [{"repo": r, "path": p, "class": c, "status": "incomplete" if (p, c) in skip else "complete"}
            for r, files in samples.items() for p, row in files.items() for c in FACT_CLASSES
            if c not in EDGE_CLASSES or row["edges_and_imports"]]


def sc(g, p, manifest=ALL_PARSED, completion=None):
    return e2.score(g, p, SAMPLE, manifest, completion if completion is not None else all_complete())


def cls_result(res, cls):
    c = res["classes"][cls]
    return (c["matched"], c["pred"], c["gold"])


class Matching(unittest.TestCase):
    def test_same_line_siblings_need_two_predictions(self):
        g = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A"), fact("env_key", sp("a.ts", 3, 20, 3, 36), name="A")]
        p = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        self.assertEqual(cls_result(sc(g, p), "env_key"), (1, 1, 2))

    def test_duplicate_prediction_matches_once(self):
        g = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        p = [fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A"), fact("env_key", sp("a.ts", 3, 1, 3, 17), name="A")]
        r = sc(g, p)["classes"]["env_key"]
        self.assertEqual((r["matched"], r["pred"]), (1, 2))
        self.assertEqual(r["precision"]["rate"], 0.5)

    def test_renamed_default_import(self):
        unit = sp("a.ts", 1, 8, 1, 11)
        g = [fact("import_resolution", unit, target="repo:lib/x.ts#default")]
        wrong = [fact("import_resolution", unit, target="repo:lib/x.ts#Foo")]
        right = [fact("import_resolution", unit, target="repo:lib/x.ts#default")]
        self.assertEqual(cls_result(sc(g, wrong), "import_resolution"), (0, 1, 1))
        self.assertEqual(cls_result(sc(g, right), "import_resolution"), (1, 1, 1))

    def test_router_mounted_twice_needs_both_paths(self):
        u = sp("a.ts", 9, 1, 9, 11)
        g = [fact("route_handler", u, framework="express", method="GET", path="/api/v1/users"),
             fact("route_handler", u, framework="express", method="GET", path="/admin/users")]
        same_mount_twice = [fact("route_handler", u, framework="express", method="GET", path="/api/v1/users"),
                            fact("route_handler", u, framework="express", method="GET", path="/api/v1/users")]
        self.assertEqual(cls_result(sc(g, same_mount_twice), "route_handler"), (1, 2, 2))

    def test_case_is_preserved(self):
        u = sp("a.ts", 5, 1, 5, 19)
        g = [fact("orm_site", u, orm="prisma", model="User", op="create")]
        p = [fact("orm_site", u, orm="prisma", model="user", op="create")]
        self.assertEqual(cls_result(sc(g, p), "orm_site"), (0, 1, 1))

    def test_unresolved_on_either_side(self):
        u = sp("a.ts", 7, 1, 7, 9)
        g = [fact("call_edge", u, target="unresolved"), fact("call_edge", sp("a.ts", 8, 1, 8, 4), target="repo:c.ts#f")]
        p = [fact("call_edge", u, target="repo:c.ts#g"), fact("call_edge", sp("a.ts", 8, 1, 8, 4), target="unresolved")]
        r = sc(g, p)["classes"]["call_edge"]
        self.assertEqual((r["matched"], r["gold"], r["gold_unresolved"], r["pred"], r["pred_unresolved"]), (0, 1, 1, 1, 1))

    def test_call_edge_populations(self):
        cross = fact("call_edge", sp("a.ts", 2, 1, 2, 11), target="repo:lib/users.ts#createUser")
        same = fact("call_edge", sp("a.ts", 3, 1, 3, 12), target="repo:a.ts#formatPrice")
        ext = fact("call_edge", sp("a.ts", 4, 1, 4, 9), target="ext:zod#z.object")
        r = sc([cross, same, ext], [same, ext])["classes"]
        self.assertEqual(cls_result({"classes": r}, "call_edge"), (0, 0, 1))  # the gated population is cross-file only
        self.assertEqual(cls_result({"classes": r}, "call_edge_same_file"), (1, 1, 1))
        self.assertEqual(cls_result({"classes": r}, "call_edge_external"), (1, 1, 1))

    def test_zero_denominators(self):
        g = [fact("server_action", sp("a.ts", 2, 14, 2, 20), name="update")]
        r = sc(g, [])["classes"]
        self.assertIsNone(r["server_action"]["precision"]["rate"])
        self.assertIsNone(r["outbound_call"]["recall"]["rate"])

    def test_sample_and_edge_subset_filters(self):
        g = [fact("call_edge", sp("b.ts", 1, 1, 1, 3), target="repo:a.ts#f")]
        p = [fact("call_edge", sp("b.ts", 1, 1, 1, 3), target="repo:a.ts#f"),
             fact("env_key", sp("c.ts", 1, 1, 1, 9), name="X")]
        r = sc(g, p)["classes"]
        self.assertEqual((r["call_edge"]["gold"], r["call_edge"]["pred"], r["env_key"]["pred"]), (0, 0, 0))

    def test_unparsed_file_keeps_gold_and_drops_predictions(self):
        g = [fact("env_key", sp("b.ts", 1, 1, 1, 9), name="X")]
        p = [fact("env_key", sp("b.ts", 1, 1, 1, 9), name="X")]
        man = [{"repo": "r", "path": "a.ts", "status": "parsed"}, {"repo": "r", "path": "b.ts", "status": "parse_error"}]
        r = sc(g, p, manifest=man)
        self.assertEqual(cls_result(r, "env_key"), (0, 0, 1))
        self.assertEqual((r["contradictory_predictions"], r["not_parsed_sample_files"]), (1, ["r:b.ts"]))

    def test_unfinished_files_are_not_charged(self):
        g = [fact("env_key", sp("a.ts", 1, 1, 1, 9), name="X")]
        p = [fact("env_key", sp("a.ts", 1, 1, 1, 9), name="X"), fact("env_key", sp("b.ts", 1, 1, 1, 9), name="Y")]
        r = sc(g, p, completion=all_complete(skip={("b.ts", "env_key")}))
        c = r["classes"]["env_key"]
        self.assertEqual((c["matched"], c["pred"], c["gold"]), (1, 1, 1))  # b.ts's prediction is not charged
        self.assertEqual((c["coverage"]["k"], c["coverage"]["n"]), (1, 2))

    def test_manifest_and_completion_are_required(self):
        with self.assertRaises(ValueError):
            e2.score([], [], SAMPLE, None, all_complete())

    def test_needs_types_subset(self):
        g = [fact("outbound_call", sp("a.ts", 4, 1, 4, 30), needs_types=True, client="sdk", package="stripe",
                  operation="customers.create")]
        p = [fact("outbound_call", sp("a.ts", 4, 1, 4, 30), client="sdk", package="stripe", operation="customers.create")]
        self.assertEqual(sc(g, p)["classes"]["outbound_call"]["types_recall"]["rate"], 1.0)

    def test_fetch_has_empty_package_and_operation(self):
        u = sp("a.ts", 6, 1, 6, 6)
        g = [fact("outbound_call", u, client="fetch", package="", operation="")]
        self.assertEqual(cls_result(sc(g, list(g)), "outbound_call"), (1, 1, 1))


class Stitch(unittest.TestCase):
    def setUp(self):
        self.route_a, self.route_b = sp("server/r.ts", 10, 1, 10, 12), sp("server/r.ts", 20, 1, 20, 12)
        self.call1, self.call2, self.call3 = sp("client/x.ts", 5, 3, 5, 13), sp("client/x.ts", 9, 3, 9, 13), sp("client/y.ts", 2, 3, 2, 8)
        self.gold = [
            fact("outbound_call", self.call1, repo="ecom", attrs={"target_route": self.route_a}, client="axios", package="axios", operation="post"),
            fact("outbound_call", self.call2, repo="ecom", attrs={"target_route": self.route_b}, client="axios", package="axios", operation="get"),
            fact("outbound_call", self.call3, repo="ecom", attrs={"target_route": "external"}, client="fetch", package="", operation=""),
        ]
        self.pair = {"id": "x1", "client_call": self.call1, "route": self.route_a,
                     "route_key": {"method": "POST", "path": "/api/v1/users"}, "wire_field": "email"}

    def halves(self, client_field="email", server_field="email", server_pair=None):
        return [{"candidate_id": "c1", "half": "client", "pair": self.pair, "status": "accepted",
                 "sink": {"field": client_field}, "source": {"field": "email"}},
                {"candidate_id": "c2", "half": "server", "pair": server_pair or self.pair, "status": "accepted",
                 "source": {"field": server_field}, "sink": {"field": server_field}}]

    def test_false_stitch_and_duplicates(self):
        pred = [{"client_unit": self.call1, "route_unit": self.route_a},   # correct
                {"client_unit": self.call1, "route_unit": self.route_a},   # duplicate: false
                {"client_unit": self.call2, "route_unit": self.route_a},   # wrong route: false
                {"client_unit": self.call3, "route_unit": self.route_b},   # external call stitched: false
                {"client_unit": sp("client/z.ts", 1, 1, 1, 5), "route_unit": self.route_b}]  # off the roster
        r = stitch.score_pairs(self.gold, "ecom", pred)
        self.assertEqual((r["pair_precision"]["k"], r["pair_precision"]["n"]), (1, 4))
        self.assertEqual((r["pair_recall"]["k"], r["pair_recall"]["n"]), (1, 2))
        self.assertEqual((r["false_stitches"], r["ignored_predictions"]), (3, 1))

    def test_end_to_end_needs_both_halves_and_the_pair(self):
        pred = [{"client_unit": self.call1, "route_unit": self.route_a}]
        credited = {"c1": "credited", "c2": "credited"}
        self.assertEqual(stitch.end_to_end(self.halves(), credited, pred)["k"], 1)
        self.assertEqual(stitch.end_to_end(self.halves(), {"c1": "credited", "c2": "missed"}, pred)["k"], 0)
        self.assertEqual(stitch.end_to_end(self.halves(), credited, [])["k"], 0)

    def test_mismatched_wire_field_is_never_recovered(self):
        pred = [{"client_unit": self.call1, "route_unit": self.route_a}]
        r = stitch.end_to_end(self.halves(server_field="userId"), {"c1": "credited", "c2": "credited"}, pred)
        self.assertEqual((r["k"], r["n"], r["inconsistent_pairs"]), (0, 1, 1))
        other_route = dict(self.pair, route_key={"method": "POST", "path": "/api/v1/orders"})
        r = stitch.end_to_end(self.halves(server_pair=other_route), {"c1": "credited", "c2": "credited"}, pred)
        self.assertEqual(r["inconsistent_pairs"], 1)

    def test_roster_only_calls_count_only_for_drawn_pairs(self):
        drawn_call, undrawn_call = sp("client/w.ts", 3, 1, 3, 9), sp("client/v.ts", 3, 1, 3, 9)
        gold = self.gold + [
            fact("outbound_call", drawn_call, repo="ecom", client="axios", package="axios", operation="post",
                 attrs={"target_route": self.route_b, "roster_only": True}),
            fact("outbound_call", undrawn_call, repo="ecom", client="axios", package="axios", operation="post",
                 attrs={"target_route": self.route_b, "roster_only": True})]
        drawn = [dict(self.pair, id="x9", client_call=drawn_call, route=self.route_b)]
        r = stitch.score_pairs(gold, "ecom", [], drawn)
        self.assertEqual((r["eligible_calls"], r["gold_pairs"]), (4, 3))  # 3 sampled + the drawn pair's call
        r = stitch.score_pairs(gold, "ecom", [], [])
        self.assertEqual((r["eligible_calls"], r["gold_pairs"]), (3, 2))  # undrawn roster-only calls excluded
        self.assertEqual(len(stitch.drawn_pairs_of(self.halves())), 1)

    def test_pair_client_calls_must_be_on_the_roster(self):
        self.assertEqual(stitch.pairs_off_roster(self.halves(), self.gold, "ecom"), [])
        off = dict(self.pair, id="x2", client_call=sp("client/q.ts", 1, 1, 1, 9))
        h = [{"half": "client", "pair": off}]
        self.assertEqual(stitch.pairs_off_roster(h, self.gold, "ecom"), ["x2"])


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

    def _scores(self, spec, coverage=(10, 10)):
        """spec: {class: (matched, pred, gold)}; other classes get 0/0/25 (fails)."""
        out = {"classes": {}}
        for cls in self.cfg["classes"]:
            m, p, g = spec.get(cls, (0, 0, 25))
            out["classes"][cls] = {"matched": m, "pred": p, "gold": g,
                                   "coverage": {"k": coverage[0], "n": coverage[1], "rate": coverage[0] / coverage[1]}}
        return out

    def test_cheapest_of_two_full_covers(self):
        good = (23, 24, 25)
        scores = {"X": self._scores({"route_handler": good}),
                  "TX": self._scores({"route_handler": good, "env_key": good}),
                  "X+C6": self._scores({"route_handler": good, "env_key": good})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["selected"], "TX")  # TX and X+C6 both cover; TX is cheaper

    def test_checker_needed_for_a_class(self):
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

    def test_sufficiency_boundary_19_20(self):
        scores = {"X": self._scores({"server_action": (19, 19, 19), "env_key": (20, 20, 20)})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["status"]["X"]["server_action"]["status"], "insufficient")
        self.assertEqual(d["status"]["X"]["env_key"]["status"], "qualifies")
        kinds = {(b["class"], b["boundary"]) for b in d["boundaries"]}
        self.assertIn(("server_action", "sufficiency"), kinds)
        self.assertIn(("env_key", "sufficiency"), kinds)
        self.assertTrue(d["near_threshold"])

    def test_incomplete_labelling(self):
        good = (23, 24, 25)
        d = decide.decide_e2({"X": self._scores({"route_handler": good}, coverage=(7, 10))}, self.cfg)
        self.assertEqual(d["per_class"]["route_handler"], "inconclusive (incomplete labelling)")
        d = decide.decide_e2({"X": self._scores({"route_handler": good}, coverage=(9, 10))}, self.cfg)
        self.assertEqual(d["per_class"]["route_handler"], "supported by X (provisional)")

    def test_insufficient_and_partial(self):
        scores = {"X": self._scores({"server_action": (10, 10, 12)})}
        d = decide.decide_e2(scores, self.cfg)
        self.assertEqual(d["per_class"]["server_action"], "insufficient (provisional)")
        self.assertEqual(d["per_class"]["route_handler"], "partial")
        self.assertTrue(d["structural_route_to_80"])


if __name__ == "__main__":
    unittest.main()
