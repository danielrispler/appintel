"""Held-out check: print where Graphify and the direct extractor disagree, for hand
adjudication of the disagreements only (throwaway, research #42).

Usage: python -I disagreements.py <union.json>
"""
import json, sys

u = json.load(open(sys.argv[1]))
for f, v in u.items():
    g, d = v["g"], v["d"]
    gd, dd = {tuple(x) for x in g["defs"]}, {tuple(x) for x in d["defs"]}
    gi, di = set(g["imports"]), set(d["imports"])
    gc, dc = set(g["calls"]), set(d["calls"])
    print("##", f, "| defs both", len(gd & dd), "G only", sorted(gd - dd, key=str), "D only", sorted(dd - gd, key=str))
    print("   imports both", len(gi & di), "G only", sorted(gi - di, key=int), "D only", sorted(di - gi, key=int))
    print("   calls both", len(gc & dc))
    for k in sorted(gc - dc):
        print("   G only", k, g["calls"][k]["line"])
    for k in sorted(dc - gc):
        print("   D only", k, d["calls"][k]["line"])
