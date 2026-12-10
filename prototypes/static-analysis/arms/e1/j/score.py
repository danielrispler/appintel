"""Score the exact tuning list and archive the raw evidence without publishing the labels."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
SA = HERE.parents[2]
sys.path.insert(0, str(SA / "kit"))
from common import read_jsonl, write_jsonl
from draw import ALLOCATION, candidates_for
import corpus


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tuning",type=Path)
    parser.add_argument("runs",type=Path,help="parent of J0, J1, K-stitch output directories")
    parser.add_argument("destination",type=Path,help="static-analysis root for raw/ and results/tuning/")
    a = parser.parse_args()
    gold, blind = candidates_for(read_jsonl(a.tuning / "gt/flows.jsonl"),"tuning",
                                 json.loads(Path(ALLOCATION).read_text())["seed"])
    if blind != read_jsonl(a.tuning / "candidates_tuning.jsonl"):
        raise ValueError("tuning gold draw differs from supplied blind input")
    repos = sorted({q["repo"] for q in blind})
    if any(corpus.repo_cfg(r)["split"] != "tuning" for r in repos):
        raise ValueError("tuning only")
    arms = ("J0","J1","K-stitch")
    for arm in arms:
        src = a.runs / arm
        answers = read_jsonl(src / "rows.jsonl")
        if [q["candidate_id"] for q in answers] != [q["candidate_id"] for q in blind]:
            raise ValueError(f"{arm}: incomplete or reordered answers")
        raw = a.destination / "raw" / arm
        raw.mkdir(parents=True,exist_ok=True)
        for file in ["cost.json","rss.jsonl","query.log"] + (["segments.jsonl","plans.jsonl"] if arm == "K-stitch" else []):
            shutil.copyfile(src/file,raw/("tuning-"+file))
        for r in repos:
            dest = raw / r
            dest.mkdir(exist_ok=True)
            for name,target in (("rows.jsonl","tuning.jsonl"),("manifest.jsonl","tuning-manifest.jsonl")):
                shutil.copyfile(src/r/name,dest/target)
    results = a.destination / "results/tuning"
    results.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for repo in [None,*repos]:
            scoring_gold = Path(tmp) / "gold.jsonl"
            write_jsonl(scoring_gold,(g for g in gold if not repo or g["repo"] == repo))
            arm_args = []
            for arm in arms:
                rows = a.runs / arm / (repo or "") / "rows.jsonl"
                arm_args.extend(["--arm",f"{arm}={rows}"])
            subprocess.run([sys.executable,"-IB",SA/"scorer/e1.py","--gold",scoring_gold,*arm_args,
                            "--out",results / f"j-{repo or 'tuning'}.json"],check=True)


if __name__ == "__main__":
    main()
