"""E3 frozen dialect-diff measurement (protocol section 7, N6).

Run from prototypes/storage-bench/:  python3 -I e3-dialect-diff.py
Prints JSON: per Store operation, whether its SQL differs between sql/pg and sql/sqlite after a
fixed normalisation, plus raw and normalised line counts. Frozen with the protocol: changing
the normaliser or the operation map after R0 is a recorded deviation.
"""
import difflib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PG = os.path.join(HERE, "sql", "pg")
SQ = os.path.join(HERE, "sql", "sqlite")

# Store operations and the SQL files that implement them. Operations implemented by
# engine-specific Rust rather than SQL files are listed with "rust".
OPS = {
    "w1_bulk_load": ["schema", "indexes", "rust"],
    "w2_commit": ["rust"],
    "w2_commit_ref": ["ref_cas", "ref_create", "rust"],
    "w3_status": ["w3_select", "w3_update", "w3_history"],
    "snapshot_resolve": ["resolve", "snap_uvs", "session"],
    "q1_paths": ["q1_paths", "claim_status", "evidence"],
    "q1_reach": ["q1_reach"],
    "q2_flow_diff": ["q2_flow_diff"],
    "q2_edge_diff": ["q2_edge_diff"],
    "q3_requirement": ["q3_claims", "q3_links"],
    "q4_affected": ["q4_seed", "q4_down", "q4_reqs"],
    "q5_any_leak": ["q5_init", "q5_step", "q5_pairs", "fill_edges"],
    "q6_neighbourhood": ["q6_neigh", "q6_claims"],
    "q6_export": ["q6_export"],
    "q7_run_diff": ["q7_run_diff"],
    "q8_runs": ["q8_runs"],
    "q8_blob": ["q8_blob"],
    "projection_build": ["proj_nodes", "proj_edges"],
    "projection_delta": ["uv_edges", "uv_edge_ids", "node_rows", "commit_repos"],
    "refs": ["ref_get", "ref_set"],
    "presence": ["presence"],
}


def norm(text):
    t = text.lower()
    t = re.sub(r"\$(\d+)", r"?\1", t)  # placeholders
    t = re.sub(r"::[a-z_ ]+(\[\])?", "", t)  # casts
    t = re.sub(r"=\s*any\s*\(\s*(\?\d+)\s*\)", r"in rarray(\1)", t)  # array membership
    t = re.sub(r"\s+", " ", t)
    return [l.strip() for l in t.split(";") if l.strip()]


def lines(path):
    with open(path) as f:
        return [l for l in f.read().splitlines() if l.strip()]


def main():
    files = sorted(f[:-4] for f in os.listdir(PG) if f.endswith(".sql"))
    out = {"files": {}, "operations": {}}
    raw_diff = 0
    total = 0
    for f in files:
        a, b = os.path.join(PG, f + ".sql"), os.path.join(SQ, f + ".sql")
        la, lb = lines(a), lines(b)
        total += len(la) + len(lb)
        d = sum(1 for l in difflib.unified_diff(la, lb, lineterm="", n=0) if l[:1] in "+-" and l[:3] not in ("+++", "---"))
        raw_diff += d
        with open(a) as x, open(b) as y:
            same = norm(x.read()) == norm(y.read())
        out["files"][f] = {"raw_diff_lines": d, "differs_after_normalisation": not same}
    for op, fs in OPS.items():
        rust = "rust" in fs
        differ = [f for f in fs if f != "rust" and out["files"].get(f, {}).get("differs_after_normalisation")]
        out["operations"][op] = {"dialect_specific": rust or bool(differ), "differing_files": differ, "engine_specific_rust": rust}
    n_ops = len(OPS)
    n_spec = sum(1 for v in out["operations"].values() if v["dialect_specific"])
    out["summary"] = {
        "sql_files": len(files),
        "files_differing_raw": sum(1 for v in out["files"].values() if v["raw_diff_lines"] > 0),
        "files_differing_normalised": sum(1 for v in out["files"].values() if v["differs_after_normalisation"]),
        "raw_diff_lines": raw_diff,
        "sql_lines_both_dialects": total,
        "operations": n_ops,
        "operations_dialect_specific": n_spec,
        "share_dialect_specific": round(n_spec / n_ops, 3),
    }
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
