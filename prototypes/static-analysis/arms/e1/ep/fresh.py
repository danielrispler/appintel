"""Build the fresh gold and its label-blind candidate list, outside the repository. Prints counts only.

usage: fresh.py CORPUS GT_DIR NEW_OUTPUT_DIR
"""
import collections
import sys
from pathlib import Path

SA = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(SA / "kit"))
from common import read_jsonl, tree_manifest, write_jsonl
from corpus import lock, repo_cfg, scope_files
from draw import candidates_for, dedup

corpus, gt, out = map(Path, sys.argv[1:])
for repo in ("ecom", "chadnext", "skateshop"):
    cfg = repo_cfg(repo, lock())
    if tree_manifest(str(corpus / repo), scope_files(corpus / repo, cfg))[0] != cfg["content_sha256"]:
        raise SystemExit(f"{repo}: corpus differs from the lock")
pool = [r for r in read_jsonl(gt / "adjudication/ecom-heldout/frozen/accepted-heldout-ecom.jsonl")
        if r["kind"] == "flow" and r["status"] == "accepted"]
verdicts = {v["id"]: v["verdict"] for v in read_jsonl(gt / "labelling/flows/claude/chadnext.verdicts.jsonl")}
for r in read_jsonl(gt / "labelling/flows/codex/chadnext.flows.jsonl"):
    if (verdicts[r["id"]] == "flow") == (r["polarity"] == "positive"):
        pool.append(r)
pool += read_jsonl(gt / "labelling/flows/codex/skateshop.flows.jsonl")
gold, blind = candidates_for(dedup(pool), "fresh", "appintel-190")
for rows in (gold, blind):
    for r in rows:
        r["candidate_id"] = r["candidate_id"].replace("E1-T-", "EP-F-")
out.mkdir()
write_jsonl(out / "gold.jsonl", gold)
write_jsonl(out / "gold-two-family.jsonl", (g for g in gold if g["repo"] != "skateshop"))
write_jsonl(out / "candidates.jsonl", blind)
for key, n in sorted(collections.Counter((g["repo"], g["polarity"]) for g in gold).items()):
    print(*key, n)
