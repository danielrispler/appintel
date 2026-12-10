"""E1 scorer (protocol sections 5 and 7). Pure functions plus a CLI.

Arm output contract, one JSON row per candidate:
  {"candidate_id", "arm", "outcome": "confirmed" | "not_confirmed" | "unknown",
   "unknown_reason": "missing_anchor" | "skipped" | "bound_hit" | "error" | "timeout",   (when unknown)
   "prefilter_hits": int,            raw paths or findings before the arm's own anchoring filter
   "paths": [[{"path", "line", "col"}, ...], ...]}   every anchored path, source first, sink last

"outcome" is the arm's final anchored answer. A candidate with no row is unknown (missing_output).
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kit"))
from common import point_in_span, ratio, read_jsonl  # noqa: E402

EVALUABLE = ("credited", "missed", "confirmed_invalid_trace", "confirmed_no_trace",
             "false_confirmation", "correct_rejection")


def valid_path(path, gold):
    """A path is valid for a positive when it starts in the source span, ends in the sink span,
    touches no forbidden span (a transformation of the tracked value) and visits every required crossing."""
    if not path:
        return False
    if not point_in_span(path[0], gold["source"]["span"]) or not point_in_span(path[-1], gold["sink"]["span"]):
        return False
    for f in gold.get("forbidden_spans", []):
        if any(point_in_span(p, f) for p in path):
            return False
    for c in gold.get("required_crossings", []):
        if not any(point_in_span(p, c) for p in path):
            return False
    return True


def classify(gold, row):
    """Result class of one arm on one gold candidate."""
    if gold.get("status") == "unresolved":
        return "excluded"
    if row is None:
        return "unknown:missing_output"
    oc = row.get("outcome")
    if oc == "unknown" or oc not in ("confirmed", "not_confirmed"):
        return "unknown:%s" % row.get("unknown_reason", "unspecified")
    if gold["polarity"] == "negative":
        return "false_confirmation" if oc == "confirmed" else "correct_rejection"
    if oc == "not_confirmed":
        return "missed"
    paths = row.get("paths") or []
    if not paths:
        return "confirmed_no_trace"
    return "credited" if any(valid_path(p, gold) for p in paths) else "confirmed_invalid_trace"


def combine(rule, a, b, polarity):
    """Combine two arms' result classes for one candidate (K-and, K-or)."""
    if "excluded" in (a, b):
        return "excluded"
    unk = lambda r: r.startswith("unknown")  # noqa: E731
    if polarity == "negative":
        conf = lambda r: r == "false_confirmation"  # noqa: E731
        rej = lambda r: r == "correct_rejection"  # noqa: E731
        if rule == "and":
            if rej(a) or rej(b):
                return "correct_rejection"
            return "false_confirmation" if conf(a) and conf(b) else "unknown:combined"
        if conf(a) or conf(b):
            return "false_confirmation"
        return "correct_rejection" if rej(a) and rej(b) else "unknown:combined"
    confirmed = ("credited", "confirmed_invalid_trace", "confirmed_no_trace")
    if rule == "and":
        if a == "missed" or b == "missed":
            return "missed"
        if unk(a) or unk(b):
            return "unknown:combined"
        return "credited" if a == b == "credited" else "confirmed_invalid_trace"
    if a == "credited" or b == "credited":
        return "credited"
    if unk(a) or unk(b):
        return "unknown:combined"
    return "confirmed_invalid_trace" if (a in confirmed or b in confirmed) else "missed"


def metrics(golds, results, prefilter):
    """golds: list of gold rows; results: {candidate_id: class}; prefilter: {candidate_id: hits}."""
    flows = [g for g in golds if not g.get("half")]
    halves = [g for g in golds if g.get("half")]
    res = lambda g: results[g["candidate_id"]]  # noqa: E731
    live = [g for g in flows if res(g) != "excluded"]
    pos = [g for g in live if g["polarity"] == "positive"]
    neg = [g for g in live if g["polarity"] == "negative"]
    ev = lambda g: res(g) in EVALUABLE  # noqa: E731
    credited = lambda gs: sum(1 for g in gs if res(g) == "credited")  # noqa: E731
    fc = lambda gs: sum(1 for g in gs if res(g) == "false_confirmation")  # noqa: E731
    neg_ev = [g for g in neg if ev(g)]
    loose_pos = [g for g in pos if prefilter.get(g["candidate_id"], 0) > 0]
    intra_pos = [g for g in pos if g["intra_function"]]
    intra_neg = [g for g in neg if g["intra_function"] and ev(g)]
    unknown = {}
    for g in live:
        if not ev(g):
            unknown[res(g)] = unknown.get(res(g), 0) + 1
    by_class = {}
    for g in pos:
        by_class[res(g)] = by_class.get(res(g), 0) + 1
    out = {
        "positives": len(pos), "negatives": len(neg),
        "excluded_unresolved": sum(1 for g in flows if res(g) == "excluded"),
        "recall": ratio(credited(pos), len(pos)),
        "cross_file_recall": ratio(credited([g for g in pos if g["cross_file"]]),
                                   sum(1 for g in pos if g["cross_file"])),
        "fcr": ratio(fc(neg_ev), len(neg_ev)),
        "false_confirmations": fc(neg_ev),
        "credited_positives": credited(pos),
        "credited_cross_file": credited([g for g in pos if g["cross_file"]]),
        "unevaluable_negatives": len(neg) - len(neg_ev),
        "evaluable_share": ratio(sum(1 for g in live if ev(g)), len(live)),
        "unknown_by_reason": unknown,
        "positive_result_classes": by_class,
        "fc_by_stratum": {s: fc([g for g in neg_ev if g["stratum"] == s])
                          for s in sorted({g["stratum"] for g in neg})},
        "n2_confirmed": fc([g for g in neg_ev if g["stratum"] == "N2"]),
        "n2_evaluable": ratio(sum(1 for g in neg_ev if g["stratum"] == "N2"),
                              sum(1 for g in neg if g["stratum"] == "N2")),
        "recall_by_stratum": {s: ratio(credited([g for g in pos if g["stratum"] == s]),
                                       sum(1 for g in pos if g["stratum"] == s))
                              for s in sorted({g["stratum"] for g in pos})},
        "intra_function": {"recall": ratio(credited(intra_pos), len(intra_pos)),
                           "false_confirmations": ratio(fc(intra_neg), len(intra_neg))},
        "drift": ratio(sum(1 for g in loose_pos if res(g) != "credited"), len(loose_pos)),
        "prefilter_hits_on_negatives": sum(1 for g in neg if prefilter.get(g["candidate_id"], 0) > 0),
        "halves": {h: ratio(credited([g for g in halves if g["half"] == h and res(g) != "excluded"]),
                            sum(1 for g in halves if g["half"] == h and res(g) != "excluded"))
                   for h in ("client", "server")},
    }
    return out


class DuplicateRows(ValueError):
    pass


def score_arm(golds, rows):
    by = {}
    for r in rows:
        if r["candidate_id"] in by:
            raise DuplicateRows("arm output has two rows for %s" % r["candidate_id"])
        by[r["candidate_id"]] = r
    results = {g["candidate_id"]: classify(g, by.get(g["candidate_id"])) for g in golds}
    prefilter = {cid: r.get("prefilter_hits", 0) for cid, r in by.items()}
    return results, prefilter


def score_all(golds, arm_rows, combos):
    """arm_rows: {arm: rows}; combos: {name: {"of": [a, b], "rule": "and"|"or"}} (stitch is scored as an arm)."""
    per_arm, out = {}, {}
    for arm, rows in arm_rows.items():
        per_arm[arm] = score_arm(golds, rows)
    for name, c in combos.items():
        if c["rule"] not in ("and", "or") or not all(a in per_arm for a in c["of"]):
            continue
        (ra, pa), (rb, pb) = per_arm[c["of"][0]], per_arm[c["of"][1]]
        results = {g["candidate_id"]: combine(c["rule"], ra[g["candidate_id"]], rb[g["candidate_id"]], g["polarity"])
                   for g in golds}
        prefilter = {k: max(pa.get(k, 0), pb.get(k, 0)) for k in set(pa) | set(pb)}
        per_arm[name] = (results, prefilter)
    for arm, (results, prefilter) in per_arm.items():
        out[arm] = {"metrics": metrics(golds, results, prefilter), "results": results}
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--gold", required=True, help="flows_<split>.jsonl")
    ap.add_argument("--arm", action="append", required=True, help="NAME=path.jsonl")
    ap.add_argument("--config", default=os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                                                     "config", "e1.json"))
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    with open(a.config, encoding="utf-8") as f:
        cfg = json.load(f)
    arms = dict(x.split("=", 1) for x in a.arm)
    scored = score_all(read_jsonl(a.gold), {k: read_jsonl(v) for k, v in arms.items()}, cfg["combinations"])
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(scored, f, indent=2, sort_keys=True)


if __name__ == "__main__":
    main()
