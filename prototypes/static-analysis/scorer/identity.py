"""Identity collision check (protocol section 7, H10).

Input: an arm's raw declaration records, before any identity-keyed deduplication:
  {"repo", "span", "qualified_name", "kind", "receiver", "decl_role": "implementation" | "overload_signature" | "declaration"}
Overload signatures fold into their implementation (dropped). Kinds that TypeScript merges by design
(interface, namespace) sharing an identity are reported as merges, not collisions. The denominator is
emitted definitions: distinct declaration spans after folding.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kit"))
from common import ratio, span_key  # noqa: E402

MERGEABLE = ("interface", "namespace")


def check(decls, repos=None):
    rows = [d for d in decls if (repos is None or d["repo"] in repos) and d.get("decl_role") != "overload_signature"]
    distinct = {}
    for d in rows:
        distinct.setdefault((d["repo"], span_key(d["span"])), d)
    groups = {}
    for d in distinct.values():
        ident = (d["repo"], d["span"]["path"], d["qualified_name"], d["kind"], d.get("receiver") or "")
        groups.setdefault(ident, []).append(d)
    colliding, merges, examples = 0, 0, []
    for ident, ds in groups.items():
        if len(ds) < 2:
            continue
        if ident[3] in MERGEABLE:
            merges += len(ds)
            continue
        colliding += len(ds)
        if len(examples) < 20:
            examples.append({"identity": list(ident), "spans": [d["span"] for d in ds]})
    return {"emitted_definitions": len(distinct), "collision_rate": ratio(colliding, len(distinct)),
            "merged_declarations": merges, "examples": examples}
