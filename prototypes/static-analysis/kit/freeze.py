"""Freezes and the held-out release gate (protocol sections 4 and 10).

  freeze.py gt      --gt-dir $SA_GT_DIR                 writes ground-truth.manifest (commit it; tag sa-gt-freeze)
  freeze.py arms                                        writes freeze/arms-freeze.json (commit it; tag sa-arms-freeze)
  freeze.py release --gt-dir $SA_GT_DIR --dest HELDOUT_CORPUS_DIR --inputs RUN_INPUT_DIR

release refuses unless: the frozen code tree is unchanged, the scorer fixtures pass, and the ground
truth still matches its manifest. Only then does it fetch the held-out repositories, copy the held-out
candidate list to the run inputs, and append a record to freeze/release-log.jsonl.
"""
import argparse
import datetime
import json
import os
import shutil
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, sha256_file, sha256_text, tree_manifest  # noqa: E402
import corpus  # noqa: E402

FROZEN = ["arms", "methods", "scorer", "kit", "config", "labelling/allocation.json", "corpus.json"]
GT_MANIFEST = os.path.join(ROOT, "ground-truth.manifest")
ARMS_FREEZE = os.path.join(ROOT, "freeze", "arms-freeze.json")
RELEASE_LOG = os.path.join(ROOT, "freeze", "release-log.jsonl")


def _files_under(base, entries):
    out = []
    for e in entries:
        full = os.path.join(base, e)
        if os.path.isfile(full):
            out.append(e)
        elif os.path.isdir(full):
            for dp, dn, fn in os.walk(full):
                dn[:] = sorted(d for d in dn if d not in ("__pycache__", "target", "node_modules"))
                for f in fn:
                    if not f.endswith((".pyc",)):
                        out.append(os.path.relpath(os.path.join(dp, f), base).replace(os.sep, "/"))
    return sorted(out)


def gt_manifest_text(gt_dir):
    files = _files_under(gt_dir, sorted(os.listdir(gt_dir)))
    return "".join("%s  %s\n" % (sha256_file(os.path.join(gt_dir, f)), f) for f in files)


def code_tree_hash():
    files = _files_under(ROOT, FROZEN)
    digest, per = tree_manifest(ROOT, files)
    return digest, per


def scorer_fixtures_pass():
    suite = unittest.defaultTestLoader.discover(os.path.join(ROOT, "scorer", "tests"), top_level_dir=ROOT)
    res = unittest.TextTestRunner(verbosity=0).run(suite)
    return res.wasSuccessful() and res.testsRun > 0


def release(gt_dir, dest, inputs):
    if not os.path.isfile(ARMS_FREEZE):
        raise SystemExit("no arms freeze record: run 'freeze.py arms' and commit it first")
    with open(ARMS_FREEZE, encoding="utf-8") as f:
        frozen = json.load(f)
    now, _ = code_tree_hash()
    if now != frozen["tree_sha256"]:
        raise SystemExit("frozen code changed since the freeze (%s != %s)" % (now, frozen["tree_sha256"]))
    if not scorer_fixtures_pass():
        raise SystemExit("scorer fixtures fail: no held-out release")
    with open(GT_MANIFEST, encoding="utf-8") as f:
        if f.read() != gt_manifest_text(gt_dir):
            raise SystemExit("ground truth differs from its committed manifest")
    corpus.fetch("held_out", dest)
    os.makedirs(inputs, exist_ok=True)
    src = os.path.join(gt_dir, "candidates_held_out.jsonl")
    shutil.copyfile(src, os.path.join(inputs, "candidates_held_out.jsonl"))
    rec = {"time": datetime.datetime.now(datetime.timezone.utc).isoformat(), "code_tree_sha256": now,
           "gt_manifest_sha256": sha256_text(gt_manifest_text(gt_dir)), "candidates_sha256": sha256_file(src)}
    os.makedirs(os.path.dirname(RELEASE_LOG), exist_ok=True)
    with open(RELEASE_LOG, "a", encoding="utf-8") as f:
        f.write(json.dumps(rec, sort_keys=True) + "\n")
    print("released:", json.dumps(rec))


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    g = sub.add_parser("gt"); g.add_argument("--gt-dir", required=True)
    sub.add_parser("arms")
    r = sub.add_parser("release")
    r.add_argument("--gt-dir", required=True); r.add_argument("--dest", required=True); r.add_argument("--inputs", required=True)
    a = ap.parse_args()
    if a.cmd == "gt":
        with open(GT_MANIFEST, "w", encoding="utf-8") as f:
            f.write(gt_manifest_text(a.gt_dir))
        print("wrote", GT_MANIFEST)
    elif a.cmd == "arms":
        if not scorer_fixtures_pass():
            raise SystemExit("scorer fixtures fail: fix before freezing")
        digest, per = code_tree_hash()
        os.makedirs(os.path.dirname(ARMS_FREEZE), exist_ok=True)
        with open(ARMS_FREEZE, "w", encoding="utf-8") as f:
            json.dump({"tree_sha256": digest, "files": per}, f, indent=2, sort_keys=True)
        print("frozen", digest)
    else:
        release(a.gt_dir, a.dest, a.inputs)


if __name__ == "__main__":
    main()
