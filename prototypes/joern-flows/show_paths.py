"""Print the shortest path Joern returned for each verified label (verify-*.jsonl).

usage: python3 -I show_paths.py <verify-*.jsonl> [...]
"""
import json
import sys

for path in sys.argv[1:]:
    for line in open(path):
        d = json.loads(line)
        if not d["flows"]:
            print(f"{d['id']}\tmissed (sources={d['sources']} sinks={d['sinks']})")
            continue
        steps = []
        for e in d["path"]:
            code = e["code"].replace("\n", " ")[:40]
            steps.append(f"{e['file']}:{e['line']}:{e['col']} `{code}`")
        print(f"{d['id']}\t{len(d['path'])} steps\t" + " -> ".join(steps))
