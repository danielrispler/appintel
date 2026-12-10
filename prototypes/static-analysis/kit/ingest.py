"""Turn one labeller answer for one sampled file into schema labels and completion rows (protocol section 4.3).

Labellers quote each unit's exact text with an approximate line and column; models count columns badly.
Ingest snaps each quote to its exact span: the occurrence of the quoted text whose start is nearest the
claimed position, within +-3 lines. A quote that does not occur there is rejected (never guessed).
The text hash is computed from the labeller's own quote, so validation still checks the quote against
the file. No analysis tool is involved.

  ingest.py --dest CORPUS --repo R --path FILE --labeller codex --raw answer.txt --sample-dir labelling/sample \
            --labels-out L.jsonl --completion-out C.jsonl --rejects-out X.jsonl
"""
import argparse
import bisect
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import load_json, read_source, sha256_text, write_jsonl  # noqa: E402
from schema import EDGE_CLASSES, FACT_CLASSES  # noqa: E402

WINDOW = 3


def extract_json(raw):
    """The answer's JSON object: the outermost {...} in the final message."""
    start, end = raw.find("{"), raw.rfind("}")
    if start < 0 or end <= start:
        raise ValueError("no JSON object in the answer")
    return json.loads(raw[start:end + 1])


def _line_starts(text):
    starts = [0]
    for i, ch in enumerate(text):
        if ch == "\n":
            starts.append(i + 1)
    return starts


def snap(text, quote, line, col):
    """Exact span of `quote` nearest (line, col) within +-WINDOW lines, as (sl, sc, el, ec), or None."""
    if not quote:
        return None
    starts = _line_starts(text)
    best = None
    pos = text.find(quote)
    while pos >= 0:
        sl = bisect.bisect_right(starts, pos)  # 1-based line of offset pos
        if abs(sl - int(line)) <= WINDOW:
            sc = pos - starts[sl - 1] + 1
            endpos = pos + len(quote)  # exclusive end offset
            el = bisect.bisect_right(starts, endpos)
            ec = endpos - starts[el - 1] + 1
            d = (abs(sl - int(line)), abs(sc - int(col or 1)))
            if best is None or d < best[0]:
                best = (d, (sl, sc, el, ec))
        pos = text.find(quote, pos + 1)
    return best[1] if best else None


def to_span(cx_text, path, loc):
    s = snap(cx_text, loc.get("text"), loc.get("line", 0), loc.get("col", 1))
    if s is None:
        return None
    return {"path": path, "sl": s[0], "sc": s[1], "el": s[2], "ec": s[3]}


def ingest(root, repo, path, labeller, answer, edge_file, texts=None):
    """root: the repository directory. Returns (labels, completion_rows, rejects)."""
    texts = texts if texts is not None else {}

    def text_of(p):
        if p not in texts:
            full = os.path.join(root, p)
            texts[p] = read_source(root, p) if os.path.isfile(full) else None
        return texts[p]

    labels, rejects = [], []
    applicable = [c for c in FACT_CLASSES if c not in EDGE_CLASSES or edge_file]
    for i, lab in enumerate(answer.get("labels", [])):
        cls = lab.get("class")
        u = lab.get("unit") or {}
        upath = u.get("path", path)
        span = to_span(text_of(upath) or "", upath, u) if text_of(upath) is not None else None
        if span is None or cls not in FACT_CLASSES:
            rejects.append({"labeller": labeller, "repo": repo, "path": path, "index": i, "label": lab,
                            "why": "unknown class" if cls not in FACT_CLASSES else "quoted unit text not found near the claimed line"})
            continue
        attrs = dict(lab.get("attrs") or {})
        tr = attrs.get("target_route")
        if isinstance(tr, dict):
            tspan = to_span(text_of(tr.get("path", "")) or "", tr.get("path", ""), tr) if tr.get("path") and text_of(tr["path"]) else None
            if tspan is None:
                rejects.append({"labeller": labeller, "repo": repo, "path": path, "index": i, "label": lab,
                                "why": "target_route quote not found"})
                continue
            attrs["target_route"] = tspan
        labels.append({"id": "%s-%s-%s-%d" % (labeller, repo, sha256_text(path)[:8], i), "kind": "fact",
                       "repo": repo, "labeller": labeller, "class": cls, "unit": span,
                       "unit_text_sha256": sha256_text(u["text"]), "key": lab.get("key") or {}, "attrs": attrs,
                       "needs_types": lab.get("needs_types"), "needs_types_reason": lab.get("needs_types_reason", ""),
                       "status": "proposed"})
    stated = {c.get("class"): c for c in answer.get("completion", [])}
    rows = []
    for cls in applicable:
        c = stated.get(cls)
        n = sum(1 for lab in labels if lab["class"] == cls and lab["unit"]["path"] == path)
        done = bool(c) and c.get("status") == "complete"
        # a complete row records the number of labels that survived ingest; rejects make the row incomplete
        lost = any(r["label"].get("class") == cls for r in rejects)
        rows.append({"labeller": labeller, "repo": repo, "path": path, "class": cls,
                     "status": "complete" if done and not lost else "incomplete", "count": n if done and not lost else None})
    return labels, rows, rejects


FLOW_SPAN_LISTS = ("forbidden_spans", "required_crossings", "hops", "reason_spans")


def ingest_flows(root, repo, labeller, answer, tag=""):
    """One labeller's flow proposals for a repository: every quoted location is snapped like a fact unit.
    cross_file is derived from the endpoint paths. Returns (flows, roster_facts, rejects)."""
    texts = {}

    def span(loc):
        p = (loc or {}).get("path")
        if not p:
            return None
        if p not in texts:
            full = os.path.join(root, p)
            texts[p] = read_source(root, p) if os.path.isfile(full) else None
        return to_span(texts[p], p, loc) if texts[p] is not None else None

    flows, rejects = [], []
    for i, fl in enumerate(answer.get("flows", [])):
        try:
            out = {k: v for k, v in fl.items() if k not in ("source", "sink", "pair") + FLOW_SPAN_LISTS}
            for end in ("source", "sink"):
                e = dict(fl[end])
                s = span(e)
                if s is None:
                    raise ValueError("%s quote not found" % end)
                e["span"], e["text_sha256"], e["expr"] = s, sha256_text(e["text"]), e["text"]
                for k in ("path", "line", "col", "text"):
                    e.pop(k, None)
                out[end] = e
            for name in FLOW_SPAN_LISTS:
                spans = [span(x) for x in fl.get(name, [])]
                if any(s is None for s in spans):
                    raise ValueError("%s quote not found" % name)
                out[name] = spans
            if fl.get("pair"):
                pr = dict(fl["pair"])
                pr["client_call"], pr["route"] = span(pr.get("client_call")), span(pr.get("route"))
                if pr["client_call"] is None or pr["route"] is None:
                    raise ValueError("pair quote not found")
                out["pair"] = pr
            out.update(id="%s-%s-flow%s-%03d" % (labeller, repo, tag, i), kind="flow", repo=repo, labeller=labeller,
                       allowed_transformation="unchanged", status="proposed",
                       cross_file=out["source"]["span"]["path"] != out["sink"]["span"]["path"])
            out.setdefault("reason", "")
            flows.append(out)
        except (KeyError, TypeError, ValueError) as e:
            rejects.append({"labeller": labeller, "repo": repo, "index": i, "flow": fl, "why": str(e)})
    roster, rr = [], []
    for j, f in enumerate(answer.get("roster_facts", [])):
        u = f.get("unit") or {}
        s = span(u)
        tr = (f.get("attrs") or {}).get("target_route")
        ts = span(tr) if isinstance(tr, dict) else None
        if s is None or ts is None:
            rr.append({"labeller": labeller, "repo": repo, "index": j, "fact": f, "why": "roster quote not found"})
            continue
        attrs = dict(f.get("attrs") or {}, target_route=ts, roster_only=True)
        roster.append({"id": "%s-%s-roster%s-%03d" % (labeller, repo, tag, j), "kind": "fact", "repo": repo,
                       "labeller": labeller, "class": "outbound_call", "unit": s, "unit_text_sha256": sha256_text(u["text"]),
                       "key": f.get("key") or {}, "attrs": attrs, "needs_types": bool(f.get("needs_types")),
                       "needs_types_reason": f.get("needs_types_reason", ""), "status": "proposed"})
    return flows, roster, rejects + rr


def main():
    ap = argparse.ArgumentParser()
    for name in ("--dest", "--repo", "--path", "--labeller", "--raw", "--sample-dir",
                 "--labels-out", "--completion-out", "--rejects-out"):
        ap.add_argument(name, required=True)
    a = ap.parse_args()
    sample = load_json(os.path.join(a.sample_dir, a.repo + ".json"))
    entry = {r["path"]: r for r in sample["files"]}[a.path]
    with open(a.raw, encoding="utf-8") as f:
        answer = extract_json(f.read())
    labels, rows, rejects = ingest(os.path.join(a.dest, a.repo), a.repo, a.path, a.labeller, answer,
                                   entry["edges_and_imports"])
    write_jsonl(a.labels_out, labels)
    write_jsonl(a.completion_out, rows)
    write_jsonl(a.rejects_out, rejects)
    print("%s %s: %d labels, %d rejected, %d/%d classes complete" % (
        a.labeller, a.path, len(labels), len(rejects), sum(r["status"] == "complete" for r in rows), len(rows)))


if __name__ == "__main__":
    main()
