"""One-to-one fact matching (protocol section 7), shared by the agreement step and the scorer.

Two facts match when they have the same class, their unit spans overlap, and their canonical keys
are equal (exact, case preserved). Matching is one-to-one: candidate pairs are taken greedily in
order of start distance, then end distance, then input order, so a duplicate prediction can never
match twice and two same-line siblings each need their own prediction.
"""
from common import span_end, span_start, spans_overlap
from schema import fact_key


def _dist(a, b):
    (al, ac), (bl, bc) = span_start(a), span_start(b)
    (el, ec), (fl, fc) = span_end(a), span_end(b)
    return (abs(al - bl), abs(ac - bc), abs(el - fl), abs(ec - fc))


def match_facts(gold, pred):
    """Returns (pairs, unmatched_gold, unmatched_pred) as index lists. Facts whose key is None
    (unresolved) never match; callers decide how to count them."""
    cands = []
    for gi, g in enumerate(gold):
        gk = fact_key(g)
        if gk is None:
            continue
        for pi, p in enumerate(pred):
            if p["class"] != g["class"] or fact_key(p) != gk:
                continue
            if spans_overlap(g["unit"], p["unit"]):
                cands.append((_dist(g["unit"], p["unit"]), gi, pi))
    cands.sort()
    used_g, used_p, pairs = set(), set(), []
    for _, gi, pi in cands:
        if gi in used_g or pi in used_p:
            continue
        used_g.add(gi)
        used_p.add(pi)
        pairs.append((gi, pi))
    return (sorted(pairs),
            [i for i in range(len(gold)) if i not in used_g],
            [i for i in range(len(pred)) if i not in used_p])
