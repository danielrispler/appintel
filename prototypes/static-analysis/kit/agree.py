"""Agreement between the two labelling families, and adjudication bookkeeping (protocol section 4).

  agree.py packets  --proposals L1_flows.jsonl --out packets_for_L2.jsonl
  agree.py facts    --a codex_facts.jsonl --b agy_facts.jsonl --out DIR
  agree.py flows    --proposals A.jsonl --verdicts B_verdicts.jsonl --out DIR   (run once per direction)
  agree.py finalize --agreed DIR/agreed.jsonl --decisions adjudication.jsonl --out accepted.jsonl

Adjudication decisions are JSONL rows {"id", "decision": accept|reject|unresolved|edit,
"label" (when edit), "reasoning"}; reasoning is mandatory.
"""
import argparse
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import read_jsonl, write_jsonl  # noqa: E402
from match import match_facts  # noqa: E402

SEED = "appintel-e12-adjudication"
AGREED_SAMPLE = 0.20
ESCALATE_ABOVE = 0.10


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


def facts(a, b):
    by_repo = {}
    for side, rows in (("a", a), ("b", b)):
        for r in rows:
            by_repo.setdefault(r["repo"], {"a": [], "b": []})[side].append(r)
    agreed, adjudicate = [], []
    for repo in sorted(by_repo):
        ga, gb = by_repo[repo]["a"], by_repo[repo]["b"]
        pairs, ua, ub = match_facts(ga, gb)
        for i, j in pairs:
            row = dict(ga[i], provenance="agreed", partner_id=gb[j]["id"])
            agreed.append(row)
        adjudicate += [dict(ga[i], disagreement="only_a") for i in ua]
        adjudicate += [dict(gb[j], disagreement="only_b") for j in ub]
    return agreed, adjudicate


def _hop_files(spans):
    return sorted({s["path"] for s in spans})


def flows(proposals, verdicts):
    vby = {v["id"]: v for v in verdicts}
    agreed, adjudicate = [], []
    for p in proposals:
        v = vby.get(p["id"])
        if v is None:
            adjudicate.append(dict(p, disagreement="no_verdict"))
            continue
        pol_ok = (p["polarity"] == "positive" and v["verdict"] == "flow") or \
                 (p["polarity"] == "negative" and v["verdict"] in ("no_flow", "transformed"))
        hops_ok = p["polarity"] == "negative" or _hop_files(p.get("hops", [])) == _hop_files(v.get("hops", []))
        if pol_ok and hops_ok:
            agreed.append(dict(p, provenance="agreed", cross_check=v))
        else:
            adjudicate.append(dict(p, disagreement="polarity" if not pol_ok else "hops", cross_check=v))
    return agreed, adjudicate


def agreed_sample(agreed):
    """Seeded 20% of agreed items per class (facts) or stratum (flows), at least one per group."""
    groups = {}
    for r in agreed:
        groups.setdefault(r.get("class") or r.get("stratum"), []).append(r)
    out = []
    for g in sorted(groups):
        rows = sorted(groups[g], key=lambda r: r["id"])
        k = max(1, round(len(rows) * AGREED_SAMPLE))
        out += random.Random("%s:%s" % (SEED, g)).sample(rows, k)
    return out


def finalize(agreed, decisions, adjudicated_rows):
    """accepted = agreed items not overturned + adjudicated accepts/edits. Returns (accepted, unresolved,
    escalations). A group whose sampled agreed items are wrong in more than 10% of cases is listed in
    escalations: every agreed item of that group must then be adjudicated before finalize is rerun."""
    dby = {d["id"]: d for d in decisions}
    for d in decisions:
        if not d.get("reasoning", "").strip():
            raise SystemExit("decision %s has no reasoning" % d["id"])
    sampled = [r for r in agreed if r["id"] in dby]
    errors = {}
    for r in sampled:
        g = r.get("class") or r.get("stratum")
        e = errors.setdefault(g, [0, 0])
        e[1] += 1
        if dby[r["id"]]["decision"] != "accept":
            e[0] += 1
    undecided = {(r.get("class") or r.get("stratum")) for r in agreed if r["id"] not in dby}
    escalations = sorted(g for g, (bad, n) in errors.items()
                         if n and bad / n > ESCALATE_ABOVE and g in undecided)
    accepted, unresolved = [], []
    for r in list(agreed) + list(adjudicated_rows):
        d = dby.get(r["id"])
        if d is None:
            if r.get("provenance") == "agreed":
                accepted.append(dict(r, status="accepted", provenance="agreed-unreviewed"))
            else:
                raise SystemExit("adjudication missing for %s" % r["id"])
        elif d["decision"] == "accept":
            prov = "agreed-validated" if r.get("provenance") == "agreed" else "adjudicated"
            accepted.append(dict(r, status="accepted", provenance=prov))
        elif d["decision"] == "edit":
            accepted.append(dict(d["label"], status="accepted", provenance="adjudicated"))
        elif d["decision"] == "unresolved":
            unresolved.append(dict(r, status="unresolved", provenance="adjudicated"))
    return accepted, unresolved, escalations


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("packets"); p.add_argument("--proposals", required=True); p.add_argument("--out", required=True)
    f = sub.add_parser("facts"); f.add_argument("--a", required=True); f.add_argument("--b", required=True); f.add_argument("--out", required=True)
    fl = sub.add_parser("flows"); fl.add_argument("--proposals", required=True); fl.add_argument("--verdicts", required=True); fl.add_argument("--out", required=True)
    fz = sub.add_parser("finalize")
    fz.add_argument("--agreed", required=True, nargs="+")
    fz.add_argument("--adjudicated", required=True, nargs="+")
    fz.add_argument("--decisions", required=True)
    fz.add_argument("--out", required=True)
    a = ap.parse_args()
    if a.cmd == "packets":
        write_jsonl(a.out, packets(read_jsonl(a.proposals)))
    elif a.cmd in ("facts", "flows"):
        ag, adj = facts(read_jsonl(a.a), read_jsonl(a.b)) if a.cmd == "facts" else \
            flows(read_jsonl(a.proposals), read_jsonl(a.verdicts))
        write_jsonl(os.path.join(a.out, "agreed.jsonl"), ag)
        write_jsonl(os.path.join(a.out, "to_adjudicate.jsonl"), adj + agreed_sample(ag))
        print("agreed %d, to adjudicate %d (+%d sampled agreed)" % (len(ag), len(adj), len(agreed_sample(ag))))
    else:
        agreed = [r for path in a.agreed for r in read_jsonl(path)]
        adjud = [r for path in a.adjudicated for r in read_jsonl(path) if r.get("provenance") != "agreed"]
        acc, unres, esc = finalize(agreed, read_jsonl(a.decisions), adjud)
        if esc:
            raise SystemExit("escalate: adjudicate every agreed item of %s, then rerun" % ", ".join(esc))
        write_jsonl(a.out, acc + unres)
        print("accepted %d, unresolved %d" % (len(acc), len(unres)))


if __name__ == "__main__":
    main()
