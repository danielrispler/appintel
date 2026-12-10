"""Assemble the ground truth from the families' labelling output (protocol section 4.3 and Amendment A1).

  gtbuild.py collect  --gt-dir $SA_GT_DIR --dest CORPUS   per family: facts, completion, flows; validation
  gtbuild.py packets  --gt-dir $SA_GT_DIR                 blind packets of Codex's held-out flows (and of any
                                                          second-family held-out proposals, for Codex)
  gtbuild.py agree    --gt-dir $SA_GT_DIR                 agreement batches
  gtbuild.py finalize --gt-dir $SA_GT_DIR --dest CORPUS   after adjudication: accepted labels, completion, provenance

Amendment A1: tuning repositories are Codex alone (single-family, 20% audit). Held-out repositories pair Codex
with a second family: Gemini ('agy') or, for the remainder, the Claude fallback ('claude').
Layout under $SA_GT_DIR: labelling/ (raw, per family), work/ (collected, batches), adjudication/decisions.jsonl;
at the root the frozen artefacts facts.jsonl, completion.jsonl, flows_accepted.jsonl, ground-truth.provenance.json
(then draw writes flows_<split>.jsonl and candidates_<split>.jsonl). A label failing validation goes to adjudication.
"""
import argparse
import glob
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, read_jsonl, spans_overlap, write_jsonl  # noqa: E402
import agree  # noqa: E402
import completion  # noqa: E402
import corpus  # noqa: E402
import validate  # noqa: E402

FAMILIES = ("codex", "agy", "claude")
SECOND = ("agy", "claude")
SAMPLE_DIR = os.path.join(ROOT, "labelling", "sample")


def _split_of():
    return {r["name"]: r["split"] for r in corpus.lock()["repos"]}


def _rows(pattern):
    return [r for p in sorted(glob.glob(pattern)) for r in read_jsonl(p)]


def collect(gt, dest):
    samples = completion.load_samples(SAMPLE_DIR)
    cx = validate.Corpus(dest)
    report = {}
    for fam in FAMILIES:
        facts = _rows(os.path.join(gt, "labelling", "timed-batch", fam, "*.labels.jsonl")) + \
            _rows(os.path.join(gt, "labelling", "facts", fam, "*", "*.labels.jsonl"))
        comp = _rows(os.path.join(gt, "labelling", "timed-batch", fam, "*.completion.jsonl")) + \
            _rows(os.path.join(gt, "labelling", "facts", fam, "*", "*.completion.jsonl"))
        roster = [r for r in _rows(os.path.join(gt, "labelling", "flows", fam, "*.roster.jsonl"))
                  if r["unit"]["path"] not in samples.get(r["repo"], {})]  # sampled files are labelled anyway
        flows = _rows(os.path.join(gt, "labelling", "flows", fam, "*.flows.jsonl"))
        bad = 0
        for f in facts + roster:
            errs = validate.validate_fact(cx, f, samples.get(f["repo"], {}))
            if errs:
                f["validation_errors"] = errs
                bad += 1
        for fl in flows:
            errs = validate.validate_flow(cx, fl)
            if errs:
                fl["validation_errors"] = errs
                bad += 1
        labelled = {(r["repo"], r["path"]) for r in comp}
        cerrs = completion.check({r: {p: e for p, e in fs.items() if (r, p) in labelled} for r, fs in samples.items()},
                                 comp, facts)
        write_jsonl(os.path.join(gt, "work", fam, "facts.jsonl"), facts + roster)
        write_jsonl(os.path.join(gt, "work", fam, "completion.jsonl"), comp)
        write_jsonl(os.path.join(gt, "work", fam, "flows.jsonl"), flows)
        report[fam] = {"facts": len(facts), "roster_facts": len(roster), "flows": len(flows), "validation_failures": bad,
                       "files_labelled": len(labelled), "completion_problems": cerrs[:10], "completion_problem_count": len(cerrs)}
    return report


def _held_out(rows):
    so = _split_of()
    return [r for r in rows if so.get(r["repo"]) == "held_out"]


def _tuning(rows):
    so = _split_of()
    return [r for r in rows if so.get(r["repo"]) == "tuning"]


def _load(gt, fam, kind):
    p = os.path.join(gt, "work", fam, kind)
    return read_jsonl(p) if os.path.isfile(p) else []


def packets(gt):
    codex_ho = [r for r in _held_out(_load(gt, "codex", "flows.jsonl")) if not r.get("validation_errors")]
    write_jsonl(os.path.join(gt, "work", "packets_codex_heldout.jsonl"), agree.packets(codex_ho))
    second_ho = [r for fam in SECOND for r in _held_out(_load(gt, fam, "flows.jsonl")) if not r.get("validation_errors")]
    write_jsonl(os.path.join(gt, "work", "packets_second_heldout.jsonl"), agree.packets(second_ho))
    return {"codex_heldout_packets": len(codex_ho), "second_heldout_packets": len(second_ho)}


def _split_valid(rows):
    ok = [r for r in rows if not r.get("validation_errors")]
    bad = [dict(r, disagreement="validation_failed") for r in rows if r.get("validation_errors")]
    return ok, bad


def _batch(out, ag, adj):
    write_jsonl(os.path.join(out, "agreed.jsonl"), ag)
    write_jsonl(os.path.join(out, "to_adjudicate.jsonl"), adj)
    write_jsonl(os.path.join(out, "audit_roster.jsonl"), agree.audit_roster(ag))
    return {"agreed": len(ag), "to_adjudicate": len(adj), "roster": len(agree.audit_roster(ag))}


def _single(rows):
    """Single-family items enter as 'agreed' (so the seeded 20% roster audits them) and stay marked."""
    ok, bad = _split_valid(rows)
    return [dict(r, provenance="agreed", single_family=True) for r in ok], [dict(r, single_family=True) for r in bad]


def duplicate_ids(a_rows, b_rows):
    out = {}
    for a in a_rows:
        for b in b_rows:
            if a["repo"] == b["repo"] and a.get("half") == b.get("half") \
                    and spans_overlap(a["source"]["span"], b["source"]["span"]) \
                    and spans_overlap(a["sink"]["span"], b["sink"]["span"]):
                out.setdefault(a["id"], b["id"])
                out.setdefault(b["id"], a["id"])
    return out


def run_agree(gt):
    work = os.path.join(gt, "work")
    rep = {}
    codex_facts = _load(gt, "codex", "facts.jsonl")
    # tuning facts: Codex alone
    ag, adj = _single(_tuning(codex_facts))
    rep["facts_tuning_single"] = _batch(os.path.join(work, "batch-facts-tuning"), ag, adj)
    # held-out facts: Codex against the second family
    fa, fa_bad = _split_valid(_held_out(codex_facts))
    fb, fb_bad = _split_valid([r for fam in SECOND for r in _held_out(_load(gt, fam, "facts.jsonl"))])
    ag, adj = agree.facts(fa, fb)
    # a file the second family did not label is not a disagreement: those items stay unmatched and are
    # excluded through completion (incomplete), so drop 'only_a' rows from files the second family never saw
    seen = {(r["repo"], r["path"]) for fam in SECOND for r in _load(gt, fam, "completion.jsonl")}
    unseen = [r for r in adj if r.get("disagreement") == "only_a" and (r["repo"], r["unit"]["path"]) not in seen
              and not (r.get("attrs") or {}).get("roster_only")]
    adj = [r for r in adj if r not in unseen]
    rep["facts_heldout"] = _batch(os.path.join(work, "batch-facts-heldout"), ag, adj + fa_bad + fb_bad)
    rep["facts_heldout"]["codex_only_in_files_without_second_family"] = len(unseen)
    # flows
    codex_flows = _load(gt, "codex", "flows.jsonl")
    ag, adj = _single(_tuning(codex_flows))
    rep["flows_tuning_single"] = _batch(os.path.join(work, "batch-flows-tuning"), ag, adj)
    res = {}
    props, bad = _split_valid(_held_out(codex_flows))
    v2 = [v for fam in SECOND for v in _rows(os.path.join(gt, "labelling", "crosscheck", fam, "*.verdicts.jsonl"))]
    a1, d1 = agree.flows(props, v2)
    res["codex"] = (a1, d1 + bad)
    props2, bad2 = _split_valid([r for fam in SECOND for r in _held_out(_load(gt, fam, "flows.jsonl"))])
    vc = _rows(os.path.join(gt, "labelling", "crosscheck", "codex", "*.verdicts.jsonl"))
    a2, d2 = agree.flows(props2, vc)
    res["second"] = (a2, d2 + bad2)
    dup = duplicate_ids(res["codex"][0] + res["codex"][1], res["second"][0] + res["second"][1])
    for who in ("codex", "second"):  # near-duplicates within one family (e.g. a supplementary round)
        rows = sorted(res[who][0] + res[who][1], key=lambda r: r["id"])
        for i, a in enumerate(rows):
            for b in rows[i + 1:]:
                if b["id"] not in dup and a["id"] not in dup and duplicate_ids([a], [b]):
                    dup[a["id"]], dup[b["id"]] = b["id"], a["id"]
    for who in ("codex", "second"):
        ag, adj = res[who]
        moved = [dict(r, disagreement="duplicate_across_families", duplicate_of=dup[r["id"]]) for r in ag if r["id"] in dup]
        ag = [r for r in ag if r["id"] not in dup]
        adj = [dict(r, duplicate_of=dup[r["id"]]) if r["id"] in dup else r for r in adj] + moved
        rep["flows_heldout_%s" % who] = _batch(os.path.join(work, "batch-flows-heldout-%s" % who), ag, adj)
    rep["flow_duplicate_pairs"] = len(dup) // 2  # across and within families
    return rep


def finalize(gt, dest):
    work = os.path.join(gt, "work")
    decisions = read_jsonl(os.path.join(gt, "adjudication", "decisions.jsonl"))
    out = {}
    for name, target in (("batch-facts", "facts.jsonl"), ("batch-flows", "flows_accepted.jsonl")):
        dirs = sorted(glob.glob(os.path.join(work, name + "-*")))
        batches = [{"agreed": read_jsonl(os.path.join(d, "agreed.jsonl")),
                    "adjudicate": read_jsonl(os.path.join(d, "to_adjudicate.jsonl")),
                    "roster": read_jsonl(os.path.join(d, "audit_roster.jsonl"))} for d in dirs]
        acc, unres = agree.finalize_batches(batches, decisions)
        rows = []
        for r in acc + unres:
            r = {k: v for k, v in r.items() if k not in ("validation_errors", "cross_check", "partner_id", "partner")}
            if r.get("single_family") and r.get("provenance", "").startswith("agreed"):
                r["provenance"] = "single-family" + r["provenance"][len("agreed"):]
            rows.append(r)
        write_jsonl(os.path.join(gt, target), rows)
        out[target] = {"accepted": len(acc), "unresolved": len(unres)}
    so = _split_of()
    tuning = sorted(r for r, s in so.items() if s == "tuning")
    fams = [r for fam in FAMILIES for r in _load(gt, fam, "completion.jsonl")
            if fam == "codex" or so.get(r["repo"]) == "held_out"]
    merged = completion.merge(fams, single_family_repos=tuning)
    write_jsonl(os.path.join(gt, "completion.jsonl"), merged)
    out["completion"] = {"complete": sum(r["status"] == "complete" for r in merged), "rows": len(merged)}
    prov = {"amendment": "A1 (2026-12-10)", "tuning_single_family": tuning, "held_out_files": {}}
    for fam in SECOND:
        for r in _load(gt, fam, "completion.jsonl"):
            if so.get(r["repo"]) == "held_out":
                prov["held_out_files"].setdefault("%s:%s" % (r["repo"], r["path"]), sorted(
                    set(prov["held_out_files"].get("%s:%s" % (r["repo"], r["path"]), [])) | {fam}))
    with open(os.path.join(gt, "ground-truth.provenance.json"), "w", encoding="utf-8") as f:
        json.dump(prov, f, indent=2, sort_keys=True)
    samples = completion.load_samples(SAMPLE_DIR)
    cx = validate.Corpus(dest)
    errs = [r["id"] for r in read_jsonl(os.path.join(gt, "facts.jsonl")) if r.get("status") == "accepted"
            and validate.validate_fact(cx, r, samples.get(r["repo"], {}))]
    errs += [r["id"] for r in read_jsonl(os.path.join(gt, "flows_accepted.jsonl")) if r.get("status") == "accepted"
             and validate.validate_flow(cx, r)]
    out["accepted_validation_failures"] = errs
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["collect", "packets", "agree", "finalize"])
    ap.add_argument("--gt-dir", required=True)
    ap.add_argument("--dest")
    a = ap.parse_args()
    if a.cmd == "collect":
        print(json.dumps(collect(a.gt_dir, a.dest), indent=2))
    elif a.cmd == "packets":
        print(json.dumps(packets(a.gt_dir), indent=2))
    elif a.cmd == "agree":
        print(json.dumps(run_agree(a.gt_dir), indent=2))
    else:
        try:
            print(json.dumps(finalize(a.gt_dir, a.dest), indent=2))
        except agree.Refused as e:
            raise SystemExit("finalize refused: %s" % e)


if __name__ == "__main__":
    main()
