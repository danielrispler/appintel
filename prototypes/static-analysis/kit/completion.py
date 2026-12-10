"""Completion records for E2 fact labelling (protocol section 4.2).

Each family keeps one row per (sampled file, applicable class):
  {"labeller", "repo", "path", "class", "status": "complete" | "incomplete", "count": int}
"complete" with count 0 is an explicit zero: the file was read for that class and has no fact.
Edge classes apply only to files in the edge subset.

  completion.py roster --sample-dir labelling/sample --labeller codex --out codex_completion.jsonl
  completion.py check  --sample-dir labelling/sample --completion codex_completion.jsonl --labels codex_facts.jsonl
  completion.py merge  --completion codex_completion.jsonl agy_completion.jsonl --out gt_completion.jsonl

A (file, class) is complete in the ground truth only when every family marked it complete.
"""
import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_json, read_jsonl, write_jsonl  # noqa: E402
from schema import EDGE_CLASSES, FACT_CLASSES  # noqa: E402


def load_samples(sample_dir):
    out = {}
    for fn in sorted(os.listdir(sample_dir)):
        if fn.endswith(".json"):
            doc = load_json(os.path.join(sample_dir, fn))
            out[doc["repo"]] = {r["path"]: r for r in doc["files"]}
    return out


def applicable(samples):
    rows = []
    for repo in sorted(samples):
        for path, r in sorted(samples[repo].items()):
            for cls in FACT_CLASSES:
                if cls in EDGE_CLASSES and not r["edges_and_imports"]:
                    continue
                rows.append((repo, path, cls))
    return rows


def roster(samples, labeller):
    return [{"labeller": labeller, "repo": r, "path": p, "class": c, "status": "incomplete", "count": None}
            for r, p, c in applicable(samples)]


def check(samples, rows, labels):
    """Every applicable (file, class) has exactly one row; a complete row's count equals the family's labels."""
    errs = []
    want = set(applicable(samples))
    seen = {}
    for r in rows:
        k = (r["repo"], r["path"], r["class"])
        if k not in want:
            errs.append("row outside the applicable set: %s" % (k,))
        if k in seen:
            errs.append("duplicate row: %s" % (k,))
        seen[k] = r
        if r["status"] not in ("complete", "incomplete"):
            errs.append("bad status at %s" % (k,))
    for k in sorted(want - set(seen)):
        errs.append("missing row: %s" % (k,))
    counts = {}
    for lab in labels:
        k = (lab["repo"], lab["unit"]["path"], lab["class"])
        counts[k] = counts.get(k, 0) + 1
    for k, r in seen.items():
        if r["status"] == "complete" and r.get("count") != counts.get(k, 0):
            errs.append("count %r != %d labels at %s" % (r.get("count"), counts.get(k, 0), k))
    for k in counts:
        if k in want and seen.get(k, {}).get("status") != "complete":
            errs.append("labels in a file/class not marked complete: %s" % (k,))
    return errs


SECOND_FAMILIES = ("agy", "claude")


def merge(family_rows, single_family_repos=()):
    """Ground-truth completion (Amendment A1).
    - Two-family repositories: complete only where codex AND a second family (Gemini or the Claude
      fallback, whichever labelled that file) are complete.
    - single_family_repos (tuning): complete where codex is complete; marked single_family."""
    st = {}
    for r in family_rows:
        fam = "second" if r["labeller"] in SECOND_FAMILIES else r["labeller"]
        k = (r["repo"], r["path"], r["class"])
        prev = st.setdefault(fam, {}).get(k)
        st[fam][k] = "complete" if "complete" in (prev, r["status"]) else r["status"]
    keys = set().union(*[set(v) for v in st.values()]) if st else set()
    out = []
    for k in sorted(keys):
        single = k[0] in single_family_repos
        if single:
            done = st.get("codex", {}).get(k) == "complete"
        else:
            done = st.get("codex", {}).get(k) == "complete" and st.get("second", {}).get(k) == "complete"
        row = {"repo": k[0], "path": k[1], "class": k[2], "status": "complete" if done else "incomplete"}
        if single:
            row["single_family"] = True
        out.append(row)
    return out


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("roster"); r.add_argument("--sample-dir", required=True); r.add_argument("--labeller", required=True); r.add_argument("--out", required=True)
    c = sub.add_parser("check"); c.add_argument("--sample-dir", required=True); c.add_argument("--completion", required=True); c.add_argument("--labels", required=True)
    m = sub.add_parser("merge"); m.add_argument("--completion", nargs="+", required=True); m.add_argument("--out", required=True)
    a = ap.parse_args()
    if a.cmd == "roster":
        write_jsonl(a.out, roster(load_samples(a.sample_dir), a.labeller))
    elif a.cmd == "check":
        errs = check(load_samples(a.sample_dir), read_jsonl(a.completion), read_jsonl(a.labels))
        for e in errs:
            print("FAIL", e)
        print("%d problems" % len(errs))
        sys.exit(1 if errs else 0)
    else:
        rows = merge([x for p in a.completion for x in read_jsonl(p)])
        write_jsonl(a.out, rows)
        print("complete %d of %d" % (sum(r["status"] == "complete" for r in rows), len(rows)))


if __name__ == "__main__":
    main()
