"""Fill the Oxc extractor's `unresolved` key fields with the TypeScript 6 and 7.1 checkers and compare them.

usage: run.py WORK REPO_ROOT_DIR TS6_PACKAGE TS71_PACKAGE REPO...
WORK/x-<repo>/{pred,manifest}.jsonl is e2_emit output. Writes WORK/fills-<repo>.jsonl (the TypeScript 6 fills).
"""
import collections
import json
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
M3 = ("orm_site", "outbound_call")


def rows(path):
    with open(path) as stream:
        return [json.loads(line) for line in stream]


def ask(cmd, payload):
    started = time.monotonic()
    out = subprocess.run(cmd, input=payload, capture_output=True, text=True)
    if out.returncode:
        raise SystemExit(out.stderr[-2000:])
    return json.loads(out.stdout.removeprefix("first\n")), time.monotonic() - started


def main():
    work, corpus, ts6, ts7, *repos = sys.argv[1:]
    for repo in repos:
        facts = rows(f"{work}/x-{repo}/pred.jsonl")
        asked = [(f, k) for f in facts for k, v in f["key"].items() if v == "unresolved"]
        parsed = [m["path"] for m in rows(f"{work}/x-{repo}/manifest.jsonl") if m["status"] == "parsed"]
        payload = json.dumps(dict(parsed=parsed, queries=[
            dict(unit=f["unit"], key=f["key"], field=k, **{"class": f["class"]}) for f, k in asked]))
        root = f"{corpus}/{repo}"
        six, s6 = ask(["node", HERE / "host.cjs", root, f"{ts6}/lib"], payload)
        seven, s7 = ask(["node", HERE / "host7.mjs", root, ts7], payload)
        assert len(asked) == len(six["values"]) == len(seven["values"])
        count, agree = collections.Counter(), collections.Counter()
        with open(f"{work}/fills-{repo}.jsonl", "w") as out:
            for (f, k), a, b in zip(asked, six["values"], seven["values"]):
                count[f"{f['class']}.{k}", "asked"] += 1
                count[f"{f['class']}.{k}", "filled"] += a is not None
                if f["class"] in M3:
                    agree["equal" if a == b else "differ"] += 1
                if a is not None:
                    out.write(json.dumps({"unit": f["unit"], "class": f["class"], "key": f["key"], "changed": {k: a}}) + "\n")
        print(repo, {c: f"{count[c, 'filled']}/{n}" for (c, w), n in count.items() if w == "asked"},
              "TS6 vs TS7.1 on M3 classes:", dict(agree), "TS7.1 errors:", seven["errors"],
              f"wall s: TS6 {s6:.2f} (all classes), TS7.1 {s7:.2f} (M3 classes); RPCs {seven['timing']['totals']['requestCount']}")


if __name__ == "__main__":
    main()
