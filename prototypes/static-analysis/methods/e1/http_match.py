"""Predict every compatible X client/route pair. No roster or target labels are inputs."""
import argparse
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "kit"))
from common import read_jsonl, write_jsonl
from corpus import component_of, repo_cfg

UNKNOWN = (None, "", "unresolved", "unknown")
AUTHORITY = re.compile(r"^(?:[A-Za-z][A-Za-z0-9+.\-]*:)?//[^/?#]*")
PARAM = re.compile(r"(?::[\w-]+[+*]?|\$\{[^{}]+\}|\{[^{}]+\})")


def template(url):
    if url in UNKNOWN:
        return None
    path = AUTHORITY.sub("", url).rstrip("/")
    if path.startswith("/"):
        path = path[1:]
    return tuple(":p" if PARAM.fullmatch(s) else s for s in path.split("/")) if path else ()


def predict(calls, routes):
    candidates = [(r, template(r["key"]["path"])) for r in routes if r["class"] == "route_handler"]
    for c in calls:
        if c["class"] != "outbound_call" or c["key"]["client"] not in ("fetch", "axios"):
            continue
        path = template(c["attrs"].get("url_template"))
        if path is None:
            continue
        verb = c["attrs"].get("method")
        for route, route_path in candidates:
            if route_path is None:
                continue
            method = route["key"].get("method")
            if verb not in UNKNOWN and method not in UNKNOWN and verb != method:
                continue
            if path == route_path or (len(path) >= 2 and path == route_path[-len(path):]):
                yield {"client_unit": c["unit"], "route_unit": route["unit"]}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("facts", type=Path, help="X pred.jsonl")
    p.add_argument("repo")
    p.add_argument("client_component")
    p.add_argument("api_component")
    p.add_argument("out", type=Path, help="JSONL, compatible with scorer/stitch.py")
    a = p.parse_args()
    cfg = repo_cfg(a.repo)
    if any(comp not in cfg["components"] for comp in (a.client_component, a.api_component)):
        p.error("expected component names from the corpus lock")
    rows = [r for r in read_jsonl(a.facts) if r["repo"] == a.repo]

    def component(name):
        return (r for r in rows if component_of(r["unit"]["path"], cfg) == name)

    write_jsonl(a.out, predict(component(a.client_component), component(a.api_component)))


if __name__ == "__main__":
    main()
