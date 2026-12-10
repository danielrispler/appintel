"""Frozen decision tables (protocol section 8), applied to held-out scores only.

  decide.py e1 --scores e1_heldout.json --cost cost.json [--config config/e1.json]
  decide.py e2 --scores DIR_WITH_<combination>.json [--config config/e2.json]

Near threshold: a gate, increment or sufficiency boundary that one item would flip. Every such boundary
is listed with its arm (or combination and class); 'near_threshold' is true when one of them could change
the decision. #80 then decides with that caveat.
"""
import argparse
import json
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
CONFIG = os.path.join(os.path.dirname(HERE), "config")


def _passes_min(k, n, t):
    return n > 0 and k / n >= t


def _near_min(k, n, t):
    """True if one more or one fewer success flips a 'k/n >= t' gate."""
    if n == 0:
        return False
    now = _passes_min(k, n, t)
    return any(_passes_min(k2, n, t) != now for k2 in (k - 1, k + 1) if 0 <= k2 <= n)


def _near_max(k, n, t):
    if n == 0:
        return False
    now = k / n <= t
    return any((k2 / n <= t) != now for k2 in (k - 1, k + 1) if 0 <= k2 <= n)


def e1_gates(m, g):
    r, cf, fcr, ev, n2e = m["recall"], m["cross_file_recall"], m["fcr"], m["evaluable_share"], m["n2_evaluable"]
    gates = {
        "recall": (_passes_min(r["k"], r["n"], g["recall_min"]), _near_min(r["k"], r["n"], g["recall_min"])),
        "cross_file_recall": (_passes_min(cf["k"], cf["n"], g["cross_file_recall_min"]),
                              _near_min(cf["k"], cf["n"], g["cross_file_recall_min"])),
        "fcr": (fcr["n"] > 0 and fcr["k"] / fcr["n"] <= g["fcr_max"], _near_max(fcr["k"], fcr["n"], g["fcr_max"])),
        # zero tolerance, and only meaningful if enough N2 negatives were evaluable (otherwise untested)
        "n2_none_confirmed": (m["n2_confirmed"] <= g["n2_confirmed_max"]
                              and _passes_min(n2e["k"], n2e["n"], g["n2_min_evaluable_share"]), False),
        "evaluable_share": (_passes_min(ev["k"], ev["n"], g["evaluable_share_min"]),
                            _near_min(ev["k"], ev["n"], g["evaluable_share_min"])),
    }
    return {"qualifies": all(p for p, _ in gates.values()),
            "near_threshold": sorted(k for k, (_, near) in gates.items() if near),
            "gates": {k: p for k, (p, _) in gates.items()},
            "n2_untested": not _passes_min(n2e["k"], n2e["n"], g["n2_min_evaluable_share"])}


def _tie_key(arm, m, cfg, cost, components):
    c = cost.get(arm, {})
    return (m["false_confirmations"], -m["credited_positives"], -m["credited_cross_file"], components,
            tuple(c.get(k, math.inf) for k in cfg["cost_order"]))


def _gain(inc, mc, mb):
    if inc["metric"] == "false_confirmations":
        return mb["false_confirmations"] - mc["false_confirmations"], inc["min_reduction_items"]
    if inc["metric"] == "credited_positives":
        return mc["credited_positives"] - mb["credited_positives"], inc["min_gain_items"]
    return mc["credited_cross_file"] - mb["credited_cross_file"], inc["min_gain_items"]


def h5(scores, singles):
    """C0 against the best engine on intra-function positives; inconclusive without a usable denominator."""
    if "C0" not in scores:
        return "not run"
    c0 = scores["C0"]["metrics"]["intra_function"]["recall"]
    best = max((scores[a]["metrics"]["intra_function"]["recall"]["k"] for a in singles), default=0)
    if c0["n"] == 0 or best == 0:
        return "inconclusive (no usable denominator)"
    return "supported" if c0["k"] >= 0.8 * best else "falsified"


def decide_e1(scores, cost, cfg):
    g = cfg["gates"]
    singles = [a for a in cfg["single_arms"] if a in scores]
    combos = {k: v for k, v in cfg["combinations"].items() if k in scores}
    table = {a: e1_gates(scores[a]["metrics"], g) for a in singles + list(combos)}
    comps = {a: 1 for a in singles}
    comps.update({k: len(v["of"]) + (1 if v["rule"] == "stitch" else 0) for k, v in combos.items()})
    tk = lambda a: _tie_key(a, scores[a]["metrics"], cfg, cost, comps[a])  # noqa: E731
    q_singles = sorted((a for a in singles if table[a]["qualifies"]), key=tk)
    best_single = q_singles[0] if q_singles else None
    eligible, notes, boundaries = [], {}, []
    for name, c in combos.items():
        if not table[name]["qualifies"]:
            notes[name] = "fails a gate"
            continue
        base = c["baseline"] if c["baseline"] != "best_single" else best_single
        if base is None or not table.get(base, {}).get("qualifies"):
            eligible.append(name)
            notes[name] = "qualifies; baseline %s does not" % (base or "none")
            continue
        gain, need = _gain(cfg["increments"][name], scores[name]["metrics"], scores[base]["metrics"])
        ok = gain >= need
        notes[name] = ("beats baseline %s" if ok else "no required gain over %s") % base
        if gain in (need - 1, need):
            boundaries.append({"arm": name, "boundary": "increment over %s" % base, "gain": gain, "needed": need})
        if ok:
            eligible.append(name)
    selected = sorted(eligible, key=tk)[0] if eligible else best_single
    for arm, t in table.items():
        failing = [k for k, p in t["gates"].items() if not p]
        if arm == selected:
            boundaries += [{"arm": arm, "boundary": gate} for gate in t["near_threshold"]]
        elif len(failing) == 1 and failing[0] in t["near_threshold"]:
            boundaries.append({"arm": arm, "boundary": failing[0], "contender": "one item from qualifying"})
    any_m = next(iter(scores.values()))["metrics"]
    below_quota = any_m["positives"] < g["min_positives"] or any_m["negatives"] < g["min_negatives"]
    h1 = None
    if "J0" in scores and scores["J0"]["metrics"]["fcr"]["rate"] is not None:
        r = scores["J0"]["metrics"]["fcr"]["rate"]
        band = cfg["h1_band"]
        h1 = "supported" if r > band["confirmed_above"] else ("falsified" if r <= band["falsified_at_or_below"] else "inconclusive band")
    if below_quota:
        outcome, selected = "inconclusive: below quota", None
    else:
        outcome = "selected" if selected else "none qualifies"
    return {"outcome": outcome, "selected": selected, "near_threshold": bool(boundaries),
            "boundaries": boundaries, "table": table, "combination_notes": notes, "h1": h1, "h5": h5(scores, singles)}


def decide_e2(scores, cfg):
    """scores: {combination: e2 score dict}. Selects the cheapest combination covering every class any
    combination qualifies; else the one covering most of them (cost order breaks ties)."""
    t = cfg["thresholds"]
    status, boundaries = {}, []
    for combo, s in scores.items():
        st = {}
        for cls in cfg["classes"]:
            c = s["classes"][cls]
            cov = c["coverage"]["rate"] or 0.0
            if cov < t["min_coverage"]:
                st[cls] = {"status": "inconclusive_incomplete", "provisional": True}
                continue
            if c["gold"] in (t["min_gold_per_class"] - 1, t["min_gold_per_class"]):
                boundaries.append({"combination": combo, "class": cls, "boundary": "sufficiency", "gold": c["gold"]})
            if c["gold"] < t["min_gold_per_class"]:
                st[cls] = {"status": "insufficient", "provisional": True}
                continue
            p_ok = _passes_min(c["matched"], c["pred"], t["precision_min"])
            r_ok = _passes_min(c["matched"], c["gold"], t["recall_min"])
            if _near_min(c["matched"], c["pred"], t["precision_min"]):
                boundaries.append({"combination": combo, "class": cls, "boundary": "precision"})
            if _near_min(c["matched"], c["gold"], t["recall_min"]):
                boundaries.append({"combination": combo, "class": cls, "boundary": "recall"})
            st[cls] = {"status": "qualifies" if p_ok and r_ok else "fails", "provisional": cov < 1.0}
        status[combo] = st
    order = [c for c in cfg["cost_order"] if c in scores]
    q = {c: {cls for cls, v in status[c].items() if v["status"] == "qualifies"} for c in order}
    union = set().union(*q.values()) if q else set()
    covering = [c for c in order if union <= q[c]]
    if not union:
        selected = None
    elif covering:
        selected = covering[0]
    else:
        selected = sorted(order, key=lambda c: (-len(q[c] & union), order.index(c)))[0]
    per_class = {}
    for cls in cfg["classes"]:
        prov = " (provisional)" if order and status[order[0]][cls]["provisional"] else ""
        if all(status[c][cls]["status"] == "inconclusive_incomplete" for c in order):
            per_class[cls] = "inconclusive (incomplete labelling)"
        elif selected and cls in q[selected]:
            per_class[cls] = "supported by %s%s" % (selected, prov)
        elif cls in union:
            per_class[cls] = "achievable only with %s%s" % (", ".join(c for c in order if cls in q[c]), prov)
        elif all(status[c][cls]["status"] == "insufficient" for c in order):
            per_class[cls] = "insufficient (provisional)"
        else:
            per_class[cls] = "partial%s" % prov
    partial = sum(1 for v in per_class.values() if v.startswith("partial"))
    return {"selected": selected, "per_class": per_class, "status": status, "boundaries": boundaries,
            "near_threshold": bool(boundaries), "structural_route_to_80": partial >= 3}


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    a1 = sub.add_parser("e1"); a1.add_argument("--scores", required=True); a1.add_argument("--cost", required=True)
    a1.add_argument("--config", default=os.path.join(CONFIG, "e1.json"))
    a2 = sub.add_parser("e2"); a2.add_argument("--scores", required=True)
    a2.add_argument("--config", default=os.path.join(CONFIG, "e2.json"))
    a = ap.parse_args()
    with open(a.config, encoding="utf-8") as f:
        cfg = json.load(f)
    if a.cmd == "e1":
        with open(a.scores, encoding="utf-8") as f:
            scores = json.load(f)
        with open(a.cost, encoding="utf-8") as f:
            cost = json.load(f)
        print(json.dumps(decide_e1(scores, cost, cfg), indent=2, sort_keys=True))
    else:
        scores = {}
        for fn in os.listdir(a.scores):
            if fn.endswith(".json"):
                with open(os.path.join(a.scores, fn), encoding="utf-8") as f:
                    scores[fn[:-5]] = json.load(f)
        print(json.dumps(decide_e2(scores, cfg), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
