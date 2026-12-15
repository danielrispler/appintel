"""Score a run of run.py, after posthoc.py, with scorer/e1.py. The labels are opened only here.

usage: score.py TUNING_DIR RUN_DIR RESULT.json
"""
import subprocess
import sys
import tempfile
from pathlib import Path

SA = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(SA / "kit"))
from common import load_json, read_jsonl, write_jsonl
from draw import ALLOCATION, candidates_for

ARMS = ("O1", "KO-rules", "KO-anchored", "Direct-anchored", "KO-anchored+call")


def main():
    tuning, run, result = map(Path, sys.argv[1:])
    gold, blind = candidates_for(read_jsonl(tuning / "gt/flows.jsonl"), "tuning", load_json(ALLOCATION)["seed"])
    if blind != read_jsonl(tuning / "candidates_tuning.jsonl"):
        raise SystemExit("candidate list differs from the neutral-ID draw")
    with tempfile.TemporaryDirectory() as tmp:
        goldfile = Path(tmp) / "gold.jsonl"
        write_jsonl(goldfile, gold)
        args = [a for arm in ARMS for a in ("--arm", f"{arm}={run / arm}.jsonl")]
        subprocess.run([sys.executable, "-IB", SA / "scorer/e1.py", "--gold", goldfile, *args, "--out", result], check=True)


if __name__ == "__main__":
    main()
