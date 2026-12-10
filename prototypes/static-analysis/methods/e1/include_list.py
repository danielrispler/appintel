"""Emit one component's explicitly included absolute source paths as a JSON array."""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "kit"))
import corpus


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("corpus", type=Path)
    ap.add_argument("repo")
    ap.add_argument("--component")
    args = ap.parse_args()
    lock = corpus.lock()
    cfg = corpus.repo_cfg(args.repo, lock)
    root = (args.corpus / cfg["name"]).resolve(strict=True)
    if args.component and args.component not in cfg["components"]:
        ap.error("unknown component")
    print(json.dumps([str(root / rel) for rel in corpus.scope_files(root, cfg, lock)
                      if not args.component or corpus.component_of(rel, cfg) == args.component]))


if __name__ == "__main__":
    main()
