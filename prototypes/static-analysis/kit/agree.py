"""Agreement between the two labelling families, and adjudication bookkeeping (protocol section 4.3).

  agree.py packets  --proposals L1_flows.jsonl --out packets_for_L2.jsonl
  agree.py facts    --a codex_facts.jsonl --b agy_facts.jsonl --out DIR
  agree.py flows    --proposals A.jsonl --verdicts B_verdicts.jsonl --out DIR   (run once per direction)
  agree.py finalize --batch DIR [DIR ...] --decisions adjudication.jsonl --out accepted.jsonl

'facts' and 'flows' write agreed.jsonl, to_adjudicate.jsonl (disagreements) and audit_roster.jsonl (the
seeded 20% of agreed items). finalize refuses unless every disagreement and every roster id has a decision.
Decisions are JSONL rows {"id", "decision": accept|reject|unresolved|edit, "label" (for edit), "reasoning"}.
"""
import argparse
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import read_jsonl, spans_overlap, write_jsonl  # noqa: E402
from match import match_facts  # noqa: E402
from schema import decision_attrs  # noqa: E402

SEED = "appintel-e12-adjudication"
AGREED_SAMPLE = 0.20
ESCALATE_ABOVE = 0.10


class Refused(Exception):
    pass


def packets(proposals):
    """Blind cross-check packets: endpoints and fields only, no polarity, stratum, reason or hops."""
    out = []
    for p in proposals:
        out.append({"id": p["id"], "repo": p["repo"],
                    "question": "Does the value at the source reach the sink unchanged (copy, field access, "
                                "destructuring, spread, serialisation and validation that returns its input "
                                "allowed; hashing, pseudonymisation, encryption, truncation not allowed)?",
                    "source": {k: p["source"][k] for k in ("kind", "span", "field")},
                    "sink": {k: p["sink"][k] for k in ("kind", "span", "field")},
                    "answer_with": {"verdict": "flow | no_flow | transformed | unsure",
                                    "hops": "[span] functions crossed, in order", "reason": "one line"}})
    return out


def attrs_agree(a, b):
    da, db = decision_attrs(a), decision_attrs(b)
    if da != db:
        return False
    ta, tb = (a.get("attrs") or {}).get("target_route"), (b.get("attrs") or {}).get("target_route")
    if isinstance(ta, dict) and isinstance(tb, dict) and not spans_overlap(ta, tb):
        return False  # both internal, but different routes
    return True


def facts(a, b):
    """Unit and key must match one-to-one AND the decision-bearing attributes must agree."""
    by_repo = {}
    for side, rows in (("a", a), ("b", b)):
        for r in rows:
            by_repo.setdefault(r["repo"], {"a": [], "b": []})[side].append(r)
    agreed, adjudicate = [], []
    for repo in sorted(by_repo):
        ga, gb = by_repo[repo]["a"], by_repo[repo]["b"]
        pairs, ua, ub = match_facts(ga, gb)
        for i, j in pairs:
            if attrs_agree(ga[i], gb[j]):
                agreed.append(dict(ga[i], provenance="agreed", partner_id=gb[j]["id"]))
            else:
                adjudicate.append(dict(ga[i], disagreement="attributes", partner=gb[j]))
        adjudicate += [dict(ga[i], disagreement="only_a") for i in ua]
        adjudicate += [dict(gb[j], disagreement="only_b") for j in ub]
    return agreed, adjudicate


def _hop_files(spans):
    return sorted({s["path"] for s in spans})


def flows(proposals, verdicts):
    """A positive needs verdict 'flow' and the same files crossed. An N2 negative needs 'transformed';
    other negatives need 'no_flow'. Anything else, including 'unsure' or no verdict, is adjudicated."""
    vby = {v["id"]: v for v in verdicts}
    agreed, adjudicate = [], []
    for p in proposals:
        v = vby.get(p["id"])
        if v is None:
            adjudicate.append(dict(p, disagreement="no_verdict"))
            continue
        if p["polarity"] == "positive":
            ok = v["verdict"] == "flow"
            why = "polarity" if not ok else None
            if ok and _hop_files(p.get("hops", [])) != _hop_files(v.get("hops", [])):
                ok, why = False, "hops"
        else:
            want = "transformed" if p["stratum"] == "N2" else "no_flow"
            ok = v["verdict"] == want
            why = None if ok else ("polarity" if v["verdict"] == "flow" else "negative_kind")
        if ok:
            agreed.append(dict(p, provenance="agreed", cross_check=v))
        else:
            adjudicate.append(dict(p, disagreement=why, cross_check=v))
    return agreed, adjudicate


def _group(r):
    return r.get("class") or r.get("stratum")


def audit_roster(agreed):
    """Seeded 20% of agreed items per class (facts) or stratum (flows), at least one per group."""
    groups = {}
    for r in agreed:
        groups.setdefault(_group(r), []).append(r)
    out = []
    for g in sorted(groups):
        rows = sorted(groups[g], key=lambda r: r["id"])
        k = max(1, round(len(rows) * AGREED_SAMPLE))
        out += [{"id": r["id"], "group": g} for r in random.Random("%s:%s" % (SEED, g)).sample(rows, k)]
    return out


def finalize_batches(batches, decisions):
    """batches: [{"agreed": rows, "adjudicate": rows, "roster": rows or None}], one per agree run.
    Refuses if any batch lacks its roster, or if a roster is not the seeded roster of that batch's agreed
    items (so an omitted or trimmed roster can never silently accept agreed labels)."""
    agreed, adjudicate, roster = [], [], []
    for i, b in enumerate(batches):
        if b.get("roster") is None:
            raise Refused("batch %d has no audit roster" % i)
        want = sorted(r["id"] for r in audit_roster(b["agreed"]))
        if sorted(r["id"] for r in b["roster"]) != want:
            raise Refused("batch %d roster is not the seeded roster of its agreed items" % i)
        agreed += b["agreed"]
        adjudicate += b["adjudicate"]
        roster += b["roster"]
    return finalize(agreed, adjudicate, roster, decisions)


def finalize(agreed, adjudicated_rows, roster, decisions):
    """Returns (accepted, unresolved). Refuses if a disagreement or a roster id lacks a decision, if a
    decision lacks reasoning, or if a group's roster error rate exceeds 10% while some agreed items of
    that group are still undecided (escalation: adjudicate all of them, then rerun).
    Use finalize_batches, which also checks that every batch carries its roster."""
    dby = {}
    for d in decisions:
        if not d.get("reasoning", "").strip():
            raise Refused("decision %s has no reasoning" % d["id"])
        dby[d["id"]] = d
    missing = sorted({r["id"] for r in roster} - set(dby)) + sorted({r["id"] for r in adjudicated_rows} - set(dby))
    if missing:
        raise Refused("decisions missing for: %s" % ", ".join(missing))
    errors = {}
    for r in roster:
        e = errors.setdefault(r["group"], [0, 0])
        e[1] += 1
        e[0] += dby[r["id"]]["decision"] != "accept"
    undecided = {_group(r) for r in agreed if r["id"] not in dby}
    esc = sorted(g for g, (bad, n) in errors.items() if bad / n > ESCALATE_ABOVE and g in undecided)
    if esc:
        raise Refused("escalate: adjudicate every agreed item of %s, then rerun" % ", ".join(esc))
    accepted, unresolved = [], []
    for r in list(agreed) + list(adjudicated_rows):
        d = dby.get(r["id"])
        base = {k: v for k, v in r.items() if k not in ("partner", "disagreement")}
        if d is None:  # agreed and not audited
            accepted.append(dict(base, status="accepted", provenance="agreed-unreviewed"))
        elif d["decision"] == "accept":
            prov = "agreed-validated" if r.get("provenance") == "agreed" else "adjudicated"
            accepted.append(dict(base, status="accepted", provenance=prov))
        elif d["decision"] == "edit":
            accepted.append(dict(d["label"], status="accepted", provenance="adjudicated"))
        elif d["decision"] == "unresolved":
            unresolved.append(dict(base, status="unresolved", provenance="adjudicated"))
    return accepted, unresolved


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("packets"); p.add_argument("--proposals", required=True); p.add_argument("--out", required=True)
    f = sub.add_parser("facts"); f.add_argument("--a", required=True); f.add_argument("--b", required=True); f.add_argument("--out", required=True)
    fl = sub.add_parser("flows"); fl.add_argument("--proposals", required=True); fl.add_argument("--verdicts", required=True); fl.add_argument("--out", required=True)
    fz = sub.add_parser("finalize")
    fz.add_argument("--batch", required=True, nargs="+", help="output directories of agree facts/flows runs")
    fz.add_argument("--decisions", required=True)
    fz.add_argument("--out", required=True)
    a = ap.parse_args()
    if a.cmd == "packets":
        write_jsonl(a.out, packets(read_jsonl(a.proposals)))
    elif a.cmd in ("facts", "flows"):
        ag, adj = facts(read_jsonl(a.a), read_jsonl(a.b)) if a.cmd == "facts" else \
            flows(read_jsonl(a.proposals), read_jsonl(a.verdicts))
        roster = audit_roster(ag)
        write_jsonl(os.path.join(a.out, "agreed.jsonl"), ag)
        write_jsonl(os.path.join(a.out, "to_adjudicate.jsonl"), adj)
        write_jsonl(os.path.join(a.out, "audit_roster.jsonl"), roster)
        print("agreed %d (audit roster %d), to adjudicate %d" % (len(ag), len(roster), len(adj)))
    else:
        batches = []
        for d in a.batch:
            rp = os.path.join(d, "audit_roster.jsonl")
            batches.append({"agreed": read_jsonl(os.path.join(d, "agreed.jsonl")),
                            "adjudicate": read_jsonl(os.path.join(d, "to_adjudicate.jsonl")),
                            "roster": read_jsonl(rp) if os.path.isfile(rp) else None})
        try:
            acc, unres = finalize_batches(batches, read_jsonl(a.decisions))
        except Refused as e:
            raise SystemExit(str(e))
        write_jsonl(a.out, acc + unres)
        print("accepted %d, unresolved %d" % (len(acc), len(unres)))


if __name__ == "__main__":
    main()
