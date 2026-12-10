"""Seeded draw of the final E1 flows from the accepted pool, and the label-blind candidate lists.

  python3 -I kit/draw.py --accepted accepted_flows.jsonl --gt-dir $SA_GT_DIR [--with-optional]

Writes, under --gt-dir: flows_<split>.jsonl (ground truth, with candidate ids), candidates_<split>.jsonl
(endpoints and fields only, shuffled, neutral ids) and draw_report.json (fill per bucket).
Only status 'accepted' items are drawn; unresolved items are counted in the report.
"""
import argparse
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, load_json, read_jsonl, span_key, write_jsonl  # noqa: E402
import corpus  # noqa: E402
from schema import pair_problems  # noqa: E402

ALLOCATION = os.path.join(ROOT, "labelling", "allocation.json")


class Refused(Exception):
    pass


def _scoring_terms(r):
    """Everything that changes how an item is scored: two same-span items must agree on all of it."""
    return (r["polarity"], r["stratum"], r.get("allowed_transformation"),
            sorted(span_key(s) for s in r.get("forbidden_spans", [])),
            sorted(span_key(s) for s in r.get("required_crossings", [])))


def dedup(pool):
    """Collapse accepted items with the same endpoints. Items with the same endpoints that disagree on
    polarity, stratum, transformations or required crossings are a conflict: the draw refuses until
    adjudication rejects or edits one of them. ID order never decides."""
    seen, out, conflicts = {}, [], []
    for r in sorted(pool, key=lambda r: r["id"]):
        k = (r["repo"], span_key(r["source"]["span"]), span_key(r["sink"]["span"]), r.get("half"))
        if k in seen:
            first = seen[k]
            if _scoring_terms(first) != _scoring_terms(r):
                conflicts.append("%s vs %s" % (first["id"], r["id"]))
            continue
        seen[k] = r
        out.append(r)
    if conflicts:
        raise Refused("conflicting accepted proposals for the same endpoints: %s" % "; ".join(conflicts))
    return out


def draw(pool, alloc, with_optional=False):
    lk = corpus.lock()
    split_of = {r["name"]: r["split"] for r in lk["repos"]}
    accepted = dedup([r for r in pool if r.get("status") == "accepted"])
    unresolved = sum(1 for r in pool if r.get("status") == "unresolved")
    used, per_source, chosen, report = set(), {}, [], []
    cap = alloc["max_items_per_source_span"]
    for bi, b in enumerate(alloc["buckets"]):
        if b.get("optional") and not with_optional:
            continue
        rng = random.Random("%s:%d" % (alloc["seed"], bi))

        def eligible(r):
            return (split_of.get(r["repo"]) == b["split"] and r["polarity"] == b["polarity"]
                    and r["stratum"] in b["strata"] and (b["repos"] is None or r["repo"] in b["repos"])
                    and (not b["cross_file_only"] or r["cross_file"]) and r["id"] not in used)

        if b["strata"] == ["X"]:  # draw whole pairs: both halves must be accepted
            pairs = {}
            for r in accepted:
                if eligible(r) and r.get("pair"):
                    pairs.setdefault(r["pair"]["id"], []).append(r)
            # a pair with a missing (rejected) half is not drawable; two halves must be consistent
            whole = {p: rs for p, rs in pairs.items() if len(rs) >= 2}
            bad = {p: pair_problems(rs) for p, rs in whole.items() if pair_problems(rs)}
            if bad:
                raise Refused("inconsistent cross-component pairs: %s" % bad)
            ids = sorted(whole)
            rng.shuffle(ids)
            got = ids[:b["count"]]
            for pid in got:
                for half in ("client", "server"):
                    h = sorted((x for x in pairs[pid] if x["half"] == half), key=lambda x: x["id"])[0]
                    used.add(h["id"])
                    chosen.append(h)
            report.append({"bucket": bi, "split": b["split"], "strata": b["strata"], "want": b["count"],
                           "got": len(got), "unit": "pairs"})
            continue
        cands = [r for r in accepted if eligible(r)]
        rng.shuffle(cands)
        got = 0
        for r in cands:
            if got == b["count"]:
                break
            sk = (r["repo"], span_key(r["source"]["span"]))
            if per_source.get(sk, 0) >= cap:
                continue
            per_source[sk] = per_source.get(sk, 0) + 1
            used.add(r["id"])
            chosen.append(r)
            got += 1
        report.append({"bucket": bi, "split": b["split"], "strata": b["strata"], "want": b["count"], "got": got,
                       "unit": "items"})
    provisional = sorted({s for rep in report if rep["got"] < rep["want"] for s in rep["strata"]})
    return chosen, {"buckets": report, "provisional_strata": provisional, "unresolved_in_pool": unresolved}


def candidates_for(rows, split, seed):
    rows = sorted(rows, key=lambda r: r["id"])
    random.Random("%s:cand:%s" % (seed, split)).shuffle(rows)
    prefix = "H" if split == "held_out" else "T"
    gt, cands = [], []
    for i, r in enumerate(rows, 1):
        cid = "E1-%s-%03d" % (prefix, i)
        gt.append(dict(r, candidate_id=cid))
        # no item/half marker: halves are always positive, so marking them would reveal polarity
        cands.append({"candidate_id": cid, "repo": r["repo"],
                      "source": {k: r["source"][k] for k in ("kind", "span", "field")},
                      "sink": {k: r["sink"][k] for k in ("kind", "span", "field") if k in r["sink"]}})
    cands.sort(key=lambda c: c["candidate_id"])
    return gt, cands


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--accepted", required=True, nargs="+")
    ap.add_argument("--gt-dir", required=True)
    ap.add_argument("--with-optional", action="store_true")
    a = ap.parse_args()
    alloc = load_json(ALLOCATION)
    pool = [r for p in a.accepted for r in read_jsonl(p)]
    try:
        chosen, report = draw(pool, alloc, a.with_optional)
    except Refused as e:
        raise SystemExit(str(e))
    split_of = {r["name"]: r["split"] for r in corpus.lock()["repos"]}
    for split in ("tuning", "held_out"):
        gt, cands = candidates_for([r for r in chosen if split_of[r["repo"]] == split], split, alloc["seed"])
        write_jsonl(os.path.join(a.gt_dir, "flows_%s.jsonl" % split), gt)
        write_jsonl(os.path.join(a.gt_dir, "candidates_%s.jsonl" % split), cands)
    import json
    with open(os.path.join(a.gt_dir, "draw_report.json"), "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report["provisional_strata"]), "unresolved:", report["unresolved_in_pool"])


if __name__ == "__main__":
    main()
