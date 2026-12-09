"""Normalise Graphify and direct tree-sitter facts, then dump a union for hand-checking
or score both against the hand-checked reference (throwaway, research #42).

Normalised facts (tool-neutral keys):
  def    = (name, start_line)
  import = statement start line (Graphify edges are mapped to the import statement whose
           line range contains the edge line)
  call   = (caller_name, target_file, target_name)  -- resolved in-repo call edges only;
           Graphify keeps one edge per (caller, callee) pair, so the direct output is
           collapsed the same way before scoring.

Usage:
  python -I compare.py <real-src> <graphify-out> <sample.json> dump  <out.json>
  python -I compare.py <real-src> <graphify-out> <sample.json> score <reference.json>
"""
import json, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import direct_extract as dx  # noqa: E402
import graphify_facts as gf  # noqa: E402


def gname(label):
    return label.rstrip(")").rstrip("(").lstrip(".") if label else label


def collect(src, gout, sample):
    res = {}
    for lang, files in sample.items():
        by_repo = {}
        for f in files:
            repo, rel = f.split("/", 1)
            by_repo.setdefault(repo, []).append(rel)
        for repo, rels in by_repo.items():
            g, nodes = gf.load(os.path.join(gout, repo, "graph.json"))
            gfacts = gf.facts(g, nodes, rels)
            idx = dx.Index(os.path.join(src, repo), lang)
            for rel in rels:
                ff = idx.files[rel]
                ff.extract_calls(idx)
                res[f"{repo}/{rel}"] = {"lang": lang, "g": norm_g(gfacts[rel], ff, nodes), "d": norm_d(ff, idx)}
    return res


def stmt_line(ff, line):
    for imp in ff.imports:
        if imp["line"] <= line <= imp["end_line"]:
            return imp["line"]
    return line


def norm_g(fx, ff, nodes):
    defs = sorted({(gname(d["name"]), d["line"]) for d in fx["defs"]}, key=lambda x: (x[1] or 0, x[0]))
    imports = {}
    for e in fx["imports"]:
        if e["line"] is None:
            continue
        tf = e["target_file"]
        code = tf and tf.endswith((".ts", ".tsx", ".js", ".py", ".go"))
        imports.setdefault(stmt_line(ff, e["line"]), []).append(tf if code else "ext:" + (tf or e["target"]))
    calls = {}
    for e in fx["calls"]:
        if not e["target_file"]:
            continue  # edge to an external node (e.g. 'logging'); outside the in-repo call fact
        k = (gname(e["source"]), e["target_file"] or "", gname(e["target"]))
        calls.setdefault(k, {"line": e["line"], "conf": e["confidence"]})
    return {"defs": defs, "imports": {str(k): sorted(set(v)) for k, v in sorted(imports.items())},
            "calls": {"|".join(k): v for k, v in sorted(calls.items())}}


def norm_d(ff, idx):
    defs = sorted({(d["name"], d["line"]) for d in ff.defs}, key=lambda x: (x[1], x[0]))
    imports = {}
    for i in ff.imports:
        imports.setdefault(str(i["line"]), []).append(i["target_file"] or ("ext:" + i["module"]))
    calls, sites = {}, 0
    for c in ff.calls:
        sites += 1
        if not c["target"]:
            continue
        tfile, tq = c["target"].split("::")
        caller = c["caller"].split(".")[-1]
        k = (caller, tfile, tq.split(".")[-1])
        calls.setdefault(k, {"line": c["line"], "conf": c["confidence"]})
    return {"defs": defs, "imports": imports, "calls": {"|".join(k): v for k, v in sorted(calls.items())},
            "sites": sites, "sites_list": [(c["line"], c["text"], c["caller"].split(".")[-1], c["target"]) for c in ff.calls]}


def prf(found, ref):
    tp = len(found & ref)
    p = tp / len(found) if found else None
    r = tp / len(ref) if ref else None
    return tp, len(found), len(ref), p, r


def import_ok(ref_target, found_targets):
    """Resolution check for one import statement found by a tool."""
    internal = [t for t in found_targets if not t.startswith("ext:")]
    if ref_target is None:
        return not internal
    return any(t == ref_target or os.path.dirname(t) == ref_target for t in internal)


def score(res, ref):
    rows = {}

    def add(key, tp, nf, nr):
        acc = rows.setdefault(key, [0, 0, 0])
        acc[0] += tp; acc[1] += nf; acc[2] += nr

    for f, v in res.items():
        if f not in ref:
            continue
        R = ref[f]
        lang = v["lang"]
        rdefs = {tuple(d) for d in R["defs"]}
        out_of_scope = {tuple(d) for d in R.get("defs_out_of_scope", [])}
        rimps = {int(x[0]): x[1] for x in R["imports"]}
        rcalls = {tuple(c[:3]) for c in R["calls"]}
        rcalls_name = {tuple(c[:3]) for c in R["calls"] if c[3] == "name"}
        for tool in ("g", "d"):
            T = v[tool]
            tdefs = {tuple(d) for d in T["defs"]} - out_of_scope
            add((lang, tool, "defs (name+line)"), *prf(tdefs, rdefs)[:3])
            add((lang, tool, "defs (name only)"), *prf({n for n, _ in tdefs}, {n for n, _ in rdefs})[:3])
            timps = {int(k): t for k, t in T["imports"].items()}
            add((lang, tool, "imports"), *prf(set(timps), set(rimps))[:3])
            both = set(timps) & set(rimps)
            add((lang, tool, "import target ok"), sum(import_ok(rimps[k], timps[k]) for k in both), len(both), len(both))
            tcalls = {tuple(k.split("|")) for k in T["calls"]}
            add((lang, tool, "calls (all)"), *prf(tcalls, rcalls)[:3])
            add((lang, tool, "calls (name-kind)"), len(tcalls & rcalls_name), 0, len(rcalls_name))
    return rows


def main():
    src, gout, sample_p, mode, path = sys.argv[1:6]
    sample = json.load(open(sample_p))
    res = collect(src, gout, sample)
    if mode == "dump":
        json.dump(res, open(path, "w"), indent=1)
        return
    ref = json.load(open(path))
    rows = score(res, ref)
    print(f"{'lang':4} {'tool':9} {'fact':10} {'TP':>4} {'found':>5} {'ref':>4} {'P':>6} {'R':>6}")
    for (lang, tool, fact), (tp, nf, nr) in sorted(rows.items()):
        p = f"{tp / nf:.2f}" if nf else "-"
        r = f"{tp / nr:.2f}" if nr else "-"
        print(f"{lang:4} {'graphify' if tool == 'g' else 'direct':9} {fact:10} {tp:4} {nf:5} {nr:4} {p:>6} {r:>6}")
    if len(sys.argv) > 6:  # per-file diff
        for f, v in res.items():
            R = ref.get(f)
            if not R:
                continue
            rc = {tuple(c[:3]) for c in R["calls"]}
            for tool in ("g", "d"):
                tc = {tuple(k.split("|")) for k in v[tool]["calls"]}
                td = {tuple(d) for d in v[tool]["defs"]} - {tuple(x) for x in R.get("defs_out_of_scope", [])}
                rd = {tuple(d) for d in R["defs"]}
                ti = {int(k) for k in v[tool]["imports"]}
                ri = {int(x[0]) for x in R["imports"]}
                print(f"--- {f} [{tool}] defFP={sorted(td - rd)} defFN={sorted(rd - td)} impFP={sorted(ti - ri)} impFN={sorted(ri - ti)}")
                print(f"    callFP={sorted(tc - rc)}\n    callFN={sorted(rc - tc)}")


if __name__ == "__main__":
    main()
