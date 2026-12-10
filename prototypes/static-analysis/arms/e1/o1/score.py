"""Score a completed tuning run. Gold is opened only by this separate harness."""
import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

SA = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(SA / "kit"))
from common import load_json, read_jsonl, write_jsonl
from draw import ALLOCATION, candidates_for
sys.path.insert(0, str(SA / "scorer"))
from stitch import score_pairs


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("tuning", type=Path)
    ap.add_argument("run", type=Path)
    ap.add_argument("results", type=Path)
    a = ap.parse_args()
    gold, candidates = candidates_for(read_jsonl(a.tuning / "gt/flows.jsonl"), "tuning",
                                      load_json(ALLOCATION)["seed"])
    if candidates != read_jsonl(a.tuning / "candidates_tuning.jsonl"):
        ap.error("candidate list differs from the neutral-ID draw")
    rows = read_jsonl(a.run / "rows.jsonl")
    if [r["candidate_id"] for r in rows] != [c["candidate_id"] for c in candidates]:
        ap.error("answers and candidate roster differ")
    a.results.mkdir(exist_ok=True, parents=True)
    http_scores = {}
    facts = read_jsonl(a.tuning / "gt/facts.jsonl")
    with tempfile.TemporaryDirectory() as tmp:
        for repo in [None] + sorted({c["repo"] for c in candidates}):
            subset = [g for g in gold if repo is None or g["repo"] == repo]
            goldfile = Path(tmp) / "gold.jsonl"
            write_jsonl(goldfile, subset)
            answers = (a.run / repo if repo else a.run) / "rows.jsonl"
            result = a.results / f"o1-{repo or 'tuning'}.json"
            subprocess.run([sys.executable, "-IB", SA / "scorer/e1.py", "--gold", goldfile,
                            "--arm", f"O1={answers}", "--out", result], check=True)
            if repo:
                pairs = a.run / repo / "http-pairs.jsonl"
                # Both tuning applications combine their HTTP clients and routes in the web component.
                subprocess.run(["/usr/bin/sandbox-exec", "-D", f"SCRATCH={pairs.parent.resolve()}",
                                "-f", SA / "arms/e1/prerun.sb", sys.executable, "-IB",
                                SA / "methods/e1/http_match.py", SA / "raw/X" / repo / "pred.jsonl",
                                repo, "web", "web", pairs], check=True)
                http_scores[repo] = score_pairs(facts, repo, read_jsonl(pairs))
            print(repo or "pooled", json.dumps(load_json(result)["O1"]["metrics"], sort_keys=True))
    (a.results / "o1-http-tuning.json").write_text(json.dumps(http_scores, indent=2) + "\n")


if __name__ == "__main__":
    main()
