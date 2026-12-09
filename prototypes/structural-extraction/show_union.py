"""Print the union of both tools' facts for one file, tagged G (Graphify) / D (direct),
as the starting point for the hand check (throwaway, research #42).

Usage: python -I show_union.py <union.json> <repo/path> [--sites]
"""
import json, sys

u = json.load(open(sys.argv[1]))[sys.argv[2]]
g, d = u["g"], u["d"]


def tag(x, a, b):
    return ("G" if x in a else "-") + ("D" if x in b else "-")


gd, dd = {tuple(x) for x in g["defs"]}, {tuple(x) for x in d["defs"]}
print("DEFS")
for x in sorted(gd | dd, key=lambda t: (t[1] or 0, t[0])):
    print(" ", tag(x, gd, dd), x)
print("IMPORTS (line: G targets | D target)")
for k in sorted(set(g["imports"]) | set(d["imports"]), key=int):
    print(f"  {k}: {g['imports'].get(k)} | {d['imports'].get(k)}")
print("CALL EDGES (caller|target_file|target)")
for k in sorted(set(g["calls"]) | set(d["calls"])):
    print(" ", tag(k, g["calls"], d["calls"]), k, (g["calls"].get(k) or d["calls"].get(k))["line"])
if "--sites" in sys.argv:
    print("DIRECT CALL SITES (unresolved)")
    for s in d["sites_list"]:
        if not s[3]:
            print("  ", s[:3])
