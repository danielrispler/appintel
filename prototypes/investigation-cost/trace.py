"""Parse one Claude Code stream-json trace into a run record.

A turn is one main-model request: a distinct assistant message id with no
parent_tool_use_id. Per-step output_tokens are placeholders (Claude Code docs),
so output comes from the result event only.
"""
import json
import os
import re

import e5conf as C

READ_LINE = re.compile(r"^\s*(\d+)(?:\t|→)")
GREP_LINE = re.compile(r"^(.+?):(\d+)[:\-]")


def _text(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict))
    return ""


def _rel(path, root):
    if not path:
        return None
    if os.path.isabs(path):
        path = os.path.relpath(os.path.normpath(path), os.path.normpath(root))
    return os.path.normpath(path)


def parse(lines, scope_root):
    events = [json.loads(l) for l in lines if l.strip()]
    rec = {"init": None, "result": None, "steps": [], "tool_calls": [], "compactions": 0,
           "returned": {}, "grep_patterns": [], "glob_patterns": []}
    seen, pending = set(), {}
    for ev in events:
        t = ev.get("type")
        if t == "system" and ev.get("subtype") == "init":
            rec["init"] = ev
        elif t == "system" and ev.get("subtype") == "compact_boundary":
            rec["compactions"] += 1
        elif t == "assistant" and not ev.get("parent_tool_use_id"):
            msg = ev.get("message", {})
            if msg.get("id") not in seen:
                seen.add(msg.get("id"))
                u = msg.get("usage", {})
                cc = u.get("cache_creation") or {}
                rec["steps"].append({
                    "id": msg.get("id"), "model": msg.get("model"),
                    "input": u.get("input_tokens", 0),
                    "cache_write": u.get("cache_creation_input_tokens", 0),
                    "cache_write_1h": cc.get("ephemeral_1h_input_tokens", 0),
                    "cache_read": u.get("cache_read_input_tokens", 0)})
            for b in msg.get("content", []):
                if b.get("type") == "tool_use":
                    pending[b.get("id")] = b
                    rec["tool_calls"].append({"name": b.get("name"), "input": b.get("input", {})})
                    if b.get("name") == "Grep":
                        rec["grep_patterns"].append(b.get("input", {}).get("pattern", ""))
                    if b.get("name") == "Glob":
                        rec["glob_patterns"].append(b.get("input", {}).get("pattern", ""))
        elif t == "user" and not ev.get("parent_tool_use_id"):
            for b in ev.get("message", {}).get("content", []) or []:
                if not isinstance(b, dict) or b.get("type") != "tool_result":
                    continue
                call = pending.get(b.get("tool_use_id"))
                if not call or b.get("is_error"):
                    continue
                _record_returned(rec["returned"], call, _text(b.get("content")), scope_root)
        elif t == "result":
            rec["result"] = ev
    for s in rec["steps"]:
        s["context"] = s["input"] + s["cache_write"] + s["cache_read"]
    rec["returned"] = {k: sorted(v) for k, v in rec["returned"].items()}
    return rec


def _record_returned(returned, call, text, root):
    name, inp = call.get("name"), call.get("input", {})
    if name == "Read":
        path = _rel(inp.get("file_path"), root)
        lines = {int(m.group(1)) for m in map(READ_LINE.match, text.splitlines()) if m}
        returned.setdefault(path, set()).update(lines)
    elif name == "Grep":
        for line in text.splitlines():
            m = GREP_LINE.match(line)
            if m:
                returned.setdefault(_rel(m.group(1), root), set()).add(int(m.group(2)))


def summarize(rec, frozen_ids=None):
    """Turns, usage, censoring and item dispositions for one parsed trace."""
    res = rec["result"] or {}
    main = [s for s in rec["steps"] if (s["model"] or "").startswith(C.MODEL)]
    mu = res.get("modelUsage") or {}
    main_mu = {k: v for k, v in mu.items() if k.startswith(C.MODEL)}
    other_mu = {k: v for k, v in mu.items() if not k.startswith(C.MODEL)}
    agg = lambda f: sum(v.get(f, 0) for v in main_mu.values())
    out = {
        "subtype": res.get("subtype"), "stop_reason": res.get("stop_reason"),
        "turns": len(main), "num_turns_cli": res.get("num_turns"),
        "duration_ms": res.get("duration_ms"), "duration_api_ms": res.get("duration_api_ms"),
        "total_cost_usd_cli": res.get("total_cost_usd"),
        "I": agg("inputTokens"), "W": agg("cacheCreationInputTokens"),
        "R": agg("cacheReadInputTokens"), "O": agg("outputTokens"),
        "W1h_share": _w1h_share(main),
        "contexts": [s["context"] for s in main],
        "other_models": other_mu, "compactions": rec["compactions"],
        "permission_denials": len(res.get("permission_denials") or []),
    }
    step_sum = sum(s["context"] for s in main)
    mu_sum = out["I"] + out["W"] + out["R"]
    out["reconcile_gap"] = (mu_sum - step_sum) / mu_sum if mu_sum else 0.0
    so = res.get("structured_output")
    out["censored"] = out["subtype"] != "success" or so is None
    out.update(dispositions(so, rec["returned"], frozen_ids))
    return out


def _w1h_share(steps):
    w = sum(s["cache_write"] for s in steps)
    return (sum(s["cache_write_1h"] for s in steps) / w) if w else 0.0


def locator_valid(loc, returned):
    lines = returned.get(os.path.normpath(loc.get("path", "")))
    if not lines:
        return False
    a, b = loc.get("start_line"), loc.get("end_line")
    if not isinstance(a, int) or not isinstance(b, int) or b < a:
        return False
    s = set(lines)
    return a in s and b in s


def dispositions(so, returned, frozen_ids):
    """One disposition per frozen item id. Unknown or duplicate ids are counted, not used."""
    res = {"answered": 0, "evidenced": 0, "questions": 0, "missing": 0, "duplicates": 0,
           "unknown_ids": 0, "claims": 0, "locators": 0, "valid_locators": 0}
    if not isinstance(so, dict):
        res["missing"] = len(frozen_ids or [])
        return res
    ids = set(frozen_ids or [])
    seen = set()
    for it in so.get("items", []):
        iid = it.get("id")
        if ids and iid not in ids:
            res["unknown_ids"] += 1
            continue
        if iid in seen:
            res["duplicates"] += 1
            continue
        seen.add(iid)
        claims = it.get("claims") or []
        res["claims"] += len(claims)
        if it.get("disposition") == "question":
            res["questions"] += 1
            continue
        if it.get("disposition") != "answered" or not claims:
            continue
        res["answered"] += 1
        ok = False
        for c in claims:
            for loc in c.get("locators") or []:
                res["locators"] += 1
                if locator_valid(loc, returned):
                    res["valid_locators"] += 1
                    ok = True
        if ok:
            res["evidenced"] += 1
    res["missing"] = len(ids - seen) if ids else 0
    return res
