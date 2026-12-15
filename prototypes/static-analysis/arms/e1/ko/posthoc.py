"""Post-hoc sensitivity, not the scored result: KO-anchored with each joined call site added to the path.

kstitch.py joins an argument to a parameter without recording the call between them, so a label whose
required crossing covers only the callee name cannot be credited. Needs no engine run.

usage: posthoc.py X_DIR RUN_DIR      (writes RUN_DIR/KO-anchored+call.jsonl)
"""
import json
import sys
from pathlib import Path

SA = Path(__file__).resolve().parents[3]
sys.path[:0] = [str(SA / "kit"), str(SA / "methods/e1")]
from common import read_jsonl, write_jsonl
from kstitch import answer

x, run = map(Path, sys.argv[1:])
segments = {s["candidate_id"]: s for s in read_jsonl(run / "segments.jsonl") if s["arm"] == "KO-anchored"}
rows = {}
for repo in ("codu", "seanotes"):
    calls = {json.dumps(a, sort_keys=True): e["unit"] for e in read_jsonl(x / repo / "pred.jsonl")
             if e["class"] == "call_edge" for a in e["attrs"]["arguments"]}
    for plan in read_jsonl(run / f"{repo}-plans.jsonl"):
        for qid in {q for chain in plan["chains"] for q in chain[:-1]}:
            unit = calls[json.dumps(plan["queries"][qid]["sink"]["span"], sort_keys=True)]
            point = {"path": unit["path"], "line": unit["sl"], "col": unit["sc"]}
            segments[qid]["paths"] = [p + [point] for p in segments[qid]["paths"]]
        rows[plan["candidate_id"]] = dict(answer(plan, plan, segments), arm="KO-anchored+call")
order = [r["candidate_id"] for r in read_jsonl(run / "KO-anchored.jsonl")]
write_jsonl(run / "KO-anchored+call.jsonl", (rows[c] for c in order))
