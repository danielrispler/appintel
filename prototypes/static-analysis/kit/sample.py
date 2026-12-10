"""Seeded, stratified sample of production files for exhaustive E2 fact labelling (protocol section 4.2).

Per repository: SAMPLE_SIZE files, drawn per stratum (first matching predicate wins) up to the
stratum quota; a short stratum gives its shortfall to 'other'; if 'other' is short too, the rest is
drawn from all remaining files. Each file gets a stratified rank; ranks 1..EDGE_SUBSET also get
call-edge and import-resolution labels.

  python3 -I kit/sample.py --dest CORPUS_DIR --out labelling/sample [--repos a,b]
  python3 -I kit/sample.py --dest CORPUS_DIR --out labelling/sample --shrink-edge-rate E --shrink-plain-rate P
"""
import argparse
import os
import random
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, read_source  # noqa: E402
import corpus  # noqa: E402

SEED = "appintel-e12-20261210"
SAMPLE_SIZE = 30
EDGE_SUBSET = 10
STRATA = [  # (name, quota); order is precedence
    ("next_route", 4),
    ("server_action", 6),
    ("express_route", 6),
    ("data_access", 6),
    ("config", 2),
    ("other", None),  # the remainder
]
SAMPLED_SPLITS = ("tuning", "held_out")

_RE_NEXT_ROUTE = re.compile(r"(^|/)app/(.+/)?route\.[cm]?[jt]sx?$")
_RE_USE_SERVER = re.compile(r"""\A(?:\s|//[^\n]*\n|/\*.*?\*/)*['"]use server['"]""", re.S)
_RE_EXPRESS = re.compile(r"(^|/)(routes?|routers?|controllers?)/|(^|/)[^/]*(route|router|controller)s?\.[cm]?[jt]s$")
_RE_DATA = re.compile(r"(^|/)(db|prisma|repositor(y|ies)|services?|models?|schema|queries|dal)(/|\.)")
_RE_CONFIG = re.compile(r"(^|/)[^/]*(env|config)[^/]*$")


def stratum(rel, text):
    if _RE_NEXT_ROUTE.search(rel):
        return "next_route"
    if _RE_USE_SERVER.search(text):
        return "server_action"
    if _RE_EXPRESS.search(rel):
        return "express_route"
    if _RE_DATA.search(rel):
        return "data_access"
    if _RE_CONFIG.search(rel):
        return "config"
    return "other"


def draw(name, files_with_text):
    """files_with_text: list of (rel_path, text). Returns the ordered sample records."""
    by = {s: [] for s, _ in STRATA}
    for rel, text in sorted(files_with_text):
        by[stratum(rel, text)].append(rel)
    picked = []
    for s, quota in STRATA:
        pool = list(by[s])
        random.Random("%s:%s:%s" % (SEED, name, s)).shuffle(pool)
        want = (SAMPLE_SIZE - len(picked)) if quota is None else min(quota, SAMPLE_SIZE - len(picked))
        picked += [(p, s) for p in pool[:max(0, want)]]
        by[s] = pool[max(0, want):]
    if len(picked) < SAMPLE_SIZE:  # 'other' was short: fill from all leftovers
        rest = sorted((p, s) for s, ps in by.items() for p in ps)
        random.Random("%s:%s:fill" % (SEED, name)).shuffle(rest)
        picked += rest[:SAMPLE_SIZE - len(picked)]
    rank = stratified_rank(name, picked)
    return [{"path": p, "stratum": s, "rank": rank[p], "edges_and_imports": rank[p] <= EDGE_SUBSET}
            for p, s in sorted(picked)]


def stratified_rank(name, picked):
    """Rank 1..n: round-robin over the strata in precedence order, each stratum in seeded order.
    The edge subset is ranks 1..EDGE_SUBSET; a frozen shrink keeps ranks 1..n'. Both stay stratified."""
    queues = []
    for s, _ in STRATA:
        q = sorted(p for p, ps in picked if ps == s)
        random.Random("%s:%s:rank:%s" % (SEED, name, s)).shuffle(q)
        queues.append(q)
    rank, r = {}, 0
    while any(queues):
        for q in queues:
            if q:
                r += 1
                rank[q.pop(0)] = r
    return rank


def shrink(sample_doc, n, reason):
    """The frozen shrink rule (protocol section 4.2): keep ranks 1..n; the edge subset stays ranks 1..10."""
    kept = [dict(r) for r in sample_doc["files"] if r["rank"] <= n]
    return dict(sample_doc, files=kept, shrunk_to=n, shrink_reason=reason)


def repo_minutes(n, edge_rate, plain_rate):
    """Labelling minutes for one repository kept at ranks 1..n: the edge subset (ranks 1..10) costs the
    edge-file rate, the rest the ordinary-file rate."""
    edge = min(n, EDGE_SUBSET)
    return edge * edge_rate + max(0, n - EDGE_SUBSET) * plain_rate


def shrink_size(edge_rate, plain_rate, budget_minutes=480, repos=5, floor=15):
    """Largest n <= SAMPLE_SIZE whose cost over all repositories fits the per-family budget, using the
    slower family's measured rates for edge-labelled and ordinary files. None means even the floor does
    not fit: stop and ask the owner before any held-out file is labelled."""
    best = None
    for n in range(1, SAMPLE_SIZE + 1):
        if repos * repo_minutes(n, edge_rate, plain_rate) <= budget_minutes:
            best = n
    return best if best is not None and best >= floor else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", required=True, help="directory holding the fetched repositories")
    ap.add_argument("--out", default=os.path.join(ROOT, "labelling", "sample"))
    ap.add_argument("--repos", default="")
    ap.add_argument("--shrink-edge-rate", type=float, default=None,
                    help="slower family's minutes per edge-labelled file from the timed tuning batch")
    ap.add_argument("--shrink-plain-rate", type=float, default=None,
                    help="slower family's minutes per ordinary file from the timed tuning batch")
    a = ap.parse_args()
    lk = corpus.lock()
    only = set(filter(None, a.repos.split(",")))
    os.makedirs(a.out, exist_ok=True)
    import json
    if a.shrink_edge_rate is not None or a.shrink_plain_rate is not None:
        if a.shrink_edge_rate is None or a.shrink_plain_rate is None:
            raise SystemExit("the shrink rule needs both rates")
        n = shrink_size(a.shrink_edge_rate, a.shrink_plain_rate)
        if n is None:
            raise SystemExit("even %d files per repository do not fit: stop and ask the owner" % 15)
        a.shrink_rate = "edge %.1f, ordinary %.1f min/file" % (a.shrink_edge_rate, a.shrink_plain_rate)
        for fn in sorted(os.listdir(a.out)):
            if fn.endswith(".json"):
                path = os.path.join(a.out, fn)
                with open(path, encoding="utf-8") as f:
                    doc = json.load(f)
                doc = shrink(doc, n, "timed batch: %s" % a.shrink_rate)
                with open(path, "w", encoding="utf-8") as f:
                    json.dump(doc, f, indent=2)
                    f.write("\n")
        print("sample kept at ranks 1..%d per repository" % n)
        return
    for cfg in lk["repos"]:
        if cfg["split"] not in SAMPLED_SPLITS or (only and cfg["name"] not in only):
            continue
        root = os.path.join(a.dest, cfg["name"])
        files = corpus.scope_files(root, cfg, lk)
        rows = draw(cfg["name"], [(f, read_source(root, f)) for f in files])
        out = {"repo": cfg["name"], "commit": cfg["commit"], "content_sha256": cfg["content_sha256"],
               "seed": SEED, "sample_size": SAMPLE_SIZE, "edge_subset": EDGE_SUBSET,
               "scope_files": len(files), "files": rows}
        with open(os.path.join(a.out, cfg["name"] + ".json"), "w", encoding="utf-8") as f:
            json.dump(out, f, indent=2)
            f.write("\n")
        print(cfg["name"], len(rows), {s: sum(1 for r in rows if r["stratum"] == s) for s, _ in STRATA})


if __name__ == "__main__":
    main()
