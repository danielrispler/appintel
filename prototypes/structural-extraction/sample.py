"""Deterministic sample of source files per language (throwaway, research #42).

Rule: eligible = files of the language, not tests, not generated, not vendored,
30..300 lines. Order eligible files by sha1(repo/path) and take the first N.
TypeScript: 6 from juice-shop + 4 from otel-demo. Go, Python: 10 from otel-demo
(fewer if fewer are eligible).

Usage: python -I sample.py <real-src dir>  -> prints JSON {lang: [repo/path, ...]}
"""
import hashlib, json, os, re, sys

ROOT = sys.argv[1]
EXCL_DIR = re.compile(r"(^|/)(node_modules|dist|build|vendor|test|tests|__tests__|cypress|e2e|\.git|genproto|pb|data|static)(/|$)")
EXCL_FILE = re.compile(r"(\.spec\.|\.test\.|_test\.go$|_pb2(_grpc)?\.py$|\.pb\.go$|\.d\.ts$|\.gen\.|generated)")
EXT = {"ts": (".ts", ".tsx"), "go": (".go",), "py": (".py",)}


def eligible(repo, exts):
    out = []
    base = os.path.join(ROOT, repo)
    for d, dirs, files in os.walk(base):
        rel_d = os.path.relpath(d, base)
        if EXCL_DIR.search(rel_d.replace(os.sep, "/")):
            continue
        for f in files:
            if not f.endswith(exts) or EXCL_FILE.search(f):
                continue
            p = os.path.join(d, f)
            try:
                n = sum(1 for _ in open(p, encoding="utf-8", errors="replace"))
            except OSError:
                continue
            if 30 <= n <= 300:
                out.append(f"{repo}/{os.path.relpath(p, base)}")
    return sorted(out, key=lambda s: hashlib.sha1(s.encode()).hexdigest())


sample = {
    "ts": eligible("juice-shop", EXT["ts"])[:6] + eligible("otel-demo", EXT["ts"])[:4],
    "go": eligible("otel-demo", EXT["go"])[:10],
    "py": eligible("otel-demo", EXT["py"])[:10],
}
print(json.dumps(sample, indent=1))
