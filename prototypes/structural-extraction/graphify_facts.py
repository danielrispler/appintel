"""Project a Graphify graph.json onto the three fact types for given files (throwaway, #42).

Output per file (JSON lines):
  defs:    [{name, line, id}]           code nodes whose source_file is the file (file node excluded)
  imports: [{line, target, target_file}] edges relation in {imports, imports_from, re_exports, dynamic_import}
  calls:   [{line, caller, callee, target_file, relation, confidence}] edges relation in {calls, indirect_call}

Usage: python -I graphify_facts.py <graph.json> <repo-prefix> <file>...   (file paths repo-relative)
"""
import json, sys

IMPORT_REL = {"imports", "imports_from", "re_exports", "dynamic_import"}
CALL_REL = {"calls", "indirect_call"}


def line(loc):
    return int(loc[1:]) if loc and loc.startswith("L") else None


def is_file_node(n):
    lab, f = n.get("label", ""), n.get("source_file") or ""
    return lab == f.split("/")[-1] or "/" in lab


def load(graph_path):
    g = json.load(open(graph_path))
    nodes = {n["id"]: n for n in g["nodes"]}
    return g, nodes


def facts(g, nodes, files):
    out = {f: {"defs": [], "imports": [], "calls": []} for f in files}
    for n in g["nodes"]:
        f = n.get("source_file")
        if f in out and n.get("file_type") == "code" and not is_file_node(n):
            out[f]["defs"].append({"name": n["label"], "line": line(n.get("source_location")), "id": n["id"]})
    for e in g["links"]:
        f = e.get("source_file")
        if f not in out:
            continue
        tgt = nodes.get(e["target"], {})
        src = nodes.get(e["source"], {})
        rec = {
            "line": line(e.get("source_location")),
            "source": "<module>" if src and is_file_node(src) else src.get("label", e["source"]),
            "target": tgt.get("label", e["target"]),
            "target_id": e["target"],
            "target_file": tgt.get("source_file"),
            "relation": e["relation"],
            "confidence": e.get("confidence"),
        }
        if e["relation"] in IMPORT_REL:
            out[f]["imports"].append(rec)
        elif e["relation"] in CALL_REL:
            out[f]["calls"].append(rec)
    return out


if __name__ == "__main__":
    g, nodes = load(sys.argv[1])
    files = sys.argv[2:]
    print(json.dumps(facts(g, nodes, files), indent=1))
