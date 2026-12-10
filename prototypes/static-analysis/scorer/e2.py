"""E2 scorer (protocol sections 6 and 7).

Prediction contract (what a combination emits), one row per fact:
  {"repo", "class", "unit": span, "key": {...}, "attrs": {...}}     a key field may be "unresolved"
Parse manifest, one row per file the arm saw: {"repo", "path", "status": "parsed" | "parse_error" | "excluded"}

Only facts whose unit lies in a sampled file count (edge classes: in the edge subset). Gold facts with an
unresolved key and predictions with an unresolved key are counted, never matched; unresolved predictions
are left out of the precision denominator.
"""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kit"))
from common import load_json, ratio, read_jsonl  # noqa: E402
from match import match_facts  # noqa: E402
from schema import EDGE_CLASSES, FACT_CLASSES, fact_key  # noqa: E402


def _in_sample(f, sample):
    e = sample.get(f["repo"], {}).get(f["unit"]["path"])
    if e is None:
        return False
    return e["edges_and_imports"] or f["class"] not in EDGE_CLASSES


def score(gold, pred, samples, manifest=None):
    """samples: {repo: {path: sample row}}. Returns per-class pooled and per-repo metrics."""
    gold = [g for g in gold if _in_sample(g, samples)]
    pred = [p for p in pred if _in_sample(p, samples)]
    seen = {(m["repo"], m["path"]): m["status"] for m in (manifest or [])}
    not_parsed = sorted("%s:%s" % (r, p) for r, files in samples.items() for p in files
                        if seen.get((r, p)) != "parsed") if manifest is not None else None
    out = {"classes": {}, "not_parsed_sample_files": not_parsed}
    for cls in FACT_CLASSES:
        tot = {"matched": 0, "gold": 0, "pred": 0, "gold_unresolved": 0, "gold_unaccepted": 0,
               "pred_unresolved": 0, "types_gold": 0, "types_matched": 0}
        per_repo = {}
        for repo in sorted(samples):
            g_all = [g for g in gold if g["repo"] == repo and g["class"] == cls]
            g_acc = [g for g in g_all if g.get("status", "accepted") == "accepted"]
            g_ok = [g for g in g_acc if fact_key(g) is not None]
            p_all = [p for p in pred if p["repo"] == repo and p["class"] == cls]
            p_ok = [p for p in p_all if fact_key(p) is not None]
            pairs, _, _ = match_facts(g_ok, p_ok)
            matched = {gi for gi, _ in pairs}
            r = {"matched": len(pairs), "gold": len(g_ok), "pred": len(p_ok),
                 "gold_unresolved": len(g_acc) - len(g_ok), "gold_unaccepted": len(g_all) - len(g_acc),
                 "pred_unresolved": len(p_all) - len(p_ok),
                 "types_gold": sum(1 for g in g_ok if g["needs_types"]),
                 "types_matched": sum(1 for i, g in enumerate(g_ok) if g["needs_types"] and i in matched)}
            per_repo[repo] = dict(r, precision=ratio(r["matched"], r["pred"]), recall=ratio(r["matched"], r["gold"]))
            for k in tot:
                tot[k] += r[k]
        out["classes"][cls] = dict(tot, precision=ratio(tot["matched"], tot["pred"]),
                                   recall=ratio(tot["matched"], tot["gold"]),
                                   types_recall=ratio(tot["types_matched"], tot["types_gold"]),
                                   per_repo=per_repo)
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
    ap.add_argument("--manifest")
    ap.add_argument("--sample-dir", required=True)
    ap.add_argument("--repos", required=True, help="comma-separated, e.g. the held-out repositories")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    samples = load_samples(a.sample_dir, a.repos.split(","))
    res = score(read_jsonl(a.gold), read_jsonl(a.pred), samples, read_jsonl(a.manifest) if a.manifest else None)
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(res, f, indent=2, sort_keys=True)


if __name__ == "__main__":
    main()
