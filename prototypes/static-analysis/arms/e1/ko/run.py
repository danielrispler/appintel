"""K-stitch on Opengrep (#108): answer the E1 candidates with three arms. Label-blind.

usage: run.py CORPUS CANDIDATES.jsonl X_DIR NEW_OUTPUT_DIR OPENGREP_BINARY
"""
import importlib.util
import json
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
SA = HERE.parents[2]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sys.path[:0] = [str(SA / "arms/e1/o1"), str(SA / "kit"), str(SA / "methods/e1")]
o1 = load("o1_run", SA / "arms/e1/o1/run.py")
from common import read_jsonl, span_text, write_jsonl
from kstitch import SegmentGraph, answer as stitch
from rules import rules as o1_rules, sanitisers


def anchor(span, source):
    """A pattern that matches only this span: PCRE's \\K drops everything before it from the match."""
    text = span_text(source, span)
    return {"patterns": [{"pattern-regex": r"\A(?:[^\n]*\n){%d}[^\n]{%d}\K%s" % (
        span["sl"] - 1, span["sc"] - 1, re.escape(text))}]}


def anchored_rule(query, folder):
    def end(name):
        span = query[name]["span"]
        return anchor(span, (folder / span["path"]).read_bytes().decode())
    return {"id": re.sub(r"[^a-z0-9]+", "-", query["candidate_id"].lower()), "mode": "taint",
            "languages": ["typescript", "javascript"], "severity": "INFO", "message": "anchored",
            "options": {"taint_interfile": True}, "pattern-sources": [dict(end("source"), exact=True)],
            "pattern-sanitizers": sanitisers(), "pattern-sinks": [end("sink")]}


def main():
    corpus, candidates, x, out, engine = map(Path, sys.argv[1:])
    corpus, out = corpus.resolve(strict=True), out.resolve()
    if corpus == out or corpus in out.parents:
        raise SystemExit("output must be outside the corpus")
    out.mkdir()
    tmp = out / "tmp"
    tmp.mkdir()
    env = {"PATH": "/usr/bin:/bin", "HOME": str(tmp), "TMPDIR": str(tmp),
           "OPENGREP_SEND_METRICS": "off", "SEMGREP_SEND_METRICS": "off"}
    candidates = read_jsonl(candidates)
    rows, segments, cost = {}, [], {}
    for repo in sorted({c["repo"] for c in candidates}):
        mine, folder = [c for c in candidates if c["repo"] == repo], corpus / repo

        def is_rest(span):
            return span_text((folder / span["path"]).read_bytes().decode(), span).lstrip().startswith("...")
        graph = SegmentGraph(read_jsonl(x / repo / "declarations.jsonl"), read_jsonl(x / repo / "pred.jsonl"), is_rest)
        plans = {c["candidate_id"]: graph.plan(c) for c in mine}
        queries = [q for p in plans.values() for q in p["queries"].values()]
        scans = {}
        for name, ruleset in (("rules", o1_rules()),
                              ("anchored", {"rules": [anchored_rule(q, folder) for q in mine + queries]})):
            rulefile = out / f"{repo}-{name}.json"
            rulefile.write_text(json.dumps(ruleset))
            start = time.monotonic()
            scans[name] = o1.scan(corpus, repo, out / f"{repo}-{name}", engine, rulefile, env, mine + queries)
            cost[f"{repo}/{name}"] = {"rules": len(ruleset["rules"]), "seconds": round(time.monotonic() - start, 2)}
        for arm, name in (("KO-rules", "rules"), ("KO-anchored", "anchored")):
            parts = {q["candidate_id"]: dict(o1.answer(q, scans[name], folder), arm=arm) for q in queries}
            segments.extend(parts.values())
            rows.update({(arm, c["candidate_id"]): dict(stitch(c, plans[c["candidate_id"]], parts), arm=arm)
                         for c in mine})
        for arm, name in (("O1", "rules"), ("Direct-anchored", "anchored")):
            rows.update({(arm, c["candidate_id"]): dict(o1.answer(c, scans[name], folder), arm=arm) for c in mine})
        write_jsonl(out / f"{repo}-plans.jsonl", ({"candidate_id": k, **v} for k, v in plans.items()))
    for arm in ("O1", "KO-rules", "KO-anchored", "Direct-anchored"):
        write_jsonl(out / f"{arm}.jsonl", (rows[arm, c["candidate_id"]] for c in candidates))
    write_jsonl(out / "segments.jsonl", segments)
    (out / "cost.json").write_text(json.dumps(cost, indent=2) + "\n")


if __name__ == "__main__":
    main()
