"""From parsed runs to the recommendation for #84 (protocol sections 8 and 9).

Usage: python3 analyze.py [RUNS_DIR] > results.json
Input: RUNS_DIR/<id>/meta.json and stream.jsonl written by run.py.
Output: aggregate numbers only (no claims, locators or paths), safe to commit.
"""
import fnmatch
import json
import math
import os
import re
import statistics
import sys

import cost
import e5conf as C
import trace

CORE = ("ARCH", "INV", "FLOW", "GDPR")


# ---------------------------------------------------------------- loading
def load_runs(runs_dir):
    runs = []
    for rid in sorted(os.listdir(runs_dir)):
        d = os.path.join(runs_dir, rid)
        mp, sp = os.path.join(d, "meta.json"), os.path.join(d, "stream.jsonl")
        if not (os.path.exists(mp) and os.path.exists(sp)):
            continue
        with open(mp) as f:
            meta = json.load(f)
        with open(sp) as f:
            rec = trace.parse(f.readlines(), meta["scope_root"])
        runs.append(build_row(meta, rec))
    return runs


def build_row(meta, rec):
    s = trace.summarize(rec, meta.get("item_ids"))
    row = dict(meta)
    row.update(s)
    row["read_set"] = sorted(rec["returned"])
    row["grep_patterns"], row["glob_patterns"] = rec["grep_patterns"], rec["glob_patterns"]
    row["cost_raw"], row["cost_warm"], row["cost_cold"] = cost.raw(s), cost.warm(s), cost.cold(s)
    row["d_low"], row["d_high"] = cost.d_cost(s, "low"), cost.d_cost(s, "high")
    return row


def measured(runs):
    return [r for r in runs if r["type"] not in ("T0", "T1") and not r.get("discarded")]


# ---------------------------------------------------------------- validity
def validity(runs):
    bad = [r["id"] for r in runs if not r.get("gate_ok") or r.get("init_problem")]
    if bad:
        return "INVALID", "billing gate or init check failed for: " + ", ".join(bad)
    m = measured(runs)
    missing = []
    for t in CORE:
        for repo in ("R1", "R2"):
            if not any(r["type"] == t and r["repo"] == repo and r["effort"] == "medium"
                       and not r["censored"] for r in m):
                missing.append("%s/%s/medium" % (t, repo))
    if not any(r["type"] == "TASK" and r["effort"] == "medium" and not r["censored"] for r in m):
        missing.append("TASK/medium")
    if missing:
        return "INSUFFICIENT EVIDENCE", "no uncensored run for: " + ", ".join(missing)
    return "OK", ""


# ---------------------------------------------------------------- effort
def _cell(runs, t, repo, effort, pick):
    xs = [r for r in runs if r["type"] == t and r["repo"] == repo and r["effort"] == effort
          and r.get("scope_role", "core") == "core"]
    xs.sort(key=lambda r: r["id"])
    if pick == "first":
        xs = xs[:1]
    elif pick == "second":
        xs = xs[1:2] or xs[:1]
    if not xs:
        return None
    return (statistics.mean(r["evidenced"] for r in xs), statistics.mean(r["d_low"] for r in xs))


def effort_choice(runs, pick="mean"):
    m = measured(runs)
    e = {"medium": [0.0, 0.0], "high": [0.0, 0.0]}
    for t in CORE:
        for repo in ("R1", "R2"):
            med, hi = _cell(m, t, repo, "medium", pick), _cell(m, t, repo, "high", pick)
            if med is None or hi is None:
                continue  # only matched pairs count
            for k, v in (("medium", med), ("high", hi)):
                e[k][0] += v[0]
                e[k][1] += v[1]
    (em, cm), (eh, ch) = e["medium"], e["high"]
    gain = (eh >= C.EFFORT_EVIDENCE_GAIN * em) if em > 0 else eh > 0
    cheap = cm > 0 and ch <= C.EFFORT_COST_RATIO * cm
    return {"choice": "high" if gain and cheap else "medium",
            "evidenced": {"medium": em, "high": eh}, "cost": {"medium": cm, "high": ch}}


def effort_decision(runs):
    base = effort_choice(runs)
    alts = {effort_choice(runs, p)["choice"] for p in ("first", "second")}
    base["stable"] = alts == {base["choice"]}
    # Unresolved: price at the more expensive effort.
    base["pricing_effort"] = base["choice"] if base["stable"] else "high"
    return base


# ---------------------------------------------------------------- unit costs
def _value(r, corner):
    v = r["d_low"] if corner == "mid" else r["d_high"]
    if r["censored"] and corner == "hc":
        v *= C.CENSORED_FACTOR_HC
    return v


def _x(r):
    return r["scope_lines"] if r["type"] in C.COMPONENT_SCOPED else r["app_lines"]


def fit(runs, t, effort, corner):
    """Points per (repo, scope): mean of repeats (mid) or max (hc). Least-squares line in
    scope lines, clamped at the cheapest point; constant with one distinct x."""
    xs = [r for r in measured(runs) if r["type"] == t and r["effort"] == effort]
    groups = {}
    for r in xs:
        groups.setdefault((r["repo"], r.get("scope", "")), []).append(r)
    pts = []
    for g in groups.values():
        vals = [_value(r, corner) for r in g]
        pts.append((_x(g[0]), statistics.mean(vals) if corner == "mid" else max(vals)))
    if not pts:
        return None
    lo = min(p[1] for p in pts)
    xs_ = [p[0] for p in pts]
    if len(set(xs_)) == 1:
        a, b = statistics.mean(p[1] for p in pts), 0.0
    else:
        mx, my = statistics.mean(xs_), statistics.mean(p[1] for p in pts)
        b = sum((x - mx) * (y - my) for x, y in pts) / sum((x - mx) ** 2 for x in xs_)
        a = my - b * mx
    return {"a": a, "b": b, "floor": lo, "xmin": min(xs_), "xmax": max(xs_), "n": len(pts)}


def predict(f, x):
    return max(f["a"] + f["b"] * x, f["floor"])


class Units:
    """Unit cost of each objective type at a given subject size, for one effort and corner."""

    def __init__(self, runs, effort, corner):
        self.corner = corner
        self.fits = {t: fit(runs, t, effort, corner) for t in CORE + ("BUSPROC", "EXPLAIN", "BIZCTX", "TASK")}
        self.flags = set()

    def at(self, t, comp_lines, app_lines):
        if t in ("BIZCTX", "EXPLAIN") and self.fits.get(t) is None:
            core = [self.at(c, comp_lines, app_lines) for c in CORE]
            return C.UNRUN_CONSTANT_FRACTION[self.corner] * statistics.median(core)
        if t == "FOLLOWUP":
            core = [self.at(c, comp_lines, app_lines) for c in CORE]
            return statistics.median(core) if self.corner == "mid" else max(core)
        if t == "BUSPROC" and self.fits.get(t) is None:
            return self.at("GDPR", comp_lines, app_lines)
        f = self.fits[t]
        x = comp_lines if t in C.COMPONENT_SCOPED else app_lines
        if t not in C.CONSTANT_TYPES and not (f["xmin"] <= x <= f["xmax"]):
            self.flags.add("%s extrapolated to %d lines (observed %d-%d)" % (t, x, f["xmin"], f["xmax"]))
        return f["floor"] if t in C.CONSTANT_TYPES else predict(f, x)


def c_app(u, k, lines):
    comp = lines / k
    n = C.counts(k, u.corner)
    total = 0.0
    for t, cnt in n.items():
        unit = u.at(t, comp, lines)
        if t == "GDPR":  # Req 9 sampled; Reqs 3, 6, 12, 13 priced from it
            total += unit * (1 + (cnt - 1) * C.UNSAMPLED_GDPR_FACTOR[u.corner])
        else:
            total += unit * cnt
    return total


# ---------------------------------------------------------------- change verification
def diff_parts(diff_text):
    files, lines = set(), []
    for l in diff_text.splitlines():
        m = re.match(r"^\+\+\+ b/(.*)$|^--- a/(.*)$", l)
        if m:
            p = m.group(1) or m.group(2)
            if p and p != "/dev/null":
                files.add(os.path.normpath(p))
        elif (l.startswith("+") or l.startswith("-")) and not l.startswith(("+++", "---")):
            lines.append(l[1:])
    return files, lines


def invalidated(row, files, lines):
    if set(row["read_set"]) & files:
        return True
    for p in row["grep_patterns"]:
        try:
            rx = re.compile(p)
        except re.error:
            return True  # cannot evaluate: assume invalidated
        if any(rx.search(l) for l in lines):
            return True
    return any(fnmatch.fnmatch(f, g) or fnmatch.fnmatch(os.path.basename(f), g)
               for g in row["glob_patterns"] for f in files)


def invalidation_fraction(runs, diff_text):
    files, lines = diff_parts(diff_text)
    base = [r for r in measured(runs) if r["repo"] == "R2" and r["effort"] == "medium"
            and r["type"] in CORE and r.get("repeat", 1) == 1]
    if not base:
        return None
    hit = sum(1 for r in base if invalidated(r, files, lines))
    return hit / len(base)


def affected(f, n_app, corner):
    if f is None:
        return C.A_MIN_HC
    if corner == "mid":
        return max(1, round(f * n_app))
    return max(C.A_MIN_HC, math.ceil(1.5 * f * n_app))


def c_scen(u, k, lines, f):
    comp = lines / k
    n_app = sum(C.counts(k, u.corner).values())
    mean_core = statistics.mean(u.at(t, comp, lines) for t in CORE)
    return u.at("TASK", comp, lines) + affected(f, n_app, u.corner) * mean_core


# ---------------------------------------------------------------- ledger and decision
def ledger(u, k, lines, f, ladder):
    saas_app, p_app = c_app(u, 1, C.SAAS_LINES), c_app(u, k, lines)
    saas_sc, p_sc = c_scen(u, 1, C.SAAS_LINES, f), c_scen(u, k, lines, f)
    rows = [("dev", "-", "D tuning cap", C.D_TUNING), ("demo", "-", "demonstration cap", C.DEMO),
            ("1", "saas-starter", "D application analysis, profile 1", saas_app),
            ("2", "private", "D application analysis", p_app),
            ("2", "saas-starter", "D application analysis, profile 2", saas_app)]
    drop = {"S3", "S5"} if ladder >= 1 else set()
    for s in C.SAAS_SCENARIOS:
        if s not in drop:
            rows.append(("2", "saas-starter", s, saas_sc))
    for s in C.PRIVATE_SCENARIOS:
        if s not in drop:
            rows.append(("2", "private", s, p_sc))
    rows += [("3", "private", "2 consistency runs", 2 * p_app),
             ("3", "private", "rerun with caching", C.RHO[u.corner] * p_app),
             ("3", "private", "full re-analysis for S2 and S4", 2 * p_app)]
    m = C.CAPI_FACTOR[u.corner]
    if ladder <= 2:
        rows.append(("C_api", "private", "application analysis", m * p_app))
    if ladder <= 1:
        rows.append(("C_api", "private", "S2 and S7", m * 2 * p_sc))
    total = sum(r[3] for r in rows)
    optional = ("4 (optional, not in B_api)", "both", "C on API, S1 and S2", saas_sc + p_sc)
    floors = {"app_saas": saas_app, "app_private": p_app,
              "task_saas": u.at("TASK", C.SAAS_LINES, C.SAAS_LINES),
              "task_private": u.at("TASK", lines / k, lines)}
    return {"rows": rows, "B_api": total, "stage4_optional": optional, "floors": floors}


def floors_ok(lg):
    fl = lg["floors"]
    return (fl["app_saas"] <= C.FLOOR_APP and fl["app_private"] <= C.FLOOR_APP
            and fl["task_saas"] <= C.FLOOR_TASK and fl["task_private"] <= C.FLOOR_TASK)


def select(runs, effort, corner, f, proposal_case=None):
    u = Units(runs, effort, corner)
    if proposal_case:  # proposal sensitivity: override the corner's default case
        for r in runs:
            r["_saved"] = (r["d_low"], r["d_high"])
            r["d_low"] = r["d_high"] = r["d_" + proposal_case]
        u = Units(runs, effort, corner)
    try:
        for li in range(len(C.CUT_LADDER)):
            for k in C.GRID_K:
                for L in C.GRID_L:
                    lg = ledger(u, k, L, f, li)
                    if lg["B_api"] <= C.BUDGET - C.RESERVE and floors_ok(lg):
                        return {"outcome": "K1" if li == 0 else "K2", "cuts": C.CUT_LADDER[li],
                                "cell": {"components": k, "lines": L}, "ledger": lg,
                                "flags": sorted(u.flags)}
        lg = ledger(u, 3, min(C.GRID_L), f, len(C.CUT_LADDER) - 1)
        return {"outcome": "K3", "cuts": None, "cell": None, "ledger": lg, "flags": sorted(u.flags)}
    finally:
        if proposal_case:
            for r in runs:
                r["d_low"], r["d_high"] = r.pop("_saved")


def decide(runs, diff_text):
    status, why = validity(runs)
    if status != "OK":
        return {"recommendation": status, "reason": why}
    eff = effort_decision(runs)
    f = invalidation_fraction(runs, diff_text)
    pe = eff["pricing_effort"]
    mid, hc = select(runs, pe, "mid", f), select(runs, pe, "hc", f)
    key = lambda d: (d["outcome"], d["cuts"], json.dumps(d["cell"]))
    prop = {c: key(select(runs, pe, "mid", f, c)) for c in ("low", "high")}
    turns = {}
    for t in set(r["type"] for r in measured(runs)):
        ts = [r["turns"] for r in measured(runs) if r["type"] == t and r["effort"] == pe]
        if ts:
            turns[t] = math.ceil(1.5 * max(ts))
    return {
        "recommendation": hc["outcome"], "cell": hc["cell"], "cuts": hc["cuts"],
        "label": "stable" if key(mid) == key(hc) and eff["stable"] else "range-sensitive",
        "effort": eff, "invalidation_fraction": f,
        "mid": {"outcome": mid["outcome"], "cell": mid["cell"], "cuts": mid["cuts"],
                "B_api": mid["ledger"]["B_api"]},
        "high_corner_ledger": hc["ledger"], "flags": hc["flags"],
        "proposal_changes_decision": prop["low"] != prop["high"],
        "turn_ceilings": turns,
        "censored_runs": [r["id"] for r in measured(runs) if r["censored"]],
    }


def per_run_table(runs):
    keep = ("id", "type", "repo", "scope", "effort", "subtype", "censored", "turns", "num_turns_cli",
            "I", "W", "R", "O", "reconcile_gap", "cost_raw", "cost_warm", "cost_cold", "d_low",
            "d_high", "total_cost_usd_cli", "duration_ms", "evidenced", "answered", "questions",
            "missing", "valid_locators", "locators", "compactions")
    return [{k: r.get(k) for k in keep} for r in runs]


def calibration(runs):
    out = {}
    for r in runs:
        if r["type"] == "T0" and r["contexts"]:
            out["fixed_overhead_tokens"] = r["contexts"][0]
            out["cap_enforced"] = r["subtype"] == "error_max_turns"
        if r["type"] == "T1" and len(r["contexts"]) > 1 and r.get("bytes_read"):
            out["tokens_per_byte"] = (r["contexts"][1] - r["contexts"][0]) / r["bytes_read"]
    return out


def main(runs_dir):
    runs = load_runs(runs_dir)
    diff_path = os.path.join(C.E5_HOME, "frozen", "R2", "change.diff")
    diff_text = ""
    if os.path.exists(diff_path):
        with open(diff_path) as f:
            diff_text = f.read()
    print(json.dumps({"runs": per_run_table(runs), "calibration": calibration(runs),
                      "decision": decide(runs, diff_text)}, indent=1, default=str))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else os.path.join(C.E5_HOME, "runs"))
