"""From attempts to the recommendation for #84 (protocol sections 8 and 9).

Usage: python3 analyze.py > results.json      (reads E5_HOME)
Output: aggregate numbers only (no claims, locators or paths), safe to commit after E1/E2 scoring.
"""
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


class Insufficient(Exception):
    pass


# ---------------------------------------------------------------- loading
def _attempts(run_dir):
    out = []
    for d in sorted(os.listdir(run_dir)):
        f = os.path.join(run_dir, d, "attempt.json")
        if d.startswith("attempt-") and os.path.exists(f):
            with open(f) as fh:
                out.append((os.path.join(run_dir, d), json.load(fh)))
    return out


def load(home):
    """Returns (live rows, audit). A live row is the latest non-discarded attempt of a run."""
    runs_dir = os.path.join(home, "runs")
    rows, audit = [], []
    for rid in sorted(os.listdir(runs_dir)) if os.path.isdir(runs_dir) else []:
        atts = _attempts(os.path.join(runs_dir, rid))
        for d, meta in atts:
            r = build_row(meta, d, home)
            audit.append({"id": rid, "attempt": os.path.basename(d), "state": r["state"],
                          "discarded": bool(meta.get("discarded")), "reason": meta.get("discard_reason"),
                          "init_problem": r["init_problem"]})
            if not meta.get("discarded"):
                live = r
        if atts and not atts[-1][1].get("discarded"):
            rows.append(live)
    return rows, audit


def build_row(meta, attempt_dir, home=None):
    with open(os.path.join(attempt_dir, "stream.jsonl")) as f:
        rec = trace.parse(f.readlines(), meta["scope_root"], meta.get("scope", "."), meta.get("cli_version"))
    s = trace.summarize(rec, meta.get("item_ids"), preflight=meta.get("type") in ("T0", "T1"))
    row = dict(meta)
    row.update(s)
    if meta.get("init_problem"):
        row["init_problem"], row["state"] = meta["init_problem"], "invalid"
        row["fit_usable"] = False
    row.update(files=rec["files"], greps=rec["greps"], globs=rec["globs"])
    row.update(cost_raw=cost.raw(s), cost_warm=cost.warm(s), cost_cold=cost.cold(s),
               d_low=cost.d_cost(s, "low"), d_high=cost.d_cost(s, "high"))
    if meta.get("type") == "T1":
        row["t1_valid"] = t1_valid(rec, frozen_t1_lines(meta, home) or meta.get("t1_lines") or {})
    return row


def frozen_t1_lines(meta, home):
    """T1's expectations from the current frozen inputs, if they match the lock."""
    if not home:
        return None
    import hashlib
    p = os.path.join(home, "frozen", meta["repo"], meta["id"], "inputs.json")
    lp = os.path.join(home, "frozen", "lock.json")
    if not (os.path.exists(p) and os.path.exists(lp)):
        return None
    with open(p, "rb") as f:
        data = f.read()
    with open(lp) as f:
        lock = json.load(f)
    if lock["inputs"].get("%s/%s/inputs.json" % (meta["repo"], meta["id"])) != hashlib.sha256(data).hexdigest():
        return None
    return json.loads(data).get("t1_lines")


def t1_valid(rec, expected):
    """T1 counts only if its first request read exactly the five frozen files, each in full.
    Frozen convention: n = len(splitlines()); a file ending with a newline may show n + 1."""
    if len(expected) != 5 or not rec["steps"]:
        return False
    first = rec["steps"][0]["id"]
    reads = [r for r in rec["reads"] if r["step"] == first]
    if {r["path"] for r in reads} != set(expected) or len(reads) != 5:
        return False

    def full(r):
        e = expected[r["path"]]
        n, nl = (e["lines"], e.get("ends_with_newline", False)) if isinstance(e, dict) else (e, False)
        ok = {n, n + 1} if nl else {n}
        return not r["ranged"] and r["lines"] in ok and r["max_line"] == r["lines"]
    return all(full(r) for r in reads)


# ---------------------------------------------------------------- preflight and validity
def preflight(rows, rc2_path):
    out = {"accepted": os.path.exists(rc2_path)}
    t0 = [r for r in rows if r["type"] == "T0"]
    t1 = [r for r in rows if r["type"] == "T1"]
    if t0 and t0[0]["contexts"]:
        out["t0_initial_context_tokens"] = t0[0]["contexts"][0]   # system prompt, tools, prompt and schema
        out["t0_cap_enforced"] = t0[0]["subtype"] == "error_max_turns"
    if t1:
        out["t1_valid"] = t1[0].get("t1_valid", False)
        if out["t1_valid"] and len(t1[0]["contexts"]) > 1 and t1[0].get("bytes_read"):
            out["tokens_per_byte"] = (t1[0]["contexts"][1] - t1[0]["contexts"][0]) / t1[0]["bytes_read"]
    return out


def measured(rows):
    return [r for r in rows if r["type"] not in ("T0", "T1")]


def primary(r):
    return r.get("scope_role", "core") == "core"


def validity(rows, audit, pre):
    bad = [a["id"] + "/" + a["attempt"] for a in audit if a["state"] == "invalid" or a["init_problem"]]
    if bad:
        return "INVALID", "invalid attempts: " + ", ".join(bad)
    if not pre["accepted"] or not any(r["type"] == "T0" for r in rows) or not pre.get("t1_valid"):
        return "PREFLIGHT NOT ACCEPTED", "T0 and a valid T1 are required, plus the RC2 acceptance record"
    m = measured(rows)
    missing = ["%s/%s/medium" % (t, repo) for t in CORE for repo in ("R1", "R2")
               if not any(r["type"] == t and r["repo"] == repo and r["effort"] == "medium" and primary(r)
                          and r["state"] == "valid" for r in m)]
    missing += ["TASK/%s/medium" % repo for repo in ("R1", "R2")
                if not any(r["type"] == "TASK" and r["repo"] == repo and r["state"] == "valid" for r in m)]
    if missing:
        return "INSUFFICIENT EVIDENCE", "no valid run for: " + ", ".join(missing)
    return "OK", ""


# ---------------------------------------------------------------- effort
def planned_repeats():
    """(type, repo) cells whose matrix plans a second primary repeat at both efforts."""
    import csv
    with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "matrix.csv")) as f:
        rows = [r for r in csv.DictReader(f) if r["scope_role"] == "core" and r["repeat"] == "2"]
    return {(r["type"], r["repo"]) for r in rows}


def _run(rows, t, repo, effort, rep):
    xs = [r for r in measured(rows) if r["type"] == t and r["repo"] == repo and r["effort"] == effort
          and primary(r) and int(r.get("repeat", 1)) == rep]
    return xs[0] if xs else None


def pairing(rows, index, planned=None):
    """Fixed pairing by repeat index: pairing 1 uses every cell's first repeats; pairing 2 uses
    the second repeats where the matrix plans them, else the first. A pair whose medium or high
    run is missing or not valid is missing; nothing is substituted."""
    planned = planned_repeats() if planned is None else planned
    pairs, missing = [], []
    for t in CORE:
        for repo in ("R1", "R2"):
            rep = index if (index == 2 and (t, repo) in planned) else 1
            med, hi = _run(rows, t, repo, "medium", rep), _run(rows, t, repo, "high", rep)
            if med and hi and med["state"] == "valid" and hi["state"] == "valid":
                pairs.append((t, repo, rep, (med["evidenced"], med["d_low"]), (hi["evidenced"], hi["d_low"])))
            else:
                missing.append("%s/%s/repeat %d" % (t, repo, rep))
    return pairs, missing


def effort_choice(pairs):
    em, cm = sum(p[3][0] for p in pairs), sum(p[3][1] for p in pairs)
    eh, ch = sum(p[4][0] for p in pairs), sum(p[4][1] for p in pairs)
    gain = (eh >= C.EFFORT_EVIDENCE_GAIN * em) if em > 0 else eh > 0
    cheap = cm > 0 and ch <= C.EFFORT_COST_RATIO * cm
    return {"choice": "high" if gain and cheap else "medium", "pairs": len(pairs),
            "evidenced": {"medium": em, "high": eh}, "cost": {"medium": cm, "high": ch}}


def effort_decision(rows, planned=None):
    p1, miss1 = pairing(rows, 1, planned)
    p2, miss2 = pairing(rows, 2, planned)
    c1, c2 = effort_choice(p1), effort_choice(p2)
    out = dict(c1, second_pairing=c2["choice"], missing_pairs=miss1 + [m for m in miss2 if m not in miss1])
    out["stable"] = not miss1 and not miss2 and c1["choice"] == c2["choice"]
    out["pricing_effort"] = c1["choice"] if out["stable"] else "high"
    ratios = {(p[0], p[1], p[2]): p[4][1] / p[3][1] for p in p1 + p2 if p[3][1] > 0}
    out["high_multiplier"] = statistics.median(ratios.values()) if ratios else None
    return out


# ---------------------------------------------------------------- unit costs
def _value(r, corner):
    v = r["d_low"] if corner == "mid" else r["d_high"]
    if r["lower_bound"] and corner == "hc":
        v *= C.CENSORED_FACTOR_HC
    return v


def _x(r):
    return r["scope_lines"] if r["type"] in C.COMPONENT_SCOPED else r["app_lines"]


def points(rows, t, effort, corner, mult):
    """(size, value) per (repo, scope) group. At high effort, groups with no high run use
    their medium value times the high/medium multiplier."""
    usable = [r for r in measured(rows) if r["type"] == t and r["fit_usable"]]
    groups = {}
    for r in usable:
        groups.setdefault((r["repo"], r["scope"]), {}).setdefault(r["effort"], []).append(r)
    pts = []
    for g in groups.values():
        rs, m = g.get(effort), 1.0
        if not rs and effort == "high" and g.get("medium"):
            if mult is None:
                raise Insufficient("no high/medium multiplier for %s" % t)
            rs, m = g["medium"], mult
        if not rs:
            continue
        vals = [_value(r, corner) * m for r in rs]
        pts.append((_x(rs[0]), statistics.mean(vals) if corner == "mid" else max(vals)))
    return pts


def fit(pts):
    if not pts:
        return None
    xs = [p[0] for p in pts]
    if len(set(xs)) == 1:
        a, b = statistics.mean(p[1] for p in pts), 0.0
    else:
        mx, my = statistics.mean(xs), statistics.mean(p[1] for p in pts)
        b = sum((x - mx) * (y - my) for x, y in pts) / sum((x - mx) ** 2 for x in xs)
        a = my - b * mx
    return {"a": a, "b": b, "floor": min(p[1] for p in pts), "xmin": min(xs), "xmax": max(xs), "n": len(pts)}


def predict(f, x):
    return max(f["a"] + f["b"] * x, f["floor"])


class Units:
    """Unit cost per type at a subject size. At the high corner every prediction is
    max(mid prediction, high-corner prediction)."""

    def __init__(self, rows, effort, corner, mult):
        self.corner = corner
        types = CORE + ("BUSPROC", "EXPLAIN", "BIZCTX", "TASK")
        self.fits = {"mid": {t: fit(points(rows, t, effort, "mid", mult)) for t in types}}
        if corner == "hc":
            self.fits["hc"] = {t: fit(points(rows, t, effort, "hc", mult)) for t in types}
        for t in CORE + ("TASK",):
            if self.fits["mid"][t] is None:
                raise Insufficient("no usable %s runs at %s effort" % (t, effort))

    def _pred(self, t, x, flags):
        f = self.fits["mid"][t]
        if not (f["xmin"] <= x <= f["xmax"]):
            flags.add("%s extrapolated to %d lines (observed %d-%d)" % (t, x, f["xmin"], f["xmax"]))
        v = predict(f, x)
        if self.corner == "hc":
            v = max(v, predict(self.fits["hc"][t], x))
        return v

    def at(self, t, comp, app, flags):
        if t in ("BIZCTX", "EXPLAIN"):
            if self.fits["mid"].get(t) is None:   # not run: fraction of the median core unit at the reference size
                core = [self._pred(c, C.REF_COMPONENT_LINES if c in C.COMPONENT_SCOPED else C.REF_APP_LINES,
                                   set()) for c in CORE]
                return C.UNRUN_CONSTANT_FRACTION[self.corner] * statistics.median(core)
            f = self.fits["mid"][t]
            v = f["a"] if f["b"] == 0 else statistics.mean([f["floor"], predict(f, f["xmax"])])
            return v if self.corner == "mid" else max(v, self.fits["hc"][t]["a"])
        if t == "FOLLOWUP":
            core = [self.at(c, comp, app, flags) for c in CORE]
            return statistics.median(core) if self.corner == "mid" else max(core)
        if t == "BUSPROC" and self.fits["mid"].get(t) is None:
            return self.at("GDPR", comp, app, flags)
        return self._pred(t, comp if t in C.COMPONENT_SCOPED else app, flags)


def c_app(u, k, lines, flags):
    comp, total = lines / k, 0.0
    for t, cnt in C.counts(k, u.corner).items():
        unit = u.at(t, comp, lines, flags)
        if t == "GDPR":  # Req 9 measured; Reqs 3, 6, 12, 13 priced from it
            total += unit * (1 + (cnt - 1) * C.UNSAMPLED_GDPR_FACTOR[u.corner])
        else:
            total += unit * cnt
    return total


# ---------------------------------------------------------------- change verification
def parse_diff(text):
    """{app-relative path: {"lines": [...], "status": "modified|added|deleted"}}"""
    files, cur = {}, None
    for l in text.splitlines():
        m = re.match(r"^diff --git a/(\S+) b/(\S+)$", l)
        if m:
            cur = os.path.normpath(m.group(2))
            files[cur] = {"lines": [], "status": "modified", "old": os.path.normpath(m.group(1))}
        elif cur and l.startswith("new file mode"):
            files[cur]["status"] = "added"
        elif cur and l.startswith("deleted file mode"):
            files[cur]["status"] = "deleted"
        elif cur and (l.startswith("+") or l.startswith("-")) and not l.startswith(("+++", "---")):
            files[cur]["lines"].append(l[1:])
    return files


def _glob_regex(pattern):
    """Glob to regex: ** spans zero or more directories, * and ? stay inside one segment,
    [...] is a character class, {a,b} is an alternation."""
    i, out = 0, ""
    while i < len(pattern):
        c = pattern[i]
        if pattern.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif c == "*":
            out, i = out + "[^/]*", i + 1
        elif c == "?":
            out, i = out + "[^/]", i + 1
        elif c == "[":
            j = pattern.find("]", i + 1)
            if j == -1:
                out, i = out + re.escape(c), i + 1
            else:
                body = pattern[i + 1:j].replace("\\", "\\\\")
                out, i = out + "[" + ("^" + body[1:] if body.startswith("!") else body) + "]", j + 1
        elif c == "{":
            j = pattern.find("}", i + 1)
            if j == -1:
                out, i = out + re.escape(c), i + 1
            else:
                out, i = out + "(?:" + "|".join(_glob_regex(a) for a in pattern[i + 1:j].split(",")) + ")", j + 1
        else:
            out, i = out + re.escape(c), i + 1
    return out


def glob_match(path, pattern):
    """Glob match of a path relative to the search root. A leading "/" anchors the pattern to
    that root. A pattern without a slash matches the file name at any depth (as ripgrep and
    Claude Code's Glob do); otherwise it matches the whole relative path."""
    path = path.replace(os.sep, "/")
    if pattern.startswith("/"):               # anchored to the search root
        return re.fullmatch(_glob_regex(pattern[1:]), path) is not None
    if "/" not in pattern:
        return re.fullmatch(_glob_regex(pattern), path.rsplit("/", 1)[-1]) is not None
    return re.fullmatch(_glob_regex(pattern.lstrip("./") if pattern.startswith("./") else pattern), path) is not None


def _under(path, root):
    return root in (None, ".", "") or path == root or path.startswith(root + os.sep)


def invalidated(row, diff):
    if set(row["files"]) & set(diff):
        return True
    for g in row["greps"]:
        try:
            rx = re.compile(g["pattern"], re.I if g.get("ignore_case") else 0)
        except re.error:
            return True   # cannot evaluate: invalidated
        for path, info in diff.items():
            if not _under(path, g["root"]):
                continue
            rel = os.path.relpath(path, g["root"]) if g["root"] not in (None, ".", "") else path
            if g.get("glob") and not glob_match(rel, g["glob"]):
                continue
            if any(rx.search(l) for l in info["lines"]):
                return True
    for g in row["globs"]:
        for path, info in diff.items():
            if info["status"] == "modified" or not _under(path, g["root"]):
                continue
            rel = os.path.relpath(path, g["root"]) if g["root"] not in (None, ".", "") else path
            if glob_match(rel, g["pattern"]):
                return True
    return False


def load_diff(home):
    """The locked diff. A change recorded in the lock with no matching diff file is an error."""
    with open(os.path.join(home, "frozen", "lock.json")) as f:
        lock = json.load(f)
    if not lock["subjects"].get("R2", {}).get("change"):
        return None   # deliberately absent: fallback
    p = os.path.join(home, "frozen", "R2", "change.diff")
    import hashlib
    if not os.path.exists(p):
        raise RuntimeError("locked change diff missing: %s" % p)
    with open(p, "rb") as f:
        data = f.read()
    if hashlib.sha256(data).hexdigest() != lock["inputs"].get("R2/change.diff"):
        raise RuntimeError("change diff does not match the lock")
    return data.decode()


def invalidation_fraction(rows, diff_text):
    if diff_text is None:
        return None, ["no frozen change: fallback a"]
    by_id = {r["id"]: r for r in rows}
    missing = [i for i in C.INVALIDATION_RUNS if i not in by_id or not by_id[i]["fit_usable"]]
    if missing:
        return None, ["invalidation runs missing or unusable: " + ", ".join(missing)]
    diff = parse_diff(diff_text)
    hit = [i for i in C.INVALIDATION_RUNS if invalidated(by_id[i], diff)]
    return len(hit) / len(C.INVALIDATION_RUNS), ["invalidated: " + ", ".join(hit)]


def affected(f, n_app, corner):
    if f is None:
        return C.A_MIN_HC
    if corner == "mid":
        return max(1, round(f * n_app))
    return max(C.A_MIN_HC, math.ceil(1.5 * f * n_app))


def c_scen(u, k, lines, f, flags):
    comp = lines / k
    n_app = sum(C.counts(k, u.corner).values())
    mean_core = statistics.mean(u.at(t, comp, lines, flags) for t in CORE)
    return u.at("TASK", comp, lines, flags) + affected(f, n_app, u.corner) * mean_core


# ---------------------------------------------------------------- ledger and decision
def ledger(u, k, lines, f, ladder):
    flags = set()
    saas_app, p_app = c_app(u, 1, C.SAAS_LINES, flags), c_app(u, k, lines, flags)
    saas_sc, p_sc = c_scen(u, 1, C.SAAS_LINES, f, flags), c_scen(u, k, lines, f, flags)
    rows = [("dev", "-", "D tuning cap", C.D_TUNING), ("demo", "-", "demonstration cap", C.DEMO),
            ("1", "saas-starter", "D application analysis, profile 1", saas_app),
            ("2", "private", "D application analysis", p_app),
            ("2", "saas-starter", "D application analysis, profile 2", saas_app)]
    drop = {"S3", "S5"} if ladder >= 1 else set()
    rows += [("2", "saas-starter", s, saas_sc) for s in C.SAAS_SCENARIOS if s not in drop]
    rows += [("2", "private", s, p_sc) for s in C.PRIVATE_SCENARIOS if s not in drop]
    rows += [("3", "private", "2 consistency runs", 2 * p_app),
             ("3", "private", "rerun with caching", C.RHO[u.corner] * p_app),
             ("3", "private", "full re-analysis for S2 and S4", 2 * p_app)]
    if ladder <= 2:
        rows.append(("C_api", "private", "application analysis", C.CAPI_FACTOR[u.corner] * p_app))
    if ladder <= 1:
        rows += [("C_api", "private", "S2", p_sc), ("C_api", "private", "S7", p_sc)]
    return {"rows": rows, "B_api": sum(r[3] for r in rows),
            "stage4_optional": ("4 (optional, not in B_api)", "both", "C on API, S1 and S2", saas_sc + p_sc),
            "floors": {"app_saas": saas_app, "app_private": p_app,
                       "task_saas": u.at("TASK", C.SAAS_LINES, C.SAAS_LINES, flags),
                       "task_private": u.at("TASK", lines / k, lines, flags)},
            "flags": sorted(flags)}


def floors_ok(lg):
    fl = lg["floors"]
    return (fl["app_saas"] <= C.FLOOR_APP and fl["app_private"] <= C.FLOOR_APP
            and fl["task_saas"] <= C.FLOOR_TASK and fl["task_private"] <= C.FLOOR_TASK)


def select(rows, effort, corner, f, mult, proposal_case=None):
    saved = None
    if proposal_case:  # sensitivity: use one proposal case for every run
        saved = [(r["d_low"], r["d_high"]) for r in rows]
        for r in rows:
            r["d_low"] = r["d_high"] = r["d_" + proposal_case]
    try:
        u = Units(rows, effort, corner, mult)
        for li in range(len(C.CUT_LADDER)):
            for k in C.GRID_K:
                for L in C.GRID_L:
                    lg = ledger(u, k, L, f, li)
                    if lg["B_api"] <= C.BUDGET - C.RESERVE and floors_ok(lg):
                        return {"outcome": "K1" if li == 0 else "K2", "cuts": C.CUT_LADDER[li],
                                "cell": {"components": k, "lines": L}, "ledger": lg}
        return {"outcome": "K3", "cuts": None, "cell": None,
                "ledger": ledger(u, 3, min(C.GRID_L), f, len(C.CUT_LADDER) - 1)}
    finally:
        if saved:
            for r, (lo, hi) in zip(rows, saved):
                r["d_low"], r["d_high"] = lo, hi


def decide(rows, audit, diff_text, rc2_path):
    pre = preflight(rows, rc2_path)
    status, why = validity(rows, audit, pre)
    if status != "OK":
        return {"recommendation": status, "reason": why, "preflight": pre}
    eff = effort_decision(rows)
    pe, mult = eff["pricing_effort"], eff["high_multiplier"]
    f, f_notes = invalidation_fraction(rows, diff_text)
    try:
        mid, hc = select(rows, pe, "mid", f, mult), select(rows, pe, "hc", f, mult)
        prop = {c: select(rows, pe, "mid", f, mult, c) for c in ("low", "high")}
    except Insufficient as e:
        return {"recommendation": "INSUFFICIENT EVIDENCE", "reason": str(e), "preflight": pre, "effort": eff}
    key = lambda d: (d["outcome"], d["cuts"], json.dumps(d["cell"]))
    usable = [r for r in measured(rows) if r["fit_usable"] and r["effort"] == pe]
    turns = {t: math.ceil(1.5 * max(r["turns"] for r in usable if r["type"] == t))
             for t in sorted({r["type"] for r in usable})}
    return {
        "recommendation": hc["outcome"], "cell": hc["cell"], "cuts": hc["cuts"],
        "label": "stable" if key(mid) == key(hc) and eff["stable"] else "range-sensitive",
        "effort": eff, "invalidation_fraction": f, "invalidation_notes": f_notes,
        "mid": {"outcome": mid["outcome"], "cell": mid["cell"], "cuts": mid["cuts"], "B_api": mid["ledger"]["B_api"]},
        "high_corner_ledger": hc["ledger"],
        "proposal_changes_decision": key(prop["low"]) != key(prop["high"]),
        "turn_ceilings": turns, "preflight": pre,
        "lower_bound_runs": [r["id"] for r in measured(rows) if r["lower_bound"]],
    }


def per_run_table(rows):
    keep = ("id", "type", "repo", "scope_role", "effort", "state", "subtype", "turns", "num_turns_cli", "I", "W",
            "R", "O", "W1h_share", "ttl_split_estimated", "reconcile_gap", "helper_models", "helper_tokens",
            "helper_cost_cli", "cost_raw", "cost_warm", "cost_cold", "d_low", "d_high", "total_cost_usd_cli",
            "duration_ms", "evidenced", "answered", "questions", "missing", "malformed", "duplicates",
            "unknown_ids", "valid_locators", "locators", "compactions")
    return [{k: r.get(k) for k in keep} for r in rows]


def main(home):
    rows, audit = load(home)
    out = {"runs": per_run_table(rows), "attempts": audit,
           "launches": len(audit), "helper_totals": {
               "tokens": sum(r.get("helper_tokens", 0) for r in rows),
               "cost_cli": sum(r.get("helper_cost_cli", 0) for r in rows)}}
    out["decision"] = decide(rows, audit, load_diff(home), os.path.join(home, "rc2-accepted.json"))
    print(json.dumps(out, indent=1, default=str))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else C.E5_HOME)
