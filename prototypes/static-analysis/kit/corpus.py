"""Corpus lock, scope and safe fetching (protocol sections 3 and 4).

Usage:
  python3 -I kit/corpus.py fetch --split tuning --dest DIR [--pin]
  python3 -I kit/corpus.py fetch --split held_out --dest DIR      (release.py calls this after the freeze)
  python3 -I kit/corpus.py scope --name skateshop --dest DIR      (prints in-scope files)

The corpus is data: nothing here executes, builds or installs anything from it.
"""
import argparse
import io
import json
import os
import re
import sys
import tarfile
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import ROOT, load_json, tree_manifest  # noqa: E402

LOCK = os.path.join(ROOT, "corpus.json")


def lock():
    return load_json(LOCK)


def repo_cfg(name, lk=None):
    lk = lk or lock()
    for r in lk["repos"]:
        if r["name"] == name:
            return r
    raise KeyError(name)


def in_scope(rel, cfg, lk):
    if not rel.endswith(tuple(lk["code_extensions"])):
        return False
    for pat in lk["global_exclude"] + cfg.get("exclude", []):
        if re.search(pat, rel):
            return False
    return True


def scope_files(repo_root, cfg, lk=None):
    lk = lk or lock()
    out = []
    for dp, dn, fn in os.walk(repo_root):
        dn[:] = sorted(d for d in dn if d != "node_modules")
        for f in fn:
            full = os.path.join(dp, f)
            if os.path.islink(full):
                continue
            rel = os.path.relpath(full, repo_root).replace(os.sep, "/")
            if in_scope(rel, cfg, lk):
                out.append(rel)
    return sorted(out)


def component_of(rel, cfg):
    for comp, pat in cfg.get("components", {}).items():
        if re.search(pat, rel):
            return comp
    return None


def _safe_extract(data, dest):
    """Extract a GitHub tarball, stripping the top directory; refuse links and escaping paths."""
    os.makedirs(dest, exist_ok=True)
    dest_real = os.path.realpath(dest)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tf:
        for m in tf.getmembers():
            parts = m.name.split("/", 1)
            if len(parts) < 2 or not parts[1]:
                continue
            rel = parts[1]
            if m.issym() or m.islnk() or m.isdev():
                continue  # links are not followed or recreated
            target = os.path.realpath(os.path.join(dest, rel))
            if not target.startswith(dest_real + os.sep):
                raise RuntimeError("path escapes destination: %s" % m.name)
            if m.isdir():
                os.makedirs(target, exist_ok=True)
            elif m.isfile():
                os.makedirs(os.path.dirname(target), exist_ok=True)
                with tf.extractfile(m) as src, open(target, "wb") as out:
                    out.write(src.read())


def fetch(split, dest, pin=False):
    lk = lock()
    changed = False
    for cfg in lk["repos"]:
        if cfg["split"] != split:
            continue
        root = os.path.join(dest, cfg["name"])
        if not os.path.isdir(root):
            url = "https://codeload.github.com/%s/tar.gz/%s" % (cfg["repo"], cfg["commit"])
            with urllib.request.urlopen(url, timeout=300) as resp:
                _safe_extract(resp.read(), root)
        files = scope_files(root, cfg, lk)
        digest, _ = tree_manifest(root, files)
        print("%-10s %s files=%d content_sha256=%s" % (cfg["name"], cfg["commit"][:12], len(files), digest))
        if pin:
            if cfg.get("content_sha256") not in (None, digest):
                raise SystemExit("refusing to re-pin %s: lock has a different hash" % cfg["name"])
            cfg["content_sha256"] = digest
            changed = True
        elif cfg.get("content_sha256") and cfg["content_sha256"] != digest:
            raise SystemExit("content hash mismatch for %s" % cfg["name"])
    if changed:
        with open(LOCK, "w", encoding="utf-8") as f:
            json.dump(lk, f, indent=2)
            f.write("\n")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    f = sub.add_parser("fetch")
    f.add_argument("--split", required=True, choices=["tuning", "held_out", "tuning_secondary"])
    f.add_argument("--dest", required=True)
    f.add_argument("--pin", action="store_true")
    s = sub.add_parser("scope")
    s.add_argument("--name", required=True)
    s.add_argument("--dest", required=True)
    a = ap.parse_args()
    if a.cmd == "fetch":
        fetch(a.split, a.dest, a.pin)
    else:
        for p in scope_files(os.path.join(a.dest, a.name), repo_cfg(a.name)):
            print(p)


if __name__ == "__main__":
    main()
