"""Answer candidates with O1, EP and EP+R. Label-blind. usage: run.py CORPUS CANDIDATES.jsonl NEW_OUTPUT_DIR OPENGREP_BINARY"""
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from exact import ko, ruleset

corpus, candidates, out, engine = map(Path, sys.argv[1:])
corpus, out = corpus.resolve(strict=True), out.resolve()
if corpus == out or corpus in out.parents:
    raise SystemExit("output must be outside the corpus")
out.mkdir()
tmp = out / "tmp"
tmp.mkdir()
env = {"PATH": "/usr/bin:/bin", "HOME": str(tmp), "TMPDIR": str(tmp),
       "OPENGREP_SEND_METRICS": "off", "SEMGREP_SEND_METRICS": "off"}
candidates = ko.read_jsonl(candidates)
rows, cost = {}, {}
for repo in sorted({c["repo"] for c in candidates}):
    mine, folder = [c for c in candidates if c["repo"] == repo], corpus / repo
    for arm, rules in (("O1", ko.o1_rules()), ("EP", ruleset(mine, folder, False)), ("EP+R", ruleset(mine, folder, True))):
        rulefile = out / f"{repo}-{arm}.json"
        rulefile.write_text(json.dumps(rules))
        start = time.monotonic()
        scan = ko.o1.scan(corpus, repo, out / f"{repo}-{arm}", engine, rulefile, env, mine)
        cost[f"{repo}/{arm}"] = {"rules": len(rules["rules"]), "seconds": round(time.monotonic() - start, 2)}
        rows.update({(arm, c["candidate_id"]): dict(ko.o1.answer(c, scan, folder), arm=arm) for c in mine})
for arm in ("O1", "EP", "EP+R"):
    ko.write_jsonl(out / f"{arm}.jsonl", (rows[arm, c["candidate_id"]] for c in candidates))
(out / "cost.json").write_text(json.dumps(cost, indent=2) + "\n")
