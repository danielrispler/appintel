"""R2 fixtures for the E1 scorer and decision table: hand-made cases with known answers."""
import copy
import json
import os
import sys
import unittest

BASE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path[:0] = [os.path.join(BASE, "kit"), os.path.join(BASE, "scorer")]
import e1  # noqa: E402
import decide  # noqa: E402


def sp(path, sl, sc, el, ec):
    return {"path": path, "sl": sl, "sc": sc, "el": el, "ec": ec}


def pt(path, line, col):
    return {"path": path, "line": line, "col": col}


def flow(cid, polarity, stratum="P1", cross_file=True, intra=False, **kw):
    g = {"candidate_id": cid, "id": cid, "repo": "r", "polarity": polarity, "stratum": stratum,
         "source": {"kind": "expression", "span": sp("a.ts", 10, 5, 10, 20), "field": "email"},
         "sink": {"kind": "call_argument", "span": sp("b.ts", 30, 10, 30, 25), "field": "email"},
         "forbidden_spans": [], "required_crossings": [], "cross_file": cross_file,
         "intra_function": intra, "status": "accepted"}
    g.update(kw)
    return g


RAW = [pt("a.ts", 10, 6), pt("a.ts", 12, 3), pt("b.ts", 30, 11)]
VIA_HASH = [pt("a.ts", 10, 6), pt("a.ts", 11, 9), pt("b.ts", 30, 11)]
HASH = sp("a.ts", 11, 5, 11, 30)


def row(cid, outcome, paths=(), hits=0, reason=None):
    r = {"candidate_id": cid, "arm": "A", "outcome": outcome, "paths": list(paths), "prefilter_hits": hits}
    if reason:
        r["unknown_reason"] = reason
    return r


class Classify(unittest.TestCase):
    def test_valid_raw_path_is_credited(self):
        self.assertEqual(e1.classify(flow("c", "positive"), row("c", "confirmed", [RAW])), "credited")

    def test_path_through_hash_only_is_not_credited(self):
        g = flow("c", "positive", forbidden_spans=[HASH])
        self.assertEqual(e1.classify(g, row("c", "confirmed", [VIA_HASH])), "confirmed_invalid_trace")

    def test_alternative_valid_path_counts(self):
        g = flow("c", "positive", forbidden_spans=[HASH])
        self.assertEqual(e1.classify(g, row("c", "confirmed", [VIA_HASH, RAW])), "credited")

    def test_required_crossing_missing(self):
        g = flow("c", "positive", required_crossings=[sp("c.ts", 1, 1, 5, 1)])
        self.assertEqual(e1.classify(g, row("c", "confirmed", [RAW])), "confirmed_invalid_trace")

    def test_required_crossing_present(self):
        g = flow("c", "positive", required_crossings=[sp("a.ts", 12, 1, 12, 10)])
        self.assertEqual(e1.classify(g, row("c", "confirmed", [RAW])), "credited")

    def test_path_must_end_in_sink_span(self):
        wrong_end = RAW[:-1] + [pt("b.ts", 31, 11)]
        self.assertEqual(e1.classify(flow("c", "positive"), row("c", "confirmed", [wrong_end])),
                         "confirmed_invalid_trace")

    def test_duplicate_candidate_rows_are_refused(self):
        g = [flow("n", "negative", "N1")]
        with self.assertRaises(e1.DuplicateRows):
            e1.score_arm(g, [row("n", "confirmed"), row("n", "not_confirmed")])

    def test_path_must_start_in_source_span(self):
        drifted = [pt("a.ts", 9, 1)] + RAW[1:]
        self.assertEqual(e1.classify(flow("c", "positive"), row("c", "confirmed", [drifted])),
                         "confirmed_invalid_trace")

    def test_span_end_is_exclusive(self):
        at_end = [pt("a.ts", 10, 20)] + RAW[1:]
        self.assertEqual(e1.classify(flow("c", "positive"), row("c", "confirmed", [at_end])),
                         "confirmed_invalid_trace")

    def test_confirmed_without_trace(self):
        self.assertEqual(e1.classify(flow("c", "positive"), row("c", "confirmed")), "confirmed_no_trace")
        self.assertEqual(e1.classify(flow("n", "negative", "N1"), row("n", "confirmed")), "false_confirmation")

    def test_unknown_and_missing(self):
        self.assertEqual(e1.classify(flow("n", "negative", "N1"), row("n", "unknown", reason="timeout")),
                         "unknown:timeout")
        self.assertEqual(e1.classify(flow("n", "negative", "N1"), None), "unknown:missing_output")

    def test_unresolved_gold_is_excluded(self):
        self.assertEqual(e1.classify(flow("c", "positive", status="unresolved"), row("c", "confirmed", [RAW])),
                         "excluded")


class Metrics(unittest.TestCase):
    def setUp(self):
        self.golds = [
            flow("p1", "positive"), flow("p2", "positive"), flow("p3", "positive", cross_file=False, intra=True,
                                                                 sink={"kind": "call_argument", "span": sp("a.ts", 14, 1, 14, 9), "field": "email"}),
            flow("p4", "positive", status="unresolved"),
            flow("n1", "negative", "N1"), flow("n2", "negative", "N2"), flow("n3", "negative", "N3"),
        ]
        self.rows = [row("p1", "confirmed", [RAW], hits=3), row("p2", "not_confirmed", hits=2),
                     row("p3", "unknown", reason="bound_hit"),
                     row("n1", "confirmed", [RAW], hits=1), row("n2", "not_confirmed"),
                     row("n3", "unknown", reason="timeout")]

    def test_counts(self):
        res, pre = e1.score_arm(self.golds, self.rows)
        m = e1.metrics(self.golds, res, pre)
        self.assertEqual((m["positives"], m["negatives"], m["excluded_unresolved"]), (3, 3, 1))
        self.assertEqual((m["recall"]["k"], m["recall"]["n"]), (1, 3))  # unknown positive stays in the denominator
        self.assertEqual((m["cross_file_recall"]["k"], m["cross_file_recall"]["n"]), (1, 2))
        self.assertEqual((m["fcr"]["k"], m["fcr"]["n"]), (1, 2))  # timeout negative is not evaluable
        self.assertEqual(m["unevaluable_negatives"], 1)
        self.assertEqual((m["evaluable_share"]["k"], m["evaluable_share"]["n"]), (4, 6))
        self.assertEqual((m["drift"]["k"], m["drift"]["n"]), (1, 2))  # p2 had raw hits but no anchored answer
        self.assertEqual(m["n2_confirmed"], 0)
        self.assertEqual(m["unknown_by_reason"], {"unknown:bound_hit": 1, "unknown:timeout": 1})

    def test_combinations(self):
        other = [row("p1", "not_confirmed"), row("p2", "confirmed", [RAW]), row("p3", "confirmed", [[pt("a.ts", 10, 6), pt("a.ts", 14, 2)]]),
                 row("n1", "not_confirmed"), row("n2", "confirmed", [RAW]), row("n3", "not_confirmed")]
        out = e1.score_all(self.golds, {"A": self.rows, "B": other},
                           {"K-and": {"of": ["A", "B"], "rule": "and"}, "K-or": {"of": ["A", "B"], "rule": "or"}})
        r_and, r_or = out["K-and"]["results"], out["K-or"]["results"]
        self.assertEqual([r_and[c] for c in ("p1", "p2", "p3", "n1", "n2", "n3")],
                         ["missed", "missed", "unknown:combined", "correct_rejection", "correct_rejection", "correct_rejection"])
        self.assertEqual([r_or[c] for c in ("p1", "p2", "p3", "n1", "n2", "n3")],
                         ["credited", "credited", "credited", "false_confirmation", "false_confirmation", "unknown:combined"])


def m(pos_k, pos_n, cf_k, cf_n, fc, neg_ev, neg_n, ev_k=None, ev_n=None, n2=0, n2_ev=4, n2_n=4, intra=(0, 0)):
    ev_n = ev_n if ev_n is not None else pos_n + neg_n
    ev_k = ev_k if ev_k is not None else ev_n
    return {"metrics": {"positives": pos_n, "negatives": neg_n, "recall": {"k": pos_k, "n": pos_n, "rate": pos_k / pos_n},
                        "cross_file_recall": {"k": cf_k, "n": cf_n, "rate": cf_k / cf_n},
                        "fcr": {"k": fc, "n": neg_ev, "rate": fc / neg_ev}, "false_confirmations": fc,
                        "credited_positives": pos_k, "credited_cross_file": cf_k, "n2_confirmed": n2,
                        "n2_evaluable": {"k": n2_ev, "n": n2_n},
                        "intra_function": {"recall": {"k": intra[0], "n": intra[1]}},
                        "evaluable_share": {"k": ev_k, "n": ev_n, "rate": ev_k / ev_n}}}


class Decide(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(BASE, "config", "e1.json"), encoding="utf-8") as f:
            self.cfg = json.load(f)

    def test_single_selected_and_tie_order(self):
        s = {"J0": m(24, 30, 12, 16, 6, 20, 20), "J1": m(24, 30, 12, 16, 1, 20, 20), "O1": m(25, 30, 12, 16, 1, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertFalse(d["table"]["J0"]["qualifies"])  # FCR 0.30
        self.assertEqual(d["selected"], "O1")  # same FC, more credited
        self.assertEqual(d["h1"], "supported")

    def test_near_threshold_flag(self):
        s = {"J1": m(21, 30, 11, 16, 2, 20, 20)}  # recall exactly 0.70, FCR exactly 0.10
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["selected"], "J1")
        self.assertTrue(d["near_threshold"])
        self.assertEqual(d["table"]["J1"]["near_threshold"], ["fcr", "recall"])

    def test_combination_needs_increment_over_best_single(self):
        s = {"J1": m(24, 30, 12, 16, 2, 20, 20), "O1": m(23, 30, 11, 16, 2, 20, 20),
             "K-and": m(22, 30, 11, 16, 1, 20, 20), "K-or": m(27, 30, 14, 16, 2, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["combination_notes"]["K-and"], "no required gain over J1")  # only 1 fewer FC
        self.assertEqual(d["selected"], "K-or")  # +3 credited over J1

    def test_combination_when_no_single_qualifies(self):
        s = {"J1": m(24, 30, 12, 16, 4, 20, 20), "O1": m(19, 30, 9, 16, 0, 20, 20),
             "K-and": m(21, 30, 10, 16, 0, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["selected"], "K-and")

    def test_hashed_negative_and_evaluable_share_gates(self):
        s = {"J1": m(25, 30, 12, 16, 1, 20, 20, n2=1), "O1": m(25, 30, 12, 16, 0, 14, 20, ev_k=44, ev_n=50)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertFalse(d["table"]["J1"]["gates"]["n2_none_confirmed"])
        self.assertFalse(d["table"]["O1"]["gates"]["evaluable_share"])  # 0.88 < 0.90
        self.assertIsNone(d["selected"])
        self.assertEqual(d["outcome"], "none qualifies")

    def test_below_quota_is_inconclusive_and_selects_nothing(self):
        s = {"J1": m(20, 25, 10, 12, 0, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["outcome"], "inconclusive: below quota")
        self.assertIsNone(d["selected"])

    def test_n2_untested_fails_the_gate(self):
        s = {"J1": m(25, 30, 12, 16, 0, 17, 20, ev_k=47, ev_n=50, n2_ev=1, n2_n=4)}  # 3 of 4 N2 timed out
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertTrue(d["table"]["J1"]["n2_untested"])
        self.assertFalse(d["table"]["J1"]["qualifies"])

    def test_boundaries_for_contenders_and_increments(self):
        # no single qualifies; O1 misses only the recall gate by one item; K-and qualifies on its own
        s = {"J1": m(24, 30, 12, 16, 4, 20, 20), "O1": m(20, 30, 10, 16, 0, 20, 20),
             "K-and": m(21, 30, 11, 16, 0, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["selected"], "K-and")
        self.assertIn({"arm": "O1", "boundary": "recall", "contender": "one item from qualifying"}, d["boundaries"])
        self.assertTrue(d["near_threshold"])
        # an exact K-or gain of 3 decides selection: reported as a boundary
        s = {"J1": m(24, 30, 12, 16, 1, 20, 20), "K-or": m(27, 30, 14, 16, 1, 20, 20)}
        d = decide.decide_e1(s, {}, self.cfg)
        self.assertEqual(d["selected"], "K-or")
        self.assertIn({"arm": "K-or", "boundary": "increment over J1", "gain": 3, "needed": 3}, d["boundaries"])

    def test_h5(self):
        s = {"J1": m(24, 30, 12, 16, 1, 20, 20, intra=(5, 6)), "C0": m(4, 30, 0, 16, 5, 20, 20, intra=(4, 6))}
        self.assertEqual(decide.decide_e1(s, {}, self.cfg)["h5"], "supported")  # 4 >= 0.8 * 5
        s["C0"] = m(3, 30, 0, 16, 5, 20, 20, intra=(3, 6))
        self.assertEqual(decide.decide_e1(s, {}, self.cfg)["h5"], "falsified")
        s["C0"] = m(0, 30, 0, 16, 5, 20, 20, intra=(0, 0))
        self.assertEqual(decide.decide_e1(s, {}, self.cfg)["h5"], "inconclusive (no usable denominator)")

    def test_cost_breaks_exact_ties_only(self):
        s = {"J1": m(24, 30, 12, 16, 1, 20, 20), "O1": m(24, 30, 12, 16, 1, 20, 20)}
        d = decide.decide_e1(s, {"J1": {"cold_first_answer_s": 9}, "O1": {"cold_first_answer_s": 3}}, self.cfg)
        self.assertEqual(d["selected"], "O1")


if __name__ == "__main__":
    unittest.main()
