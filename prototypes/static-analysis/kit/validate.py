"""Deterministic validation of every label against the pinned corpus (protocol section 4, step 3).

  python3 -I kit/validate.py --dest CORPUS_DIR --sample-dir labelling/sample LABELS.jsonl [...]

Exit status 1 if any label fails. Never uses an arm.
"""
import argparse
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_json, read_jsonl, read_source, sha256_text, span_text, span_valid  # noqa: E402
import corpus  # noqa: E402
import schema  # noqa: E402


class Corpus:
    def __init__(self, dest):
        self.dest, self.lk, self._text = dest, corpus.lock(), {}

    def text(self, repo, path):
        k = (repo, path)
        if k not in self._text:
            full = os.path.join(self.dest, repo, path)
            try:
                self._text[k] = read_source(os.path.join(self.dest, repo), path) if os.path.isfile(full) else None
            except UnicodeDecodeError:   # a binary file (an image) is not source: treated as absent
                self._text[k] = None
        return self._text[k]

    def in_scope(self, repo, path):
        return corpus.in_scope(path, corpus.repo_cfg(repo, self.lk), self.lk)


def check_span(cx, repo, s, want_sha=None, want_text=None):
    t = cx.text(repo, s["path"])
    if t is None:
        return ["file not found: %s" % s["path"]]
    if not span_valid(s):
        return ["invalid span %s" % s]
    st = span_text(t, s)
    if st is None:
        return ["span outside file %s" % s]
    errs = []
    if want_sha is not None and sha256_text(st) != want_sha:
        errs.append("text hash mismatch at %s:%d" % (s["path"], s["sl"]))
    if want_text is not None and st != want_text:
        errs.append("span text %r != %r" % (st, want_text))
    return errs


def _word_in(word, text):
    return text is not None and re.search(r"(?<![\w$])%s(?![\w$])" % re.escape(word), text) is not None


def validate_fact(cx, f, sample):
    errs = schema.check_fact(f)
    if errs:
        return errs
    repo, u = f["repo"], f["unit"]
    errs += check_span(cx, repo, u, f["unit_text_sha256"])
    if errs:
        return errs
    entry = sample.get(u["path"])
    roster_only = (f.get("attrs") or {}).get("roster_only") is True
    if roster_only:
        # an E1 pair's client call outside the sample: allowed only as an outbound call with a route target
        if entry is not None:
            errs.append("roster_only is only for units outside the sample")
        if not cx.in_scope(repo, u["path"]):
            errs.append("roster_only unit outside the labelling scope")
        if f["class"] != "outbound_call" or not isinstance(f["attrs"].get("target_route"), dict):
            errs.append("roster_only must be an outbound_call with an internal target_route")
    elif entry is None:
        errs.append("unit file not in the sample: %s" % u["path"])
    elif f["class"] in schema.EDGE_CLASSES and not entry["edges_and_imports"]:
        errs.append("%s labelled outside the edge subset" % f["class"])
    unit = span_text(cx.text(repo, u["path"]), u)
    k = f["key"]
    if f["class"] == "server_action" and unit != k["name"]:
        errs.append("server_action unit must be the exported name")
    if f["class"] == "route_handler" and k["framework"] == "next_app" and unit != k["method"]:
        errs.append("next_app route unit must be the method name")
    if f["class"] == "env_key" and k["name"] != schema.UNRESOLVED and k["name"] not in unit:
        errs.append("env key name not in unit text")
    if f["class"] in schema.EDGE_CLASSES and k["target"].startswith("repo:"):
        path, _, name = k["target"][5:].partition("#")
        tt = cx.text(repo, path)
        if tt is None:
            errs.append("target file not found: %s" % path)
        elif name and name != "default" and not _word_in(name.split(".")[-1], tt):
            errs.append("target symbol %r not found in %s" % (name, path))
    tr = (f.get("attrs") or {}).get("target_route")
    if isinstance(tr, dict):
        errs += check_span(cx, repo, tr)
    return errs


def validate_flow(cx, fl):
    errs = schema.check_flow(fl)
    if errs:
        return errs
    repo = fl["repo"]
    for end in ("source", "sink"):
        e = fl[end]
        errs += check_span(cx, repo, e["span"], e["text_sha256"])
        if e.get("expr") is not None:
            errs += check_span(cx, repo, e["span"], want_text=e["expr"])
        if not cx.in_scope(repo, e["span"]["path"]):
            errs.append("%s outside the labelling scope" % end)
    if not errs and fl["source"]["span"] == fl["sink"]["span"]:
        errs.append("source and sink are the same span")
    for name in ("forbidden_spans", "required_crossings", "reason_spans", "hops"):
        for s in fl.get(name, []):
            errs += check_span(cx, repo, s)
    if fl.get("pair"):
        errs += check_span(cx, repo, fl["pair"]["client_call"]) + check_span(cx, repo, fl["pair"]["route"])
    cf = fl["source"]["span"]["path"] != fl["sink"]["span"]["path"]
    if fl["cross_file"] != cf:
        errs.append("cross_file flag disagrees with the endpoint paths")
    if fl["intra_function"] and cf:
        errs.append("intra_function flow cannot be cross-file")
    return errs


def run(dest, sample_dir, files):
    cx = Corpus(dest)
    samples = {}
    if sample_dir and os.path.isdir(sample_dir):
        for fn in os.listdir(sample_dir):
            if fn.endswith(".json"):
                s = load_json(os.path.join(sample_dir, fn))
                samples[s["repo"]] = {r["path"]: r for r in s["files"]}
    bad = 0
    report = []
    for path in files:
        for row in read_jsonl(path):
            if row.get("kind") == "fact":
                errs = validate_fact(cx, row, samples.get(row.get("repo"), {}))
            else:
                errs = validate_flow(cx, row)
            if errs:
                bad += 1
            report.append({"id": row.get("id"), "file": path, "errors": errs})
    return bad, report


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", required=True)
    ap.add_argument("--sample-dir", default=None)
    ap.add_argument("labels", nargs="+")
    a = ap.parse_args()
    bad, report = run(a.dest, a.sample_dir, a.labels)
    for r in report:
        if r["errors"]:
            print("FAIL %s (%s): %s" % (r["id"], r["file"], "; ".join(r["errors"])))
    print("%d labels, %d failing" % (len(report), bad))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
