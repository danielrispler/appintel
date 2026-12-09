"""Score Joern flow output (flows-*.jsonl) against labelled-flows.tsv.

A reported flow covers a label when one of its elements lies in the label's source file and
line range and its code matches the label's source_code regex, and its last element (the sink
argument) lies in the label's sink file and range and matches sink_code. The shortest covering
path is printed so a human can reject paths that only connect through spurious propagation.

usage: python3 -I match.py <labelled-flows.tsv> <cpg-name> <flows.jsonl> [--unmatched N] [--max-steps N]
"""
import json
import random
import re
import sys


def rng(s):
    a, _, b = s.partition("-")
    return int(a), int(b or a)


def inside(el, f, r):
    return el["file"] == f and r[0] <= el["line"] <= r[1]


def main():
    labels_path, cpg, flows_path = sys.argv[1:4]
    opts = dict(zip(sys.argv[4::2], sys.argv[5::2]))
    n_unmatched = int(opts.get("--unmatched", 0))
    max_steps = int(opts.get("--max-steps", 0))
    labels = []
    with open(labels_path) as fh:
        head = fh.readline().rstrip("\n").split("\t")
        for line in fh:
            row = dict(zip(head, line.rstrip("\n").split("\t")))
            if row["cpg"] == cpg:
                labels.append(row)
    flows = [json.loads(l) for l in open(flows_path) if l.strip()]
    if max_steps:  # drop long paths: in this experiment true flows were short
        flows = [f for f in flows if len(f["elements"]) <= max_steps]

    covered = {}
    matched_flow_ids = set()
    for lab in labels:
        if lab["source_lines"] == "-" or lab["source_code"] == "-":
            covered[lab["id"]] = []
            continue
        sr, kr = rng(lab["source_lines"]), rng(lab["sink_lines"])
        src_re, snk_re = re.compile(lab["source_code"]), re.compile(lab["sink_code"])
        hits = [i for i, fl in enumerate(flows)
                if inside(fl["elements"][-1], lab["sink_file"], kr)
                and snk_re.search(fl["elements"][-1]["code"])
                and any(inside(e, lab["source_file"], sr) and src_re.search(e["code"])
                        for e in fl["elements"])]
        covered[lab["id"]] = hits
        matched_flow_ids.update(hits)

    print(f"# {cpg}: {len(flows)} reported flows, {len(labels)} labels")
    for lab in labels:
        hits = covered[lab["id"]]
        status = "FOUND" if hits else "missed"
        print(f"{lab['id']}\t{status}\t{len(hits)} flows\t{lab['expect']}\t{lab['description']}")
        if hits:
            best = min((flows[i] for i in hits), key=lambda f: len(f["elements"]))
            print("   shortest: " + " -> ".join(f"{e['file']}:{e['line']}" for e in best["elements"]))
    found = sum(1 for v in covered.values() if v)
    print(f"RECALL {cpg} {found}/{len(labels)}")

    # Distinct (source file:line, sink file:line) pairs; Joern reports one path per pair and variant.
    pairs = {}
    for i, fl in enumerate(flows):
        s, k = fl["elements"][0], fl["elements"][-1]
        pairs.setdefault((s["file"], s["line"], k["file"], k["line"], fl["sinkCategory"]), []).append(i)
    unmatched_pairs = [p for p, ids in pairs.items() if not (set(ids) & matched_flow_ids)]
    print(f"PAIRS {cpg} distinct={len(pairs)} unmatched={len(unmatched_pairs)} "
          f"flows_matching_a_label={len(matched_flow_ids)}")
    if n_unmatched:
        random.seed(45)
        for p in random.sample(unmatched_pairs, min(n_unmatched, len(unmatched_pairs))):
            fl = flows[pairs[p][0]]
            els = fl["elements"]
            shown = els if len(els) <= 6 else els[:3] + [{"file": "...", "line": len(els) - 6, "code": "steps"}] + els[-3:]
            print("UNMATCHED " + p[4] + f" ({len(els)} steps) | " + " -> ".join(
                f"{e['file']}:{e['line']} `{e['code'][:60]}`".replace("\n", " ") for e in shown))


if __name__ == "__main__":
    main()
