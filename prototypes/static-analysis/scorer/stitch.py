"""Cross-component HTTP stitch scorer (protocol sections 5 and 7). Holds for the one storefront/API system only.

H11 roster: accepted outbound_call facts with client fetch|axios and attrs.target_route set to a route
span or "external". It holds every such call in the storefront's sampled files plus the client call of
every cross-component pair (labelled even outside the sample). Internal targets form the gold pairs.
Predicted pairs: [{"client_unit": span, "route_unit": span}] from the frozen matcher.
A predicted pair whose client unit overlaps no roster call is ignored and counted.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kit"))
from common import ratio, spans_overlap  # noqa: E402
from schema import pair_problems  # noqa: E402


def eligible_calls(gold_facts, repo, drawn_pairs=None):
    """The H11 roster. Sampled calls always count; a roster-only call (outside the sample) counts only
    when it is the client call of a drawn pair, so proposed but undrawn pairs never enter the denominator.
    drawn_pairs=None admits no roster-only call."""
    drawn = drawn_pairs or []
    out = []
    for g in gold_facts:
        a = g.get("attrs") or {}
        if not (g["repo"] == repo and g["class"] == "outbound_call" and g.get("status", "accepted") == "accepted"
                and g["key"].get("client") in ("fetch", "axios")
                and (isinstance(a.get("target_route"), dict) or a.get("target_route") == "external")):
            continue
        if a.get("roster_only") and not any(spans_overlap(g["unit"], p["client_call"]) for p in drawn):
            continue
        out.append(g)
    return out


def drawn_pairs_of(flow_golds):
    """Pair records of the drawn cross-component pairs (from flows_<split>.jsonl)."""
    seen = {}
    for g in flow_golds:
        if g.get("half") == "client" and g.get("status", "accepted") == "accepted":
            seen[g["pair"]["id"]] = g["pair"]
    return [seen[k] for k in sorted(seen)]


def score_pairs(gold_facts, repo, predicted, drawn_pairs=None):
    calls = eligible_calls(gold_facts, repo, drawn_pairs)
    gold_pairs = [(i, c["attrs"]["target_route"]) for i, c in enumerate(calls) if isinstance(c["attrs"]["target_route"], dict)]
    tp_gold, tp, fp, ignored = set(), 0, 0, 0
    for p in predicted:
        hits = [i for i, c in enumerate(calls) if spans_overlap(c["unit"], p["client_unit"])]
        if not hits:
            ignored += 1
            continue
        ok = [i for i in hits if isinstance(calls[i]["attrs"]["target_route"], dict)
              and spans_overlap(calls[i]["attrs"]["target_route"], p["route_unit"]) and i not in tp_gold]
        if ok:
            tp_gold.add(ok[0])
            tp += 1
        else:
            fp += 1
    return {"pair_precision": ratio(tp, tp + fp), "pair_recall": ratio(len(tp_gold), len(gold_pairs)),
            "eligible_calls": len(calls), "gold_pairs": len(gold_pairs), "false_stitches": fp,
            "ignored_predictions": ignored}


def end_to_end(flow_golds, arm_results, predicted):
    """Pairs recovered end to end: both halves credited for the arm, the halves agree on route identity
    and wire field (the client sends the field the server reads), and the (client call, route) pair was
    predicted. Inconsistent pairs are counted, never recovered."""
    pairs = {}
    for g in flow_golds:
        if g.get("half") and g.get("status", "accepted") == "accepted":
            pairs.setdefault(g["pair"]["id"], []).append(g)
    done, inconsistent, total = 0, 0, 0
    for pid, halves in pairs.items():
        if sorted(h["half"] for h in halves) != ["client", "server"]:
            continue
        total += 1
        if pair_problems(halves):
            inconsistent += 1
            continue
        if not all(arm_results.get(h["candidate_id"]) == "credited" for h in halves):
            continue
        pr = halves[0]["pair"]
        if any(spans_overlap(p["client_unit"], pr["client_call"]) and spans_overlap(p["route_unit"], pr["route"])
               for p in predicted):
            done += 1
    return dict(ratio(done, total), inconsistent_pairs=inconsistent)


def pairs_off_roster(flow_golds, gold_facts, repo):
    """R1 check: every cross-component pair's client call must be on the H11 roster (an accepted
    fetch/axios outbound_call whose target_route overlaps the pair's route)."""
    calls = eligible_calls(gold_facts, repo, drawn_pairs_of(flow_golds))
    out = []
    for g in flow_golds:
        if g.get("half") != "client":
            continue
        pr = g["pair"]
        if not any(spans_overlap(c["unit"], pr["client_call"]) and isinstance(c["attrs"]["target_route"], dict)
                   and spans_overlap(c["attrs"]["target_route"], pr["route"]) for c in calls):
            out.append(pr["id"])
    return sorted(out)
