"""E3 analysis (protocol revision 5, sections 6-8): gates, scorecard, margins, sensitivity.

Reads results-e3/ only. Writes results-e3/analysis.json and prints a Markdown report.
Run from prototypes/storage-bench/: python3 -I e3-analyze.py
Every number is recomputed from the raw files; R2 checks this script and its output.
"""
import glob
import json
import os
import statistics

O = os.path.join(os.path.dirname(os.path.abspath(__file__)), "results-e3")
CANDS = ["sqlite", "pg"]


def load(pattern):
    return {os.path.basename(f): json.load(open(f)) for f in sorted(glob.glob(os.path.join(O, pattern)))}


def q(vals, p):
    s = sorted(vals)
    if not s:
        return None
    import math
    k = min(max(math.ceil(p * len(s)), 1), len(s)) - 1
    return s[k]


def med(xs):
    xs = [x for x in xs if x is not None]
    return statistics.median(xs) if xs else None


report = {"gates": {}, "cells": {}, "near_threshold": [], "notes": []}

# ---------------------------------------------------------------- per-block cells (P1-P5)
LIMITS = {  # (raw path, statistic, limit s)
    "q1_paths_6": (("p2_reads", "q1_paths_6"), "p95_s", 0.1),
    "q1_paths_12": (("p2_reads", "q1_paths_12"), "p95_s", 0.5),
    "q3_requirement": (("p2_reads", "q3_requirement"), "p95_s", 0.1),
    "q4_affected": (("p2_reads", "q4_affected"), "p95_s", 0.1),
    "q6_neighbourhood": (("p2_reads", "q6_neighbourhood"), "p95_s", 0.1),
    "q5_any_leak": (("p2_reads", "q5_any_leak"), "p50_s", 10.0),
}
INFO_Q7 = (("p2_reads", "q7_run_diff"), "p95_s", 0.5)


def get(d, path):
    for k in path:
        d = d.get(k, {}) if isinstance(d, dict) else {}
    return d


def block_values(raw, cand, ds):
    files = {n: v for n, v in raw.items() if n.startswith(f"{ds}-{cand}-full-rep")}
    out = {}
    for name, (path, stat, lim) in list(LIMITS.items()) + [("q7_run_diff", INFO_Q7)]:
        out[name] = ([get(v, path).get(stat) for v in files.values()], lim)
    out["staleness"] = ([q([e["staleness_s"] for e in v.get("p3_update_events", [])], 0.95) for v in files.values()], 0.05)
    out["small_commit"] = ([get(v, ("p1", "history", "by_files_changed", "files<=2")).get("p95_s") for v in files.values()], 0.1)
    out["d2_reader"] = ([get(v, ("p5_d2", "during_writes")).get("p95_s") for v in files.values()], 1.0)
    g1 = all(v.get("g1_pass") is True for v in files.values()) and len(files) >= 3
    return out, g1, sorted(files)


raw = load("raw/*.json")
for cand in CANDS:
    for ds in ["L", "calcom"]:
        vals, g1, names = block_values(raw, cand, ds)
        report["gates"].setdefault(cand, {})[f"G1_{ds}"] = {"pass": g1, "files": names}
        for cell, (vs, lim) in vals.items():
            m = med(vs)
            gated = cell != "q7_run_diff"
            key = f"{ds}/{cell}"
            report["cells"].setdefault(cand, {})[key] = {"values": vs, "median": m, "limit": lim, "gated": gated, "pass": (m is not None and m <= lim) if gated else None}
            for v in vs:
                if v is not None and abs(v - lim) <= 0.1 * lim:
                    report["near_threshold"].append(f"{cand} {key} {v} near {lim}")

# ---------------------------------------------------------------- P7 CLI
cli = load("cli/L-*-run*.json")
for cand in CANDS:
    runs = {n: v for n, v in cli.items() if f"-{cand}-full-run" in n}
    report["gates"][cand]["G2"] = {"pass": len(runs) >= 3 and all(v.get("g2_pass") for v in runs.values()), "files": sorted(runs)}
    for n_ in [1, 4, 8]:
        for cls, rounds in [("first", [0]), ("retained", [1, 2, 3, 4, 5])]:
            for phase in ["write", "query"]:
                per_run = []
                for v in runs.values():
                    xs = [r["user_visible_s"] for b in v["blocks"] if b["n"] == n_ and b["round"] in rounds for r in b[phase]["results"] if isinstance(r.get("user_visible_s"), (int, float))]
                    per_run.append((max(xs) if cls == "first" else q(xs, 0.95)) if xs else None)
                lim = {1: 1.0, 8: 5.0}.get(n_)
                m = med(per_run)
                key = f"L/cli_n{n_}_{cls}_{phase}"
                report["cells"][cand][key] = {"values": per_run, "median": m, "limit": lim, "gated": lim is not None, "pass": (m is not None and m <= lim) if lim else None}
                for v in per_run:
                    if lim and v is not None and abs(v - lim) <= 0.1 * lim:
                        report["near_threshold"].append(f"{cand} {key} {v} near {lim}")

# ---------------------------------------------------------------- P8 crash, P9 cold, P10, P11
crash = load("crash/L-*-run0.json")
recov = {}
for cand in CANDS:
    c = [v for n, v in crash.items() if f"-{cand}-full-" in n]
    report["gates"][cand]["G3"] = {"pass": bool(c) and all(v.get("g3_pass") for v in c), "invalid": [v.get("invalid_trials") for v in c], "calibration": [v.get("calibration", {}).get("margin") for v in c]}
    recov[cand] = q([t["recovery_s"] for v in c for t in v["trials"] if isinstance(t.get("recovery_s"), (int, float))], 0.95)
cold = load("coldstart/L-*-run*.json")
for cand in CANDS:
    runs = [v for n, v in cold.items() if f"-{cand}-full-run" in n]
    cell = "server_stopped/q1" if cand == "pg" else "no_server/q1"
    per = [v["cells"][cell]["p95_s"] for v in runs]
    m = med(per)
    report["cells"][cand]["L/cold_q1_gated"] = {"values": per, "median": m, "limit": 2.0, "gated": True, "pass": m is not None and m <= 2.0 and all(v.get("ok") for v in runs)}
    for v in per:
        if v is not None and abs(v - 2.0) <= 0.2:
            report["near_threshold"].append(f"{cand} cold {v} near 2.0")
inst = load("install/*-run0.json")
for cand in CANDS:
    v = inst.get(f"{cand}-run0.json", {})
    report["gates"][cand]["G5"] = {"pass": bool(v) and v.get("ok") is True}
mig = load("migrate/L.json").get("L.json", {})

# ---------------------------------------------------------------- gate summary
for cand in CANDS:
    g = report["gates"][cand]
    g4 = all(c["pass"] for c in report["cells"][cand].values() if c["gated"])
    g["G4"] = {"pass": g4, "failing_cells": [k for k, c in report["cells"][cand].items() if c["gated"] and not c["pass"]]}
    g["eligible"] = all(g[k]["pass"] for k in ["G1_L", "G1_calcom", "G2", "G3", "G4", "G5"])

# ---------------------------------------------------------------- scorecard (protocol section 7)
W = {"N1": 15, "N2": 15, "N3": 15, "N4": 20, "N5": 10, "N6": 15, "N7": 10}
sc = {"sqlite": {}, "pg": {}}
pg_inst = inst.get("pg-run0.json", {})
sq_inst = inst.get("sqlite-run0.json", {})
inc = sq_inst.get("extra", {}).get("binary_size", {}).get("increment_bytes")
sc["sqlite"]["N1"] = 2 if inc is not None and inc <= 10e6 else 1
pg_first = med([r.get("first_run_s") for r in pg_inst.get("runs", [])])
pg_bytes = max([r.get("compressed_bytes", 0) for r in pg_inst.get("runs", [])] or [0])
sc["pg"]["N1"] = 1 if (pg_bytes <= 300e6 and pg_first is not None and pg_first <= 60) else 0
sc["sqlite"]["N2"] = 2  # bundled SQLite is compiled from crate source checksummed in Cargo.lock
sc["pg"]["N2"] = 0  # ad-hoc signed third-party binaries; no pin enforced in our code (protocol N2)
sc["sqlite"]["N3"] = 2  # none of R1-R7 needed
f9 = json.load(open(os.path.join(O, "selftest", "selftest.json")))
f9_ok = all(r["valid"] for r in f9["tests"] if r["fix"] == "F9")
sc["pg"]["N3"] = 1 if f9_ok else 0
for cand in CANDS:
    r = recov[cand]
    sc[cand]["N4"] = None if r is None else (2 if r <= 2.0 else (1 if r <= 10.0 else 0))
sc["sqlite"]["N5"] = 1  # T2: a second SQL dialect (hosted PostgreSQL)
sc["pg"]["N5"] = 0  # T1 major upgrades of local data, T3 binaries outside Cargo, T4 lifecycle code
both_g1 = all(report["gates"][c]["G1_L"]["pass"] and report["gates"][c]["G1_calcom"]["pass"] for c in CANDS)
sc["sqlite"]["N6"] = (1 if (mig.get("verified") is True and both_g1) else 0) if mig else None
sc["pg"]["N6"] = 2


def deficits(cand):
    other = "pg" if cand == "sqlite" else "sqlite"
    n = 0
    lst = []
    for k, c in report["cells"][cand].items():
        o = report["cells"][other].get(k)
        if not o or c["median"] is None or o["median"] is None or not (c["gated"] or k.endswith("q7_run_diff")):
            continue
        cv = [v for v in c["values"] if v is not None]
        ov = [v for v in o["values"] if v is not None]
        if c["median"] >= 2 * o["median"] and cv and ov and min(cv) > max(ov):
            n += 1
            lst.append(k)
    return n, lst


for cand in CANDS:
    cells = [c for k, c in report["cells"][cand].items() if c["gated"] or k.endswith("q7_run_diff")]
    met = all(c["median"] is not None and c["median"] <= c["limit"] for c in cells if c["limit"])
    half = all(c["median"] is not None and c["median"] <= c["limit"] / 2 for c in cells if c["limit"])
    n, lst = deficits(cand)
    sc[cand]["N7"] = 2 if (half and n == 0) else (1 if (met and n <= 1) else 0)
    sc[cand]["N7_deficits"] = lst


def totals(w):
    t = {}
    for c in CANDS:
        t[c] = sum(w[k] * sc[c][k] / 2 for k in W if sc[c][k] is not None and sc["sqlite"][k] is not None and sc["pg"][k] is not None)
    return t


missing = [k for k in W if sc["sqlite"][k] is None or sc["pg"][k] is None]
M = sum(W[k] for k in missing)
t = totals(W)
lead = t["sqlite"] - t["pg"]


def case(lo, hi):
    if lo >= 10 and hi >= 10:
        return "(a) clear"
    if lo <= -10 and hi <= -10:
        return "(b) clear"
    if -10 < lo and hi < 10:
        return "measured tie -> (b), flagged"
    return "incomplete evidence"


base_case = case(lead - M, lead + M)
sens = []
for k in W:
    for d in (-5, 5):
        w2 = dict(W)
        w2[k] = W[k] + d
        scale = (100 - w2[k]) / (100 - W[k])
        for j in W:
            if j != k:
                w2[j] = W[j] * scale
        t2 = totals(w2)
        l2 = t2["sqlite"] - t2["pg"]
        sens.append({"weight": k, "delta": d, "lead": round(l2, 3), "case": case(l2 - M, l2 + M)})
flips = [s for s in sens if s["case"] != base_case]
eligible = {c: report["gates"][c]["eligible"] for c in CANDS}
if eligible["sqlite"] and not eligible["pg"]:
    outcome = "(a): only SQLite is eligible"
elif eligible["pg"] and not eligible["sqlite"]:
    outcome = "(b): only PostgreSQL is eligible"
elif not any(eligible.values()):
    outcome = "neither eligible: no recommendation"
elif base_case.startswith("incomplete"):
    outcome = "incomplete evidence"
elif flips:
    outcome = base_case + " (preference-sensitive)"
else:
    outcome = base_case
report.update({"scores": sc, "weights": W, "totals": t, "raw_lead_a_minus_b": lead, "missing": missing, "missing_weight": M, "case": base_case, "sensitivity": sens, "sensitivity_flips": flips, "eligible": eligible, "recommendation": outcome,
               "inputs": {"recovery_p95_s": recov, "pg_install_first_run_median_s": pg_first, "pg_compressed_bytes": pg_bytes, "sqlite_binary_increment_bytes": inc, "migration_verified": mig.get("verified"), "f9_selftest_ok": f9_ok}})
json.dump(report, open(os.path.join(O, "analysis.json"), "w"), indent=1)
print(json.dumps({k: report[k] for k in ["eligible", "totals", "raw_lead_a_minus_b", "missing", "case", "recommendation"]}, indent=1))
print("gates", json.dumps({c: {k: v["pass"] for k, v in report["gates"][c].items() if isinstance(v, dict)} for c in CANDS}))
print("scores", json.dumps(sc))
print("flips", json.dumps(flips))
print("near_threshold", json.dumps(report["near_threshold"]))
