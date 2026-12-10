"""Seeded, stratified sample of production files for exhaustive E2 fact labelling (protocol section 4).

Per repository: SAMPLE_SIZE files, drawn per stratum (first matching predicate wins) up to the
stratum quota; a short stratum gives its shortfall to 'other'; if 'other' is short too, the rest is
drawn from all remaining files. EDGE_SUBSET files of the sample (a second seeded shuffle) also get
call-edge and import-resolution labels.

  python3 -I kit/sample.py --dest CORPUS_DIR --out labelling/sample [--repos a,b]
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
    order = list(picked)
    random.Random("%s:%s:edges" % (SEED, name)).shuffle(order)
    edge_set = {p for p, _ in order[:EDGE_SUBSET]}
    return [{"path": p, "stratum": s, "edges_and_imports": p in edge_set} for p, s in sorted(picked)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", required=True, help="directory holding the fetched repositories")
    ap.add_argument("--out", default=os.path.join(ROOT, "labelling", "sample"))
    ap.add_argument("--repos", default="")
    a = ap.parse_args()
    lk = corpus.lock()
    only = set(filter(None, a.repos.split(",")))
    os.makedirs(a.out, exist_ok=True)
    import json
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
