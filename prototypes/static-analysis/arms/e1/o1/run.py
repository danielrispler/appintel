"""Seatbelt worker. Use run.sh to launch."""
import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
SA = HERE.parents[2]
sys.path[:0] = [str(HERE), str(SA / "kit")]
from common import point_in_span, read_jsonl, span_text, span_valid, write_jsonl
from corpus import lock, repo_cfg, scope_files
from rules import DEPTH, rules


def steps(nodes):
    for n in nodes:
        if n["kind"] == "source_in_call":
            # The source executes inside the callee, before its result returns to the caller.
            yield from steps(n["children"])
            yield n
        else:
            yield n
            yield from steps(n["children"])


def locations(nodes):
    """Store native kinds, nesting and byte positions, omitting source content."""
    return [{"kind": n["kind"], "location": n["location"], "children": locations(n["children"])}
            for n in nodes]


def stage(folder, paths, dest):
    # Companion discovery can inspect files beyond the explicit CLI targets.
    # Give it an identical layout, containing production sources and static resolver metadata.
    selected = set(paths)
    for parent, dirs, files in os.walk(folder):
        if "node_modules" in dirs:
            raise ValueError("project dependencies present")
        for name in files:
            if name == "package.json" or re.fullmatch(r"(?:ts|js)config(?:\..+)?\.json", name):
                file = Path(parent) / name
                if not file.is_symlink():
                    selected.add(str(file.relative_to(folder)))
    for name in sorted(selected):
        target = dest / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(folder / name, target)


def anchored(path, candidate):
    return (bool(path) and point_in_span(path[0], candidate["source"]["span"])
            and point_in_span(path[-1], candidate["sink"]["span"]))


def scan(root, repo, out, engine, rulefile, env, candidates):
    cfg = repo_cfg(repo, lock())
    folder = root / cfg["name"]
    if not folder.is_dir() or folder.is_symlink():
        raise ValueError("missing corpus repository or symlink")
    paths = scope_files(folder, cfg)
    statuses = dict.fromkeys(paths, "not_seen")
    out.mkdir()
    cmd = [engine, "scan", "--enable-interfile", "--dataflow-traces", "--json",
           f"--interfile-depth={DEPTH}", "--no-git-ignore", "--disable-nosem",
           "--project-root=.", "-f", rulefile, "--", *paths]
    with tempfile.TemporaryDirectory(dir=env["TMPDIR"]) as dest, (out / "scan.log").open("wb") as log:
        start = time.monotonic()
        stage(folder, paths, Path(dest))
        prep = time.monotonic() - start
        start = time.monotonic()
        proc = subprocess.run(cmd, cwd=dest, stderr=log, stdout=subprocess.PIPE, env=env)
        seconds = time.monotonic() - start
    load_start = time.monotonic()
    try:
        data = json.loads(proc.stdout)
    except ValueError:
        data = {}
    errors = data.get("errors", [])
    diagnostics = {"exit": proc.returncode, "errors": errors, "skipped_rules": data.get("skipped_rules"),
                   "prepare_s": prep, "scan_s": seconds, "version": data.get("version")}
    if data and data.get("version") != "2.1.0":
        raise ValueError("expected Opengrep 2.1.0")
    global_error = "error" if proc.returncode or not data or data.get("skipped_rules") else None
    for name in data.get("paths", {}).get("scanned", []):
        if name not in statuses:
            raise ValueError(f"out-of-scope scanned file: {name}")
        statuses[name] = "parsed"
    failures = {}
    for error in errors:
        kind = str(error.get("type", "")).lower()
        reason = "timeout" if "timeout" in kind else "error"
        path = error.get("path")
        message = error.get("message", "")
        absent = re.search(r"(\d+) \w+ targets? .*?absent from the interfile graph: (.*?);", message)
        if absent:
            names = absent[2].split(", ")
            if len(names) == int(absent[1]) and all(n in statuses for n in names):
                failures.update(dict.fromkeys(names, "skipped"))
                continue
        if "interfile search stopped at depth" in message:
            global_error = "bound_hit"
        elif path in statuses:
            failures[path] = reason
            statuses[path] = "parse_error" if "pars" in kind else "not_seen"
        else:
            global_error = reason
    write_jsonl(out / "manifest.jsonl", ({"path": p, "status": s, "interfile": failures.get(p, global_error or s)}
                                        for p, s in statuses.items()))

    @lru_cache(maxsize=None)
    def lines(path):
        return (folder / path).read_bytes().split(b"\n")

    traces, examples = [], []
    with gzip.open(out / "traces.jsonl.gz", "wt", encoding="utf-8") as f:
        for finding in data.get("results", []):
            nodes = finding["extra"].get("dataflow_trace") or []
            ordered = list(steps(nodes))
            path = []
            for n in ordered:
                loc = n["location"]
                p, start = loc["path"], loc["start"]
                if p not in statuses:
                    raise ValueError(f"out-of-scope trace node: {p}")
                # Opengrep columns count UTF-8 bytes, including on non-ASCII lines.
                line = lines(p)[start["line"] - 1]
                col = 1 + len(line[:start["col"] - 1].decode("utf-8"))
                path.append({"path": p, "line": start["line"], "col": col})
            if not ordered or ordered[0]["kind"] != "source" or ordered[-1]["kind"] != "sink":
                path = []
            traces.append(path)
            for c in candidates:
                if anchored(path, c):
                    examples.append({"candidate_id": c["candidate_id"], "check_id": finding["check_id"],
                                     "dataflow_trace": nodes})

            f.write(json.dumps({"rule": finding["check_id"].rsplit(".", 1)[-1], "path": finding["path"],
                                "start": finding["start"], "end": finding["end"],
                                "dataflow_trace": locations(nodes)}, separators=(",", ":")) + "\n")
    write_jsonl(out / "anchored-traces.jsonl", examples)
    diagnostics["load_and_archive_s"] = time.monotonic() - load_start
    (out / "diagnostics.json").write_text(json.dumps(diagnostics, indent=2) + "\n")
    return traces, statuses, failures, global_error


def answer(c, scan_result, folder):
    traces, statuses, failures, global_error = scan_result
    spans = [c[end]["span"] for end in ("source", "sink")]
    reason = None
    for s in spans:
        name = s["path"]
        if name not in statuses:
            reason = reason or "missing_anchor"
        elif name in failures or statuses[name] != "parsed":
            reason = reason or failures.get(name, "skipped")
        elif not span_valid(s) or not span_text((folder / name).read_bytes().decode(), s):
            reason = reason or "missing_anchor"
    paths = [p for p in traces if anchored(p, c)]
    if reason:
        paths = []
    reason = reason or global_error
    outcome = "confirmed" if paths else "unknown" if reason else "not_confirmed"
    row = {"candidate_id": c["candidate_id"], "arm": "O1", "outcome": outcome,
           "prefilter_hits": len(traces), "paths": paths}
    if outcome == "unknown":
        row["unknown_reason"] = reason
    return row


def main():
    root, candidates, out, engine = map(Path, sys.argv[1:])
    rulefile = out / "rules.json"
    rulefile.write_text(json.dumps(rules()))
    scratch = out / "tmp"
    scratch.mkdir()
    env = {"PATH": "/usr/bin:/bin", "HOME": str(scratch), "TMPDIR": str(scratch),
           "OPENGREP_SEND_METRICS": "off", "SEMGREP_SEND_METRICS": "off"}
    candidates = read_jsonl(candidates)
    if len({c["candidate_id"] for c in candidates}) != len(candidates):
        raise ValueError("duplicate candidate IDs")
    scans, per_repo = {}, {}
    with (out / "rows.jsonl").open("w") as sink:
        for c in candidates:
            repo = c["repo"]
            if repo not in scans:
                subset = [r for r in candidates if r["repo"] == repo]
                scans[repo] = scan(root, repo, out / repo, engine, rulefile, env, subset)
                per_repo[repo] = []
            row = answer(c, scans[repo], root / repo)
            sink.write(json.dumps(row) + "\n")
            sink.flush()
            per_repo[repo].append(row)
            print(row["candidate_id"], flush=True)
    for repo, rows in per_repo.items():
        write_jsonl(out / repo / "rows.jsonl", rows)
    if any(scan_result[3] == "error" for scan_result in scans.values()):
        raise SystemExit("incomplete engine scan; see per-repository diagnostics")


if __name__ == "__main__":
    main()
