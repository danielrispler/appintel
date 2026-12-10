"""Generate and join anchored J1 segment queries using only X identities and locators."""
from collections import defaultdict, deque
from itertools import product
import json


def bounds(span):
    return (span["sl"], span["sc"]), (span["el"], span["ec"])


def contains(outer, inner):
    a, b = bounds(outer)
    c, d = bounds(inner)
    return outer["path"] == inner["path"] and a <= c and d <= b


class SegmentGraph:
    def __init__(self, declarations, edges, rest_parameter):
        self.rest_parameter = rest_parameter
        self.defs = [d for d in declarations if d["kind"] in ("function", "method")
                     and d["decl_role"] == "implementation"]
        self.files = defaultdict(list)
        names = defaultdict(list)
        for i, d in enumerate(self.defs):
            path = d["span"]["path"]
            self.files[path].append(i)
            names[f'repo:{path}#{d["qualified_name"]}'].append(i)
        self.forward = defaultdict(list)
        self.reverse = defaultdict(set)
        for edge in edges:
            if edge["class"] != "call_edge" or edge["attrs"]["edge_scope"] not in ("same_file", "cross_file"):
                continue
            targets = names.get(edge["key"]["target"], [])
            caller = self.enclosing(edge["unit"])
            if caller is not None and len(targets) == 1:
                self.forward[caller].append((targets[0], edge))
                self.reverse[targets[0]].add(caller)
        for calls in self.forward.values():
            calls.sort(key=lambda pair: (bounds(pair[1]["unit"]), pair[1]["key"]["target"]))

    def enclosing(self, span):
        enclosing = [i for i in self.files[span["path"]] if contains(self.defs[i]["span"], span)]
        # Choose a unique innermost implementation even when source spans overlap.
        minimal = [i for i in enclosing if not any(
            i != j and contains(self.defs[i]["span"], self.defs[j]["span"]) for j in enclosing)]
        return minimal[0] if len(minimal) == 1 else None

    def chains(self, start, end):
        reaches = {end}
        queue = deque([end])
        while queue:
            for p in self.reverse[queue.popleft()] - reaches:
                reaches.add(p)
                queue.append(p)
        queue = deque([(start, [])])
        found, truncated = [], False
        while queue:
            current, chain = queue.popleft()
            if current == end:
                if len(found) == 20:
                    truncated = True
                    break
                found.append(chain)
                continue
            for dest, call in self.forward[current]:
                if dest in reaches:
                    if len(chain) == 3:
                        truncated = True
                    else:
                        queue.append((dest, chain + [(dest, call)]))
        return found, truncated

    def positions(self, dest, edge):
        params = self.defs[dest]["parameters"]
        for i, arg in enumerate(edge["attrs"]["arguments"]):
            if i < len(params):
                param = params[i]
            elif params and self.rest_parameter(params[-1]):
                param = params[-1]
            else:
                continue
            yield ({"kind": "call_argument", "span": arg},
                   {"kind": "parameter", "span": param})

    def plan(self, candidate):
        source, sink = candidate["source"], candidate["sink"]
        start, end = (self.enclosing(e["span"]) for e in (source, sink))
        if start is None or end is None:
            return {"chains": [], "queries": {}, "unknown_reason": "missing_anchor"}
        chains, truncated = self.chains(start, end)
        plan = {"chains": [], "queries": {}, "unknown_reason": "bound_hit" if truncated else None}
        keys = {}

        def query(src, dst):
            key = json.dumps([src, dst], sort_keys=True)
            if key not in keys:
                qid = f'{candidate["candidate_id"]}/s{len(keys)}'
                plan["queries"][qid] = dict(candidate, candidate_id=qid, source=src, sink=dst)
                keys[key] = qid
            return keys[key]

        for chain in chains:
            for positions in product(*(self.positions(d, e) for d, e in chain)):
                src = source
                segments = []
                for arg, param in positions:
                    segments.append(query(src, arg))
                    src = param
                segments.append(query(src, sink))
                plan["chains"].append(segments)
        return plan


def answer(candidate, plan, segments):
    reason = plan["unknown_reason"]
    paths = []
    for chain in plan["chains"]:
        rows = [segments[q] for q in chain]
        for r in rows:
            if r["outcome"] == "unknown" and not reason:
                reason = r["unknown_reason"]
        if all(r["outcome"] == "confirmed" for r in rows):
            for pieces in product(*(r["paths"] for r in rows)):
                paths.append([point for piece in pieces for point in piece])
    row = {"candidate_id": candidate["candidate_id"], "arm": "K-stitch", "paths": paths,
           "outcome": "confirmed" if paths else ("unknown" if reason else "not_confirmed"),
           "prefilter_hits": sum(segments[q]["prefilter_hits"] for q in plan["queries"]),
           "search_truncated": plan["unknown_reason"] == "bound_hit"}
    if row["outcome"] == "unknown":
        row["unknown_reason"] = reason
    return row
