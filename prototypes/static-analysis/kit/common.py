"""Shared helpers for the E1/E2 kit, methods and scorer. Python 3.9, stdlib only.

Coordinate convention (protocol section 4): repo-relative POSIX paths; 1-based lines;
1-based columns counted in Unicode code points; spans are half-open: [start, end).
A span is a dict {"path", "sl", "sc", "el", "ec"}. A point is {"path", "line", "col"}.
"""
import hashlib
import json
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)  # prototypes/static-analysis


def read_jsonl(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def write_jsonl(path, rows):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, sort_keys=True, ensure_ascii=False) + "\n")


def load_json(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def sha256_bytes(b):
    return hashlib.sha256(b).hexdigest()


def sha256_text(s):
    return sha256_bytes(s.encode("utf-8"))


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def tree_manifest(root, rel_paths):
    """sha256 over sorted 'path\\0sha256(file)\\n' lines; returns (digest, per-file dict)."""
    per = {p: sha256_file(os.path.join(root, p)) for p in sorted(rel_paths)}
    body = "".join("%s\0%s\n" % (p, per[p]) for p in sorted(per))
    return sha256_text(body), per


# ---------- spans ----------

def _pos(line, col):
    return (int(line), int(col))


def span_start(s):
    return _pos(s["sl"], s["sc"])


def span_end(s):
    return _pos(s["el"], s["ec"])


def span_valid(s):
    return s["sl"] >= 1 and s["sc"] >= 1 and span_start(s) < span_end(s)


def point_in_span(pt, s):
    """A point lies in a span if same path and start <= point < end."""
    if pt.get("path") != s.get("path"):
        return False
    p = _pos(pt["line"], pt["col"])
    return span_start(s) <= p < span_end(s)


def spans_overlap(a, b):
    if a.get("path") != b.get("path"):
        return False
    return span_start(a) < span_end(b) and span_start(b) < span_end(a)


def same_span(a, b):
    return a.get("path") == b.get("path") and span_start(a) == span_start(b) and span_end(a) == span_end(b)


def span_key(s):
    return (s["path"], s["sl"], s["sc"], s["el"], s["ec"])


def read_source(root, rel_path):
    with open(os.path.join(root, rel_path), encoding="utf-8", newline="") as f:
        return f.read()


def span_text(text, s):
    """Exact text of a span. Lines split on '\\n' only; '\\r' counts as a character."""
    lines = text.split("\n")
    if s["sl"] > len(lines) or s["el"] > len(lines):
        return None
    if s["sl"] == s["el"]:
        line = lines[s["sl"] - 1]
        if s["ec"] - 1 > len(line):
            return None
        return line[s["sc"] - 1:s["ec"] - 1]
    first = lines[s["sl"] - 1]
    last = lines[s["el"] - 1]
    if s["sc"] - 1 > len(first) or s["ec"] - 1 > len(last):
        return None
    middle = lines[s["sl"]:s["el"] - 1]
    return "\n".join([first[s["sc"] - 1:]] + middle + [last[:s["ec"] - 1]])


# ---------- statistics ----------

def wilson(k, n, z=1.96):
    """95% Wilson interval for k successes of n; (None, None) when n == 0."""
    if n == 0:
        return (None, None)
    p = k / n
    d = 1 + z * z / n
    c = p + z * z / (2 * n)
    m = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n))
    return (max(0.0, (c - m) / d), min(1.0, (c + m) / d))


def ratio(k, n):
    """Metric record with point estimate and interval; rate None when n == 0."""
    lo, hi = wilson(k, n)
    return {"k": k, "n": n, "rate": (k / n) if n else None, "lo95": lo, "hi95": hi}
