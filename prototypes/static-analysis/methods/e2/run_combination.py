"""Run the frozen X+C6 or TX combination over explicitly named checkouts on macOS."""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
SA = HERE.parents[1]
C6 = HERE / "c6"
ENV = {"PATH": "/usr/bin:/bin"}


def isolate(binary, runtime, code, inputs, output, args):
    params = dict(BIN=binary, RUNTIME=runtime, CODE=code, INPUT=inputs, OUTPUT=output)
    cmd = ["/usr/bin/sandbox-exec"]
    for key, value in params.items():
        cmd.extend(["-D", f"{key}={value}"])
    return cmd + ["-f", str(HERE / "isolate.sb"), str(binary), *map(str, args)]


def load_rows(path):
    with path.open() as stream:
        return [json.loads(s) for s in stream]


def check(root, x, node, lib):
    queries = [dict(unit=f["unit"], key=f["key"], field=field, **{"class": f["class"]})
               for f in load_rows(x / "pred.jsonl") for field, v in f["key"].items() if v == "unresolved"]
    parsed = [m["path"] for m in load_rows(x / "manifest.jsonl") if m["status"] == "parsed"]
    payload = json.dumps(dict(queries=queries, parsed=parsed)).encode()
    cmd = isolate(node, lib, C6, root, "/dev/null", [C6 / "host.cjs", root, lib])
    started = time.monotonic()
    # A seekable input avoids pipe deadlocks and lets us time the first response at the parent.
    with tempfile.TemporaryFile() as batch:
        batch.write(payload)
        batch.seek(0)
        with subprocess.Popen(cmd, env=ENV, cwd=C6, stdin=batch, stdout=subprocess.PIPE) as child:
            first = child.stdout.readline() if queries else b""
            cold = time.monotonic() - started if queries else None
            reply = child.stdout.read()
            if child.wait():
                raise RuntimeError("sandboxed checker failed")
            if queries and first != b"first\n":
                raise ValueError("missing checker first-answer marker")
    elapsed = time.monotonic() - started
    stats = json.loads(reply)
    values = stats.pop("values")
    return values, dict(stats, queries=len(queries), cold_first_seconds=cold, checker_seconds=elapsed)


def run(args, output, stage):
    config = json.loads((SA / "config/e2.json").read_text())
    python = Path(sys.executable).resolve(strict=True)
    # Framework Python on macOS ships a launcher and a separate interpreter.
    framework = Path(sys.base_prefix) / "Resources/Python.app/Contents/MacOS/Python"
    interpreter = framework.resolve() if framework.is_file() else python
    totals = {}
    started = time.monotonic()
    for repo in args.repos:
        root = args.corpus / repo
        work = stage / repo
        work.mkdir()
        dest = output / repo
        dest.mkdir()
        start = time.monotonic()
        # Both frozen native launchers apply their own per-checkout Seatbelt profile.
        subprocess.run([SA / "arms/e2/x/run.sh", args.corpus, work / "native", repo], check=True)
        (work / "native" / repo).rename(work / "X")
        if args.arm == "TX":
            subprocess.run([python, "-I", "-B", HERE / "run_t.py", args.corpus, work / "tree", "--repos", repo],
                           check=True)
            (work / "tree" / repo).rename(work / "T")
            payload = config["combinations"]["TX"]["per_class_source"]
            stats = {}
        else:
            lib = (args.ts6 / "node_modules/typescript/lib").resolve(strict=True)
            node = Path(shutil.which("node")).resolve(strict=True)
            payload, stats = check(root, work / "X", node, lib)
        cmd = isolate(interpreter, Path(sys.base_prefix).resolve(), HERE, work, dest,
                      ["-I", "-S", "-B", HERE / "merge.py", args.arm, work, dest])
        result = subprocess.run(cmd, cwd=HERE, env=ENV, input=json.dumps(payload).encode(),
                                stdout=subprocess.PIPE, check=True)
        totals[repo] = dict(stats, **json.loads(result.stdout), combination_seconds=time.monotonic() - start)
    for stream in ("pred", "manifest", "declarations"):
        name = stream + ".jsonl"
        with (output / name).open("wb") as pooled:
            for repo in args.repos:
                with (output / repo / name).open("rb") as part:
                    shutil.copyfileobj(part, pooled)
    (output / "run.json").write_text(json.dumps(dict(repos=totals, total_seconds=time.monotonic() - started),
                                                indent=2) + "\n")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("arm", choices=("TX", "X+C6"))
    ap.add_argument("corpus", type=Path)
    ap.add_argument("output", type=Path, help="new directory outside the corpus")
    ap.add_argument("repos", nargs="+")
    ap.add_argument("--ts6", type=Path, default=Path("/Users/danielrispler/work/appintel-e12-tools/ts6"))
    args = ap.parse_args()
    args.corpus = args.corpus.resolve(strict=True)
    output = args.output.resolve()
    if output.exists() or args.corpus in output.parents or output in args.corpus.parents:
        ap.error("expected a new output outside the corpus")
    if len(set(args.repos)) != len(args.repos):
        ap.error("duplicate checkout")
    for repo in args.repos:
        if Path(repo).name != repo or repo in ("", ".", ".."):
            ap.error("expected a checkout directory name")
        root = args.corpus / repo
        if not root.is_dir() or root.is_symlink():
            ap.error("missing or linked checkout")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        stage = Path(temp)
        result = stage / "merged-output"
        result.mkdir()
        work = stage / "components"
        work.mkdir()
        run(args, result, work)
        os.rename(result, output)


if __name__ == "__main__":
    main()
