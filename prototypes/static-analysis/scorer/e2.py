"""E2 scorer (protocol sections 6 and 7).

Prediction contract (what a combination emits), one row per fact:
  {"repo", "class", "unit": span, "key": {...}, "attrs": {...}}     a key field may be "unresolved"
Parse manifest (required), one row per file the arm saw: {"repo", "path", "status": "parsed" | "parse_error" | "excluded"}
Ground-truth completion (required, kit/completion.py merge): {"repo", "path", "class", "status"}

Rules:
- only units in sampled files count; edge classes only in the edge subset;
- only (file, class) pairs complete in the ground truth count, for gold and predictions alike, so
  predictions in unfinished files are never charged to precision;
- predictions in a sampled file the manifest does not report as parsed are dropped and counted
  (contradictory); gold there stays in recall as misses;
- call edges are scored as three populations: 'call_edge' (cross-file, gated), 'call_edge_same_file'
  and 'call_edge_external' (reported only);
- unresolved gold is ineligible and counted; unresolved predictions are counted and left out of precision.
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kit"))
from common import load_json, ratio, read_jsonl  # noqa: E402
from match import match_facts  # noqa: E402
from schema import EDGE_CLASSES, FACT_CLASSES, SCORED_CLASSES, fact_key, scoring_class  # noqa: E402

LABEL_CLASS = {c: ("call_edge" if c.startswith("call_edge") else c) for c in SCORED_CLASSES}


def _applicable(samples):
    out = set()
    for repo, files in samples.items():
        for path, r in files.items():
            for cls in FACT_CLASSES:
                if cls not in EDGE_CLASSES or r["edges_and_imports"]:
                    out.add((repo, path, cls))
    return out


def score(gold, pred, samples, manifest, completion):
    """samples: {repo: {path: sample row}}; manifest and completion are lists of rows (required)."""
    if manifest is None or completion is None:
        raise ValueError("a decision run needs the parse manifest and the ground-truth completion")
    app = _applicable(samples)
    done = {(r["repo"], r["path"], r["class"]) for r in completion if r["status"] == "complete"} & app
    parsed = {(m["repo"], m["path"]) for m in manifest if m["status"] == "parsed"}
    k = lambda f: (f["repo"], f["unit"]["path"], f["class"])  # noqa: E731
    gold = [g for g in gold if k(g) in done]
    contradictory = [p for p in pred if k(p) in done and (p["repo"], p["unit"]["path"]) not in parsed]
    pred = [p for p in pred if k(p) in done and (p["repo"], p["unit"]["path"]) in parsed]
    not_parsed = sorted("%s:%s" % (r, p) for r, files in samples.items() for p in files if (r, p) not in parsed)
    out = {"classes": {}, "not_parsed_sample_files": not_parsed, "contradictory_predictions": len(contradictory)}
    for cls in SCORED_CLASSES:
        lc = LABEL_CLASS[cls]
        n_app = sum(1 for x in app if x[2] == lc)
        n_done = sum(1 for x in done if x[2] == lc)
        tot = {"matched": 0, "gold": 0, "pred": 0, "gold_unresolved": 0, "gold_unaccepted": 0,
               "pred_unresolved": 0, "types_gold": 0, "types_matched": 0}
        per_repo = {}
        for repo in sorted(samples):
            def mine(f):
                if f["repo"] != repo or f["class"] != lc:
                    return False
                if lc != "call_edge":
                    return True
                if fact_key(f) is None:  # unresolved edges are counted against the gated population
                    return cls == "call_edge"
                return scoring_class(f) == cls
            g_all = [g for g in gold if mine(g)]
            g_acc = [g for g in g_all if g.get("status", "accepted") == "accepted"]
            g_ok = [g for g in g_acc if fact_key(g) is not None]
            p_all = [p for p in pred if mine(p)]
            p_ok = [p for p in p_all if fact_key(p) is not None]
            pairs, _, _ = match_facts(g_ok, p_ok)
            matched = {gi for gi, _ in pairs}
            r = {"matched": len(pairs), "gold": len(g_ok), "pred": len(p_ok),
                 "gold_unresolved": len(g_acc) - len(g_ok), "gold_unaccepted": len(g_all) - len(g_acc),
                 "pred_unresolved": len(p_all) - len(p_ok),
                 "types_gold": sum(1 for g in g_ok if g["needs_types"]),
                 "types_matched": sum(1 for i, g in enumerate(g_ok) if g["needs_types"] and i in matched)}
            per_repo[repo] = dict(r, precision=ratio(r["matched"], r["pred"]), recall=ratio(r["matched"], r["gold"]))
            for key in tot:
                tot[key] += r[key]
        out["classes"][cls] = dict(tot, precision=ratio(tot["matched"], tot["pred"]),
                                   recall=ratio(tot["matched"], tot["gold"]),
                                   types_recall=ratio(tot["types_matched"], tot["types_gold"]),
                                   coverage=ratio(n_done, n_app), per_repo=per_repo)
    return out


def load_samples(sample_dir, repos):
    out = {}
    for repo in repos:
        s = load_json(os.path.join(sample_dir, repo + ".json"))
        out[repo] = {r["path"]: r for r in s["files"]}
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--gold", required=True)
    ap.add_argument("--pred", required=True)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--completion", required=True)
    ap.add_argument("--sample-dir", required=True)
    ap.add_argument("--repos", required=True, help="comma-separated, e.g. the held-out repositories")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    samples = load_samples(a.sample_dir, a.repos.split(","))
    res = score(read_jsonl(a.gold), read_jsonl(a.pred), samples, read_jsonl(a.manifest), read_jsonl(a.completion))
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(res, f, indent=2, sort_keys=True)


if __name__ == "__main__":
    main()
