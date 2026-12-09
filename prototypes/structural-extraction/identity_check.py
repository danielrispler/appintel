"""Identity stability check (throwaway, research #42).

  edit <copy_dir>                     apply three small edits to a scratch copy:
                                      (1) 3 comment lines at the top of checkout/money/money.go (line shift),
                                      (2) rename validNanos -> validNanosX in the same file,
                                      (3) move chatbot/src/opamp.py -> opamp_client.py (and fix its importer)
  compare <graph_a.json> <graph_b.json>   compare Graphify node IDs and edges of two runs
  direct <root_a> <root_b>            compare direct-extractor identities (path::qname) of two trees
"""
import json, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))


def edit(d):
    m = os.path.join(d, "src/checkout/money/money.go")
    s = open(m).read()
    s = "// edit 1\n// edit 2\n// edit 3\n" + s.replace("validNanos", "validNanosX")
    open(m, "w").write(s)
    os.rename(os.path.join(d, "src/chatbot/src/opamp.py"), os.path.join(d, "src/chatbot/src/opamp_client.py"))
    r = os.path.join(d, "src/chatbot/run.py")
    s = open(r).read().replace("from src.opamp import", "from src.opamp_client import")
    open(r, "w").write(s)


def compare(a, b):
    ga, gb = json.load(open(a)), json.load(open(b))
    na = {n["id"]: n for n in ga["nodes"]}
    nb = {n["id"]: n for n in gb["nodes"]}
    ea = {(e["source"], e["target"], e["relation"]) for e in ga["links"]}
    eb = {(e["source"], e["target"], e["relation"]) for e in gb["links"]}
    print(f"nodes a={len(na)} b={len(nb)} same-id={len(set(na) & set(nb))} only-a={len(set(na) - set(nb))} only-b={len(set(nb) - set(na))}")
    print(f"edges a={len(ea)} b={len(eb)} same={len(ea & eb)}")
    moved_line = [i for i in set(na) & set(nb) if na[i].get("source_location") != nb[i].get("source_location")]
    print(f"same id, different line: {len(moved_line)}")
    for i in sorted(set(na) - set(nb))[:15]:
        print("  only-a", i, na[i].get("source_file"))
    for i in sorted(set(nb) - set(na))[:15]:
        print("  only-b", i, nb[i].get("source_file"))
    # collisions: same label and file, different ids (salted)
    salted = [i for i in na if len(i) > 13 and i[-13] == "_" and all(c in "0123456789abcdef" for c in i[-12:])]
    print(f"salted ids (collision suffix) in a: {len(salted)}", salted[:5])


def direct(ra, rb):
    import direct_extract as dx
    out = []
    for r in (ra, rb):
        ids = set()
        for lang in ("go", "py"):
            idx = dx.Index(r, lang)
            for f, ff in idx.files.items():
                for d in ff.defs:
                    ids.add(f"{f}::{d['qname']}")
        out.append(ids)
    a, b = out
    print(f"direct ids a={len(a)} b={len(b)} same={len(a & b)} only-a={sorted(a - b)} only-b={sorted(b - a)}")
    dup = len(a) - len(set(a))
    print("duplicate identities in a:", dup)


if __name__ == "__main__":
    cmd = sys.argv[1]
    {"edit": lambda: edit(sys.argv[2]), "compare": lambda: compare(sys.argv[2], sys.argv[3]),
     "direct": lambda: direct(sys.argv[2], sys.argv[3])}[cmd]()
