"""Run T on the selected corpus checkouts, with a read-only Seatbelt view and no network."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from contextlib import ExitStack

ARM = Path(__file__).resolve().parents[2] / "arms/e2/t"
sys.path.insert(0, str(ARM.parents[2] / "kit"))
from corpus import in_scope, lock  # noqa: E402


def run_checkout(root, out, repo):
    out = out.resolve()
    if out == root or root in out.parents or out in root.parents:
        raise ValueError("output and checkout must be disjoint")
    lk = lock()
    cfg = next((r for r in lk["repos"] if r["name"] == repo), {})
    paths = {}
    metadata = []
    inventory = []
    for directory, dirs, files in os.walk(root, followlinks=False):
        if "node_modules" in dirs:
            raise ValueError(f"{repo} contains node_modules")
        dirs[:] = sorted(d for d in dirs if d != ".git" and not (Path(directory) / d).is_symlink())
        for name in files:
            path = Path(directory) / name
            if path.is_symlink() or not path.is_file():
                continue
            rel = path.relative_to(root).as_posix()
            inventory.append(rel)
            if name.endswith(tuple(lk["code_extensions"])):
                paths[rel] = in_scope(rel, cfg, lk) and "pages" not in Path(rel).parts[:-1]
            elif name == "package.json" or name.endswith(".prisma") or name == "pnpm-workspace.yaml":
                metadata.append(rel)
    binary = (ARM / "target/release/e2-tree-sitter").resolve(strict=True)
    out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out) as stage:
        # Only stdout crosses the Seatbelt boundary. The arm cannot open output files.
        with open(Path(stage) / "stream", "wb") as stream:
            subprocess.run(["/usr/bin/sandbox-exec", "-D", f"ROOT={root}", "-D", f"BIN={binary}",
                            "-f", str(ARM / "read-only.sb"), str(binary), str(root), repo],
                           cwd=root, env={"PATH": "/usr/bin:/bin"}, check=True, stdout=stream,
                           input=json.dumps([paths, sorted(metadata), sorted(inventory)]).encode())
        with ExitStack() as stack:
            outputs = {k: stack.enter_context(open(Path(stage) / (k + ".jsonl"), "wb"))
                       for k in ("pred", "manifest", "declarations")}
            for line in stack.enter_context(open(Path(stage) / "stream", "rb")):
                kind, row = line.split(b"\t", 1)
                outputs[kind.decode()].write(row)
        for key in outputs:
            os.replace(Path(stage) / (key + ".jsonl"), out / (key + ".jsonl"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--repos", nargs="+", required=True, help="checkout directory names")
    args = parser.parse_args()
    root = args.corpus.resolve(strict=True)
    out = args.output.resolve()
    if root == out or root in out.parents or out in root.parents:
        parser.error("output and corpus must be disjoint")
    for name in args.repos:
        if name in ("", ".", "..") or Path(name).name != name:
            parser.error("expected a checkout directory name")
        checkout = root / name
        if checkout.is_symlink() or not checkout.is_dir():
            parser.error(f"missing or linked checkout {name}")
        run_checkout(checkout, out / name, name)


if __name__ == "__main__":
    main()
