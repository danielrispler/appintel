"""Freezes and the per-experiment held-out release gate (protocol sections 4.1 and 10).

  freeze.py gt      --gt-dir $SA_GT_DIR            writes ground-truth.manifest (commit; tag sa-gt-freeze)
  freeze.py arms    --exp e2|e1                    writes freeze/<exp>-freeze.json (commit; tag sa-<exp>-freeze)
  freeze.py release --exp e2|e1 --gt-dir $SA_GT_DIR --dest HELDOUT_DIR --inputs RUN_DIR [--e2-edges FILE]

The runner owns release; arm builders never run it and work in a tuning-only workspace without $SA_GT_DIR.
release refuses unless, for that experiment:
  1. its arms/<exp>/ and methods/<exp>/ directories exist and are non-empty;
  2. freeze/<exp>-freeze.json exists and is identical to the copy committed at tag sa-<exp>-freeze;
  3. the current frozen tree hashes to the recorded value;
  4. freeze/<exp>-r2.json records a passing R2 sign-off for that same tree hash;
  5. the scorer fixtures pass;
  6. ground-truth.manifest matches its copy at tag sa-gt-freeze and the files in $SA_GT_DIR;
  7. for E1: --e2-edges is given and its hash equals the one the runner pinned after E2's release
     ('freeze.py pin-e2-edges --file X_edges.jsonl', which refuses before any E2 release).
It then fetches the held-out repositories, copies only that experiment's inputs (E2: none; E1: the held-out
candidate list) and appends {exp, hashes, e2 edge hash} to freeze/release-log.jsonl.
"""
import argparse
import datetime
import json
import os
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, sha256_file, sha256_text, tree_manifest  # noqa: E402

SHARED = ["scorer", "kit", "corpus.json"]
EXPERIMENTS = {
    "e2": {"paths": ["arms/e2", "methods/e2", "config/e2.json"] + SHARED, "required": ["arms/e2", "methods/e2"],
           "inputs": [], "needs_e2_edges": False},
    "e1": {"paths": ["arms/e1", "methods/e1", "config/e1.json", "labelling/allocation.json"] + SHARED,
           "required": ["arms/e1", "methods/e1"], "inputs": ["candidates_held_out.jsonl"], "needs_e2_edges": True},
}


class Refused(Exception):
    pass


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
                    if not f.endswith(".pyc"):
                        out.append(os.path.relpath(os.path.join(dp, f), base).replace(os.sep, "/"))
    return sorted(out)


def gt_manifest_text(gt_dir):
    files = _files_under(gt_dir, sorted(os.listdir(gt_dir)))
    return "".join("%s  %s\n" % (sha256_file(os.path.join(gt_dir, f)), f) for f in files)


def code_tree_hash(root, exp):
    return tree_manifest(root, _files_under(root, EXPERIMENTS[exp]["paths"]))


def git_show(tag, relpath, root=ROOT):
    """Content of a file at a tag, or None. relpath is relative to prototypes/static-analysis."""
    repo_rel = "prototypes/static-analysis/" + relpath
    try:
        return subprocess.run(["git", "-C", root, "show", "%s:%s" % (tag, repo_rel)], capture_output=True,
                              text=True, check=True).stdout
    except (subprocess.CalledProcessError, FileNotFoundError):
        return None


def scorer_fixtures_pass(root=ROOT):
    suite = unittest.defaultTestLoader.discover(os.path.join(root, "scorer", "tests"), top_level_dir=root)
    res = unittest.TextTestRunner(verbosity=0).run(suite)
    return res.wasSuccessful() and res.testsRun > 0


def _read(path):
    if not os.path.isfile(path):
        return None
    with open(path, encoding="utf-8") as f:
        return f.read()


def check_release(exp, root, gt_dir, e2_edges=None, tag_reader=git_show, fixtures=scorer_fixtures_pass):
    """Raises Refused with the first failing condition; returns the record fields on success."""
    if exp not in EXPERIMENTS:
        raise Refused("unknown experiment %r" % exp)
    spec = EXPERIMENTS[exp]
    for d in spec["required"]:
        full = os.path.join(root, d)
        if not os.path.isdir(full) or not _files_under(root, [d]):
            raise Refused("required directory missing or empty: %s" % d)
    rec_rel = "freeze/%s-freeze.json" % exp
    rec_text = _read(os.path.join(root, rec_rel))
    if rec_text is None:
        raise Refused("no freeze record %s" % rec_rel)
    if tag_reader("sa-%s-freeze" % exp, rec_rel) != rec_text:
        raise Refused("freeze record is not the one committed at tag sa-%s-freeze" % exp)
    rec = json.loads(rec_text)
    now, _ = code_tree_hash(root, exp)
    if now != rec["tree_sha256"]:
        raise Refused("frozen code changed since the freeze")
    r2_text = _read(os.path.join(root, "freeze/%s-r2.json" % exp))
    r2 = json.loads(r2_text) if r2_text else None
    if not r2 or r2.get("verdict") != "pass" or r2.get("tree_sha256") != now or r2.get("exp") != exp:
        raise Refused("no passing R2 sign-off for this frozen tree")
    if not fixtures():
        raise Refused("scorer fixtures fail")
    man = _read(os.path.join(root, "ground-truth.manifest"))
    if man is None or tag_reader("sa-gt-freeze", "ground-truth.manifest") != man:
        raise Refused("ground-truth manifest missing or not the one committed at tag sa-gt-freeze")
    if man != gt_manifest_text(gt_dir):
        raise Refused("ground truth differs from its manifest")
    if spec["needs_e2_edges"]:
        if not e2_edges or not os.path.isfile(e2_edges):
            raise Refused("E1 needs the pinned E2 edge output (--e2-edges)")
        if sha256_file(e2_edges) != pinned_e2_edges(root):
            raise Refused("the E2 edge output does not match the hash pinned by the E2 run (pin-e2-edges)")
    return {"exp": exp, "code_tree_sha256": now, "gt_manifest_sha256": sha256_text(man),
            "r2_reviewer": r2.get("reviewer"),
            "e2_edges_sha256": sha256_file(e2_edges) if spec["needs_e2_edges"] else None}


def _log_path(root):
    return os.path.join(root, "freeze", "release-log.jsonl")


def _log(root):
    p = _log_path(root)
    if not os.path.isfile(p):
        return []
    with open(p, encoding="utf-8") as f:
        return [json.loads(x) for x in f if x.strip()]


def _append(root, rec):
    os.makedirs(os.path.dirname(_log_path(root)), exist_ok=True)
    with open(_log_path(root), "a", encoding="utf-8") as f:
        f.write(json.dumps(rec, sort_keys=True) + "\n")


def pinned_e2_edges(root):
    """Hash of the E2 edge output pinned after an E2 release, or None."""
    released, pinned = False, None
    for r in _log(root):
        if r.get("event") == "release" and r.get("exp") == "e2":
            released = True
        elif r.get("event") == "e2_edges_pinned" and released:
            pinned = r["e2_edges_sha256"]
    return pinned


def pin_e2_edges(root, path):
    """Run by the runner after E2's held-out run is scored: records the hash of arm X's edge output."""
    if not any(r.get("event") == "release" and r.get("exp") == "e2" for r in _log(root)):
        raise Refused("no E2 release in the log: E2 edges cannot be pinned before E2 ran")
    rec = {"event": "e2_edges_pinned", "exp": "e2", "e2_edges_sha256": sha256_file(path),
           "time": datetime.datetime.now(datetime.timezone.utc).isoformat()}
    _append(root, rec)
    return rec


def release(exp, root, gt_dir, dest, inputs, e2_edges=None, tag_reader=git_show,
            fixtures=scorer_fixtures_pass, fetch=None):
    rec = check_release(exp, root, gt_dir, e2_edges, tag_reader, fixtures)
    if fetch is None:
        import corpus
        fetch = corpus.fetch
    fetch("held_out", dest)
    os.makedirs(inputs, exist_ok=True)
    copied = {}
    for name in EXPERIMENTS[exp]["inputs"]:
        shutil.copyfile(os.path.join(gt_dir, name), os.path.join(inputs, name))
        copied[name] = sha256_file(os.path.join(inputs, name))
    rec.update(event="release", time=datetime.datetime.now(datetime.timezone.utc).isoformat(), inputs=copied)
    _append(root, rec)
    return rec


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    g = sub.add_parser("gt"); g.add_argument("--gt-dir", required=True)
    f = sub.add_parser("arms"); f.add_argument("--exp", required=True, choices=sorted(EXPERIMENTS))
    r = sub.add_parser("release")
    r.add_argument("--exp", required=True, choices=sorted(EXPERIMENTS))
    r.add_argument("--gt-dir", required=True); r.add_argument("--dest", required=True); r.add_argument("--inputs", required=True)
    r.add_argument("--e2-edges")
    pe = sub.add_parser("pin-e2-edges"); pe.add_argument("--file", required=True)
    a = ap.parse_args()
    if a.cmd == "pin-e2-edges":
        try:
            print("pinned:", json.dumps(pin_e2_edges(ROOT, a.file)))
        except Refused as e:
            raise SystemExit(str(e))
        return
    if a.cmd == "gt":
        with open(os.path.join(ROOT, "ground-truth.manifest"), "w", encoding="utf-8") as fh:
            fh.write(gt_manifest_text(a.gt_dir))
        print("wrote ground-truth.manifest; commit it and tag sa-gt-freeze")
    elif a.cmd == "arms":
        if not scorer_fixtures_pass():
            raise SystemExit("scorer fixtures fail: fix before freezing")
        digest, per = code_tree_hash(ROOT, a.exp)
        os.makedirs(os.path.join(ROOT, "freeze"), exist_ok=True)
        with open(os.path.join(ROOT, "freeze", "%s-freeze.json" % a.exp), "w", encoding="utf-8") as fh:
            json.dump({"exp": a.exp, "tree_sha256": digest, "files": per}, fh, indent=2, sort_keys=True)
        print("frozen %s %s; commit it, tag sa-%s-freeze, then record R2 in freeze/%s-r2.json" % (a.exp, digest, a.exp, a.exp))
    else:
        try:
            print("released:", json.dumps(release(a.exp, ROOT, a.gt_dir, a.dest, a.inputs, a.e2_edges)))
        except Refused as e:
            raise SystemExit("release refused: %s" % e)


if __name__ == "__main__":
    main()
