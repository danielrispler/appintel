"""Generate one explicit include list and invoke the pinned launcher per component."""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
SA = HERE.parents[2]
METHOD = SA / "methods/e1"
sys.path.insert(0, str(SA / "kit"))
import corpus


def build_graphs(root, repos, scratch):
    coverage, graphs = {}, {}
    for repo in repos:
        cfg = corpus.repo_cfg(repo)
        directory = root / repo
        for folder, dirs, _ in os.walk(directory):
            if "node_modules" in dirs:
                raise ValueError(f"installed dependencies under {folder}")
        for component in cfg["components"]:
            prefix = scratch / f"{repo}-{component}"
            listing = prefix.with_suffix(".include.json")
            with listing.open("w") as out:
                subprocess.run([sys.executable, "-IB", METHOD / "include_list.py", root,
                                repo, "--component", component], stdout=out, check=True)
            files = {Path(p).relative_to(directory).as_posix() for p in json.loads(listing.read_text())}
            if not files:
                continue
            graph, report = prefix.with_suffix(".cpg"), prefix.with_suffix(".report.json")
            start = time.monotonic()
            with prefix.with_suffix(".log").open("w") as log:
                subprocess.run([METHOD / "jssrc2cpg-include.sh", "--report-json-file", report,
                                "-o", graph, directory], cwd=scratch, stdout=log,
                               stderr=subprocess.STDOUT, env=dict(os.environ, SA_INCLUDE_LIST=str(listing)),
                               check=True)
            elapsed = time.monotonic() - start
            statuses = {p: "not_seen" for p in files}
            for f in json.loads(report.read_text())["files"]:
                path = (directory / f["path"]).resolve().relative_to(directory).as_posix()
                if path not in files:
                    raise ValueError(f"unexpected frontend input: {path}")
                statuses[path] = "parsed" if f["cpgGenerated"] else "parse_error"
            coverage.update({(repo, p): s for p, s in statuses.items()})
            graphs[repo, component] = (graph, elapsed)
    return coverage, graphs
