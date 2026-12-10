"""Assemble the ground truth from the families' labelling output (protocol section 4.3), run by the runner.

  gtbuild.py collect  --gt-dir $SA_GT_DIR --dest CORPUS      per family: facts, completion, flows; validation
  gtbuild.py packets  --gt-dir $SA_GT_DIR                    blind packets of each family's flows for the other
  gtbuild.py agree    --gt-dir $SA_GT_DIR                    agreement batches: facts, flows in both directions
  gtbuild.py finalize --gt-dir $SA_GT_DIR --dest CORPUS      after adjudication: accepted facts and flows, completion

Layout under $SA_GT_DIR: labelling/ (raw, per family), work/ (collected, batches), adjudication/decisions.jsonl,
and at the root the frozen artefacts: facts.jsonl, completion.jsonl, flows_accepted.jsonl (then draw writes
flows_<split>.jsonl and candidates_<split>.jsonl).
A label that fails validation is sent to adjudication (never silently dropped).
"""
import argparse
import glob
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, read_jsonl, write_jsonl  # noqa: E402
import agree  # noqa: E402
import completion  # noqa: E402
import validate  # noqa: E402

FAMILIES = ("codex", "agy")
SAMPLE_DIR = os.path.join(ROOT, "labelling", "sample")


def _rows(pattern):
    return [r for p in sorted(glob.glob(pattern)) for r in read_jsonl(p)]


def collect(gt, dest):
    samples = completion.load_samples(SAMPLE_DIR)
    cx = validate.Corpus(dest)
    work = os.path.join(gt, "work")
    report = {}
    for fam in FAMILIES:
        facts = _rows(os.path.join(gt, "labelling", "timed-batch", fam, "*.labels.jsonl")) + \
            _rows(os.path.join(gt, "labelling", "facts", fam, "*", "*.labels.jsonl"))
        comp = _rows(os.path.join(gt, "labelling", "timed-batch", fam, "*.completion.jsonl")) + \
            _rows(os.path.join(gt, "labelling", "facts", fam, "*", "*.completion.jsonl"))
        roster = [r for r in _rows(os.path.join(gt, "labelling", "flows", fam, "*.roster.jsonl"))
                  if r["unit"]["path"] not in samples.get(r["repo"], {})]  # sampled files are labelled anyway
        flows = _rows(os.path.join(gt, "labelling", "flows", fam, "*.flows.jsonl"))
        bad = []
        for f in facts + roster:
            errs = validate.validate_fact(cx, f, samples.get(f["repo"], {}))
            if errs:
                f["validation_errors"] = errs
                bad.append(f["id"])
        for fl in flows:
            errs = validate.validate_flow(cx, fl)
            if errs:
                fl["validation_errors"] = errs
                bad.append(fl["id"])
        cerrs = completion.check(samples, comp, facts)
        write_jsonl(os.path.join(work, fam, "facts.jsonl"), facts + roster)
        write_jsonl(os.path.join(work, fam, "completion.jsonl"), comp)
        write_jsonl(os.path.join(work, fam, "flows.jsonl"), flows)
        report[fam] = {"facts": len(facts), "roster_facts": len(roster), "flows": len(flows),
                       "validation_failures": len(bad), "completion_problems": cerrs[:20], "completion_problem_count": len(cerrs),
                       "complete_rows": sum(r["status"] == "complete" for r in comp), "rows": len(comp)}
    return report


def packets(gt):
    for fam, other in (("codex", "agy"), ("agy", "codex")):
        flows = read_jsonl(os.path.join(gt, "work", fam, "flows.jsonl"))
        write_jsonl(os.path.join(gt, "work", "packets_%s_for_%s.jsonl" % (fam, other)), agree.packets(flows))


def _split_valid(rows):
    ok = [r for r in rows if not r.get("validation_errors")]
    bad = [dict(r, disagreement="validation_failed") for r in rows if r.get("validation_errors")]
    return ok, bad


def _batch(out, ag, adj):
    write_jsonl(os.path.join(out, "agreed.jsonl"), ag)
    write_jsonl(os.path.join(out, "to_adjudicate.jsonl"), adj)
    write_jsonl(os.path.join(out, "audit_roster.jsonl"), agree.audit_roster(ag))
    return {"agreed": len(ag), "to_adjudicate": len(adj), "roster": len(agree.audit_roster(ag))}


def run_agree(gt):
    work = os.path.join(gt, "work")
    fa, fa_bad = _split_valid(read_jsonl(os.path.join(work, "codex", "facts.jsonl")))
    fb, fb_bad = _split_valid(read_jsonl(os.path.join(work, "agy", "facts.jsonl")))
    ag, adj = agree.facts(fa, fb)
    rep = {"facts": _batch(os.path.join(work, "batch-facts"), ag, adj + fa_bad + fb_bad)}
    res = {}
    for fam, other in (("codex", "agy"), ("agy", "codex")):
        props, bad = _split_valid(read_jsonl(os.path.join(work, fam, "flows.jsonl")))
        verdicts = _rows(os.path.join(gt, "labelling", "crosscheck", other, "*.verdicts.jsonl"))
        ag, adj = agree.flows(props, verdicts)
        res[fam] = (ag, adj + bad)
    # the same flow proposed by both families (overlapping endpoints, same half): the adjudicator keeps one
    dup = duplicate_ids(res["codex"][0] + res["codex"][1], res["agy"][0] + res["agy"][1])
    for fam, other in (("codex", "agy"), ("agy", "codex")):
        ag, adj = res[fam]
        moved = [dict(r, disagreement="duplicate_across_families", duplicate_of=dup[r["id"]]) for r in ag if r["id"] in dup]
        ag = [r for r in ag if r["id"] not in dup]
        adj = [dict(r, duplicate_of=dup[r["id"]]) if r["id"] in dup else r for r in adj] + moved
        rep["flows_%s_checked_by_%s" % (fam, other)] = _batch(os.path.join(work, "batch-flows-%s" % fam), ag, adj)
    rep["cross_family_duplicates"] = len(dup) // 2
    return rep


def duplicate_ids(a_rows, b_rows):
    from common import spans_overlap
    out = {}
    for a in a_rows:
        for b in b_rows:
            if a["repo"] == b["repo"] and a.get("half") == b.get("half") \
                    and spans_overlap(a["source"]["span"], b["source"]["span"]) \
                    and spans_overlap(a["sink"]["span"], b["sink"]["span"]):
                out.setdefault(a["id"], b["id"])
                out.setdefault(b["id"], a["id"])
    return out


def finalize(gt, dest):
    work = os.path.join(gt, "work")
    decisions = read_jsonl(os.path.join(gt, "adjudication", "decisions.jsonl"))
    out = {}
    for name, target in (("batch-facts", "facts.jsonl"), ("batch-flows", "flows_accepted.jsonl")):
        dirs = sorted(glob.glob(os.path.join(work, name + "*")))
        batches = [{"agreed": read_jsonl(os.path.join(d, "agreed.jsonl")),
                    "adjudicate": read_jsonl(os.path.join(d, "to_adjudicate.jsonl")),
                    "roster": read_jsonl(os.path.join(d, "audit_roster.jsonl"))} for d in dirs]
        acc, unres = agree.finalize_batches(batches, decisions)
        rows = [{k: v for k, v in r.items() if k not in ("validation_errors", "cross_check", "partner_id")}
                for r in acc + unres]
        write_jsonl(os.path.join(gt, target), rows)
        out[target] = {"accepted": len(acc), "unresolved": len(unres)}
    fams = [r for fam in FAMILIES for r in read_jsonl(os.path.join(work, fam, "completion.jsonl"))]
    merged = completion.merge(fams)
    write_jsonl(os.path.join(gt, "completion.jsonl"), merged)
    out["completion"] = {"complete": sum(r["status"] == "complete" for r in merged), "rows": len(merged)}
    # accepted labels must still validate (adjudicator edits included)
    samples = completion.load_samples(SAMPLE_DIR)
    cx = validate.Corpus(dest)
    errs = [r["id"] for r in read_jsonl(os.path.join(gt, "facts.jsonl")) if r.get("status") == "accepted"
            and validate.validate_fact(cx, r, samples.get(r["repo"], {}))]
    errs += [r["id"] for r in read_jsonl(os.path.join(gt, "flows_accepted.jsonl")) if r.get("status") == "accepted"
             and validate.validate_flow(cx, r)]
    out["accepted_validation_failures"] = errs
    return out


def main():
    import json
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["collect", "packets", "agree", "finalize"])
    ap.add_argument("--gt-dir", required=True)
    ap.add_argument("--dest")
    a = ap.parse_args()
    if a.cmd == "collect":
        print(json.dumps(collect(a.gt_dir, a.dest), indent=2))
    elif a.cmd == "packets":
        packets(a.gt_dir)
    elif a.cmd == "agree":
        print(json.dumps(run_agree(a.gt_dir), indent=2))
    else:
        try:
            print(json.dumps(finalize(a.gt_dir, a.dest), indent=2))
        except agree.Refused as e:
            raise SystemExit("finalize refused: %s" % e)


if __name__ == "__main__":
    main()
