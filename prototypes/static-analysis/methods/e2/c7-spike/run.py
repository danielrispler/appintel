"""Replay the positional fixture, one sandboxed checker process tree at a time."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

HERE = Path(__file__).resolve().parent
KIT = HERE.parents[2]
HOSTS = ["native7", "node7", "node6"]


def source(path):
    return path.read_bytes().decode("utf-8")


def fixture(root):
    calls, units = [], []
    for file, line, needle, *binding in json.loads((HERE / "codu.json").read_text()):
        path = root / file
        lines = source(path).split("\n")
        row = lines[line - 1]
        token = '"' + needle + '"' if binding else needle + '('
        if row.count(token) != 1:
            raise ValueError(f"fixture no longer unique at {file}:{line}")
        idx = row.index(token)
        prefix = "".join(s + "\n" for s in lines[:line - 1])

        def offset(column):
            return len((prefix + row[:column]).encode("utf-16-le")) // 2

        query = dict(file=str(path), position=offset(idx + 1))
        unit = needle
        if binding:
            unit, style = binding
            # The selected imports each have a single, simple binding before 'from'.
            pre = row.split(" from ")[0]
            idx = re.search(r"\b" + re.escape(unit) + r"\b", pre).start()
            query.update(style=style, binding=offset(idx + min(1, len(unit)-1)))
        calls.append(query)
        units.append(dict(path=file, sl=line, el=line, sc=idx+1, ec=idx+len(unit)+1))
    return calls, units


def measure(host, root, queries):
    arch = {"arm64": "arm64", "x86_64": "x64"}[platform.machine()]
    tsc = HERE / f"node_modules/@typescript/typescript-darwin-{arch}/lib/tsc"
    if host == "native7":
        exe = HERE / "target/native"
        child, runtime = tsc, HERE
        args = [exe, child, root]
    else:
        exe = Path(shutil.which("node")).resolve()
        child, runtime = (tsc if host == "node7" else exe), exe.parent.parent
        args = [exe, HERE / "node.mjs", host, root]
    profile = dict(PROJECT=root, SPIKE=HERE, HOST=exe, CHILD=child, RUNTIME=runtime)
    ancestors = sorted(set(root.parents) | set(HERE.parents) | set(runtime.parents))
    metadata = " ".join("(literal " + json.dumps(str(p)) + ")" for p in ancestors)
    policy = (HERE / "probe.sb").read_text() + f"\n(allow file-read-metadata {metadata})"
    cmd = ["/usr/bin/sandbox-exec", *(f"-D{k}={v}" for k, v in profile.items()),
           "-p", policy, *args, json.dumps(queries)]
    # Capture the direct child's group, including the compiler it spawns.
    peak = [0]
    stop = threading.Event()

    def sample_once():
        ps = subprocess.check_output(["/bin/ps", "-axo", "pgid=,rss="], text=True)
        return sum(int(kib) for group, kib in (r.split() for r in ps.splitlines())
                   if int(group) == proc.pid)

    def sample():
        tick = time.monotonic()
        while not stop.is_set():
            peak[0] = max(peak[0], sample_once())
            tick += 0.1
            stop.wait(max(0, tick - time.monotonic()))

    started = time.monotonic()
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                            start_new_session=True, cwd=HERE, env={"PATH": "/usr/bin:/bin"})
    thread = threading.Thread(target=sample)
    thread.start()
    try:
        def read():
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"{host} ended before sending a response ({proc.wait()})")
            return json.loads(line)
        load = read()
        answers, query_ms = [], []
        for i in range(len(queries)):
            row = read()
            if i == 0:
                cold = (time.monotonic() - started) * 1000
            answers.append(row["answer"])
            query_ms.append(row["ms"])
        extra = read()
        endpoint_rss = sample_once()
        proc.stdin.close()
        if proc.wait() != 0:
            raise RuntimeError(host + " failed")
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
        stop.set()
        thread.join()
    return answers, extra, dict(host=host, cold_ms=cold, load_ms=load["load_ms"],
                               batch10_ms=sum(query_ms[:10]), query_ms=query_ms,
                               peak_group_rss_kib=max(peak[0], endpoint_rss))


def normalize(root, decl):
    if not decl:
        return None
    path = Path(decl["file"])
    text = source(path).encode("utf-16-le")
    start, end = decl["start"], decl["end"]
    if not 0 <= start < end <= len(text)//2:
        raise ValueError("invalid declaration offsets")
    prefix = text[:start*2].decode("utf-16-le")
    body = text[start*2:end*2].decode("utf-16-le")
    trivia = re.match(r"(?:\s+|//[^\n]*(?:\n|$)|/\*[\s\S]*?\*/)*", body).end()
    def point(s):
        return s.count("\n")+1, len(s.rsplit("\n", 1)[-1])+1
    sl, sc = point(prefix + body[:trivia])
    el, ec = point(prefix + body)
    return dict(path=str(path.relative_to(root)), sl=sl, sc=sc, el=el, ec=ec,
                name=decl["name"], text_sha256=hashlib.sha256(body[trivia:].encode()).hexdigest())


def materialize(root, queries, units, answers, extra):
    facts, evidence = [], []
    for q, unit, answer, binding in zip(queries, units, answers, extra["bindings"]):
        target = "unresolved"
        if "module" in answer:
            cls = "import_resolution"
            module = str(Path(answer["module"]).relative_to(root)) if answer["module"] else None
            observation = dict(module=module)
            if module and q["style"] == "namespace":
                target = "repo:" + module
            elif module and binding:
                path = Path(binding["file"]).relative_to(root)
                name = "default" if q["style"] == "default" else binding["name"]
                target = f"repo:{path}#{name}"
        else:
            cls = "call_edge"
            decl = normalize(root, answer["declaration"])
            observation = dict(declaration=decl)
            if decl:
                target = f"repo:{decl['path']}#{decl['name']}"
        attrs = {}
        if cls == "call_edge":
            attrs["edge_scope"] = ("unresolved" if not decl else
                                   "same_file" if decl["path"] == unit["path"] else "cross_file")
        unit_line = source(root / unit["path"]).split("\n")[unit["sl"]-1]
        unit_text = unit_line[unit["sc"]-1:unit["ec"]-1]
        facts.append(dict(repo=root.name, unit=unit, **{"class":cls}, key=dict(target=target),
                          unit_text_sha256=hashlib.sha256(unit_text.encode()).hexdigest(), attrs=attrs))
        evidence.append(dict(unit=unit, **observation))
    return facts, evidence


def write_jsonl(path, rows):
    path.write_text("".join(json.dumps(r, sort_keys=True) + "\n" for r in rows))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("corpus", type=Path, help="tuning corpus directory containing codu")
    ap.add_argument("gt", type=Path, help="tuning ground truth directory")
    ap.add_argument("out", type=Path, nargs="?", default=KIT, help="root for raw/ and results/")
    args = ap.parse_args()
    root = (args.corpus / "codu").resolve()
    if any(p.is_symlink() or p.name == "node_modules" for p in root.rglob("*")):
        raise ValueError("probe requires an uninstalled, link-free project")
    raw = args.out / "raw/c7-spike" / root.name
    raw.mkdir(parents=True, exist_ok=True)
    score_path = args.out / "results/c7-spike-codu.json"
    score_path.parent.mkdir(parents=True, exist_ok=True)
    queries, units = fixture(root)
    times, baseline = [], None
    for repeat in range(3):
        for host in HOSTS[repeat:] + HOSTS[:repeat]:
            answers, extra, timing = measure(host, root, queries)
            times.append(dict(repeat=repeat+1, **timing))
            facts, evidence = materialize(root, queries, units, answers, extra)
            parsed = sorted(str(Path(p).relative_to(root)) for p in extra["files"]
                            if Path(p).is_relative_to(root))
            if baseline is None:
                baseline = facts, evidence
                write_jsonl(raw / "facts.jsonl", facts)
                write_jsonl(raw / "answers.jsonl", evidence)
                errors = {d["FileName"] for d in extra["syntaxErrors"] or []}
                write_jsonl(raw / "manifest.jsonl",
                            [dict(repo=root.name, path=p, status=(
                                "parse_error" if str(root / p) in errors else "parsed")) for p in parsed])
            elif baseline != (facts, evidence):
                raise ValueError(f"{host}: answers differ from native7: {evidence}")
    (raw / "timings.json").write_text(json.dumps(times, indent=2) + "\n")
    subprocess.run([sys.executable, "-I", "-B", KIT / "scorer/e2.py",
                    "--repos", root.name, "--sample-dir", KIT / "labelling/sample",
                    "--pred", raw / "facts.jsonl", "--manifest", raw / "manifest.jsonl",
                    "--gold", args.gt / "facts.jsonl", "--completion", args.gt / "completion.jsonl",
                    "--out", score_path], check=True)
    for cls, row in json.loads((score_path).read_text())["classes"].items():
        print(cls, *(row[k] for k in ("precision", "recall", "matched", "pred", "gold", "pred_unresolved")))


if __name__ == "__main__":
    main()
