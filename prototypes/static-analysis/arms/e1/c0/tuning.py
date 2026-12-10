"""Prepare label-blind tuning candidates, run C0, and score pooled and by repository."""
import argparse
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SA = HERE.parents[2]
sys.path.insert(0, str(SA / "kit"))
import corpus
from common import load_json, read_jsonl, write_jsonl
from draw import ALLOCATION, candidates_for


def score(gold_path, answers, result_path):
    subprocess.run([sys.executable, "-IB", SA / "scorer/e1.py", "--gold", gold_path,
                    "--arm", f"C0={answers}", "--out", result_path], check=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("tuning", type=Path)
    root = ap.parse_args().tuning.resolve(strict=True)
    rows = read_jsonl(root / "gt/flows.jsonl")
    lock = corpus.lock()
    repos = sorted({r["repo"] for r in rows})
    if any(corpus.repo_cfg(r, lock)["split"] != "tuning" for r in repos):
        ap.error("expected tuning rows")
    gold, blind = candidates_for(rows, "tuning", load_json(ALLOCATION)["seed"])
    candidates = root / "candidates_tuning.jsonl"
    gold_path = root / "flows_c0_scoring.jsonl"
    write_jsonl(candidates, blind)
    write_jsonl(gold_path, gold)
    run = subprocess.run([HERE / "run.sh", root / "corpus", candidates],
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if run.returncode:
        raise SystemExit(run.stderr or f"C0 exited {run.returncode}")
    answers = [json.loads(s) for s in run.stdout.splitlines()]
    if [r["candidate_id"] for r in answers] != [r["candidate_id"] for r in blind]:
        raise SystemExit("answer sequence differs from the input")
    parsed = {(r["repo"], r["path"]): r["status"] for r in map(json.loads, run.stderr.splitlines())}
    raw = root / "raw/C0"
    result_dir = root / "results"
    result_dir.mkdir(exist_ok=True)
    write_jsonl(raw / "tuning.jsonl", answers)
    score(gold_path, raw / "tuning.jsonl", result_dir / "c0-tuning.json")
    for repo in repos:
        subset = [g for g in gold if g["repo"] == repo]
        ids = {r["candidate_id"] for r in subset}
        repo_gold = root / f"flows_c0_scoring_{repo}.jsonl"
        repo_raw = raw / repo
        write_jsonl(repo_gold, subset)
        write_jsonl(repo_raw / "rows.jsonl", (r for r in answers if r["candidate_id"] in ids))
        score(repo_gold, repo_raw / "rows.jsonl", result_dir / f"c0-{repo}.json")
        paths = corpus.scope_files(root / "corpus" / repo, corpus.repo_cfg(repo, lock), lock)
        write_jsonl(repo_raw / "manifest.jsonl", ({"path": rel, "status": parsed.get((repo, rel), "not_seen")}
                                                  for rel in paths))


if __name__ == "__main__":
    main()
