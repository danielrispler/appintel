"""Parse one Claude Code stream-json trace into a run record.

A turn is one main-model request: a distinct assistant message id with no
parent_tool_use_id. Per-step output_tokens are placeholders (Claude Code docs),
so output comes from the result event; without a result, output is unknown (0, lower bound).

Paths: locators are relative to the run's working directory (the scope root) and must
stay inside it. File identities for invalidation are relative to the application root.
"""
import json
import os
import re

import billing_gate
import e5conf as C

READ_LINE = re.compile(r"^\s*(\d+)(?:\t|→)")
GREP_LINE = re.compile(r"^(.+?):(\d+)[:\-]")
GREP_HEADER = re.compile(r"^(Found \d+ (files?|lines?|matches?|total)|No (files|matches) found|\(Results are truncated)")
CENSORED = {"error_max_turns", "error_max_budget_usd"}


def _text(content):
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict))
    return ""


def _scope_rel(path, scope_root):
    if not path:
        return None
    if os.path.isabs(path):
        path = os.path.relpath(os.path.normpath(path), os.path.normpath(scope_root))
    return os.path.normpath(path)


def inside(rel):
    return bool(rel) and not os.path.isabs(rel) and rel != ".." and not rel.startswith(".." + os.sep)


def app_rel(rel, scope):
    """Scope-relative path to application-relative identity (None if outside the scope)."""
    if not inside(rel):
        return None
    return os.path.normpath(os.path.join(scope, rel)) if scope not in ("", ".") else rel


def parse(lines, scope_root, scope=".", cli_version=None):
    rec = {"init": None, "init_problem": None, "parse_errors": 0, "result": None, "steps": [],
           "compactions": 0, "rate_limited": False, "returned": {}, "files": set(), "greps": [],
           "globs": [], "reads": [], "billing_events": 0, "ceiling": False}
    seen, pending = set(), {}
    for raw in lines:
        if not raw.strip():
            continue
        try:
            ev = json.loads(raw)
            if not isinstance(ev, dict):
                raise ValueError("event is not an object")
        except ValueError:
            rec["parse_errors"] += 1
            rec["init_problem"] = rec["init_problem"] or "malformed stream line"
            continue
        t, sub = ev.get("type"), ev.get("subtype")
        if t == "system" and sub == "init":
            if rec["init"] is not None and ev != rec["init"]:
                rec["init_problem"] = rec["init_problem"] or "conflicting second init event"
            elif rec["init"] is None:
                rec["init"] = ev
                rec["init_problem"] = rec["init_problem"] or billing_gate.check_init(ev, cli_version)
        elif t == "system" and sub == "compact_boundary":
            rec["compactions"] += 1
        elif t == "system" and sub == "api_retry" and ev.get("error") == "rate_limit":
            rec["rate_limited"] = True
        elif t == "rate_limit_event":
            rec["billing_events"] += 1
            rec["init_problem"] = rec["init_problem"] or billing_gate.check_rate_event(ev)
            if billing_gate.window_rejected(ev):
                rec["rate_limited"] = True
            fh = billing_gate.five_hour(ev)
            if fh:
                rec["five_hour"] = fh
        elif t in ("assistant", "result") and rec["init"] is None:
            rec["init_problem"] = rec["init_problem"] or "%s event before init" % t
        if t == "assistant" and not ev.get("parent_tool_use_id"):
            msg = ev.get("message", {})
            if msg.get("id") not in seen and len(seen) >= C.MAX_REQUESTS:
                rec["over_ceiling"] = True   # past our request ceiling: not admitted
                continue
            if rec.get("over_ceiling"):
                continue
            if msg.get("id") not in seen:
                seen.add(msg.get("id"))
                u = msg.get("usage", {})
                cc = u.get("cache_creation") or {}
                rec["steps"].append({
                    "id": msg.get("id"), "model": msg.get("model"), "input": u.get("input_tokens", 0),
                    "cache_write": u.get("cache_creation_input_tokens", 0),
                    "cache_write_1h": cc.get("ephemeral_1h_input_tokens", 0),
                    "cache_read": u.get("cache_read_input_tokens", 0)})
            for b in msg.get("content", []):
                if b.get("type") == "tool_use":
                    pending[b.get("id")] = (b, msg.get("id"))
                    _record_call(rec, b, scope_root, scope)
        elif t == "user" and not ev.get("parent_tool_use_id"):
            for b in ev.get("message", {}).get("content", []) or []:
                if isinstance(b, dict) and b.get("type") == "tool_result" and b.get("tool_use_id") in pending \
                        and not b.get("is_error"):
                    call, mid = pending[b["tool_use_id"]]
                    _record_result(rec, call, mid, _text(b.get("content")), scope_root, scope)
        elif t == "result":
            rec["result"] = ev
    if rec["init"] is None and rec["init_problem"] is None:
        rec["init_problem"] = "no init event"
    # The runner begins termination when the 60th request is admitted: a run that reached 60
    # requests without a successful result, or that showed more, stopped at our ceiling.
    rec["ceiling"] = rec.get("over_ceiling", False) or (
        len(seen) >= C.MAX_REQUESTS and (rec["result"] is None or rec["result"].get("subtype") != "success"))
    for s in rec["steps"]:
        s["context"] = s["input"] + s["cache_write"] + s["cache_read"]
    rec["returned"] = {k: sorted(v) for k, v in rec["returned"].items()}
    rec["files"] = sorted(rec["files"])
    return rec


def _record_call(rec, b, scope_root, scope):
    """Search calls keep their root (application-relative), pattern and options."""
    inp = b.get("input", {}) or {}
    root = app_rel(_scope_rel(inp.get("path") or ".", scope_root), scope)
    if b.get("name") == "Grep":
        rec["greps"].append({"pattern": inp.get("pattern", ""), "root": root, "glob": inp.get("glob"),
                             "type": inp.get("type"), "ignore_case": bool(inp.get("-i")),
                             "mode": inp.get("output_mode")})
    elif b.get("name") == "Glob":
        rec["globs"].append({"pattern": inp.get("pattern", ""), "root": root})


def _record_result(rec, call, mid, text, scope_root, scope):
    name, inp = call.get("name"), call.get("input", {}) or {}
    if name == "Read":
        rel = _scope_rel(inp.get("file_path"), scope_root)
        got = {int(m.group(1)) for m in map(READ_LINE.match, text.splitlines()) if m}
        rec["reads"].append({"step": mid, "path": rel, "lines": len(got), "max_line": max(got) if got else 0,
                             "ranged": inp.get("offset") is not None or inp.get("limit") is not None})
        if got:
            rec["returned"].setdefault(rel, set()).update(got)
            ident = app_rel(rel, scope)
            if ident:
                rec["files"].add(ident)
    elif name == "Grep":
        mode = inp.get("output_mode") or "files_with_matches"
        for line in text.splitlines():
            line = line.rstrip()
            if not line or GREP_HEADER.match(line):
                continue
            m = GREP_LINE.match(line) if mode == "content" else None
            if mode == "content" and not m:
                continue
            if m:
                path = m.group(1)
            elif mode == "count":
                path = line.rsplit(":", 1)[0]
            else:                       # files_with_matches: every line is a filename, any extension
                path = line.strip()
            rel = _scope_rel(path, scope_root)
            if m and rel:
                rec["returned"].setdefault(rel, set()).add(int(m.group(2)))
            ident = app_rel(rel, scope) if rel else None
            if ident:
                rec["files"].add(ident)


# ---------------------------------------------------------------- summary
def summarize(rec, frozen_ids=None, preflight=False):
    res = rec["result"]
    main = [s for s in rec["steps"] if (s["model"] or "").startswith(C.MODEL)]
    out = {"turns": len(main), "contexts": [s["context"] for s in main], "compactions": rec["compactions"],
           "init_problem": rec["init_problem"], "W1h_share": _w1h_share(main)}
    step_sum = sum(s["context"] for s in main)
    mu = (res or {}).get("modelUsage") or {}
    main_mu = {k: v for k, v in mu.items() if k == C.MODEL}
    counters = ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens")
    out["usage_missing"] = res is not None and (
        not main_mu or any(not isinstance(v.get(f), int) for v in main_mu.values() for f in counters))
    if res is not None and main_mu:
        agg = lambda f: sum(v.get(f, 0) for v in main_mu.values())
        out.update(I=agg("inputTokens"), W=agg("cacheCreationInputTokens"), R=agg("cacheReadInputTokens"),
                   O=agg("outputTokens"))
        helpers = {k: v for k, v in mu.items() if k != C.MODEL}
        out["helper_tokens"] = sum(v.get(f, 0) for v in helpers.values() for f in
                                   ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"))
        out["helper_cost_cli"] = sum(v.get("costUSD", 0) or 0 for v in helpers.values())
        out["helper_models"] = sorted(helpers)
    else:  # no result, or no modelUsage for the main model: per-step counters only, output unknown
        out.update(I=sum(s["input"] for s in main), W=sum(s["cache_write"] for s in main),
                   R=sum(s["cache_read"] for s in main), O=0, helper_tokens=0, helper_cost_cli=0, helper_models=[])
    mu_sum = out["I"] + out["W"] + out["R"]
    out["reconcile_gap"] = (mu_sum - step_sum) / mu_sum if mu_sum else 0.0
    out["ttl_split_estimated"] = abs(out["reconcile_gap"]) > 1e-9
    res = res or {}
    out.update(subtype=res.get("subtype"), stop_reason=res.get("stop_reason"), num_turns_cli=res.get("num_turns"),
               duration_ms=res.get("duration_ms"), duration_api_ms=res.get("duration_api_ms"),
               total_cost_usd_cli=res.get("total_cost_usd"),
               permission_denials=len(res.get("permission_denials") or []))
    out.update(dispositions(res.get("structured_output"), rec["returned"], frozen_ids))
    out["five_hour_utilization"] = rec.get("five_hour", (None, None))[0]
    out["state"] = state(rec, out, preflight)
    out["fit_usable"] = out["state"] in ("valid", "incomplete", "censored", "partial")
    out["lower_bound"] = out["state"] != "valid"
    out["censored"] = out["lower_bound"]
    return out


def state(rec, s, preflight=False):
    """valid | incomplete | censored | partial | rate_limit | invalid | preflight (protocol section 3).
    Precedence, first match wins:
    1. invalid: a billing, init or stream problem (any overage at any point included);
    2. invalid: an explicit execution error, whatever else is present;
    3. rate_limit: an api_retry rate limit, or a rejected subscription-window event, without success;
    4. invalid: no billing event (rate_limit_event) anywhere in the trace, whatever the ceiling state;
    5. invalid: a completed run with zero requests, or with any of the four main-model counters
       missing, or empty or zero usage, checked before any ceiling or censoring;
    6. censored: our request ceiling was reached (termination begins at the 60th request);
    7. no result (killed or timed out by the runner): partial if any request was observed, else invalid;
    8. preflight (T0, T1), valid or incomplete (coverage), or censored (CLI turn or budget cap)."""
    sub = s["subtype"]
    if rec["init_problem"]:
        return "invalid"
    if rec["result"] is not None and sub != "success" and sub not in CENSORED:
        return "invalid"
    if rec["rate_limited"] and sub != "success":
        return "rate_limit"
    if rec["billing_events"] == 0:
        return "invalid"                       # no billing event: invalid whatever the ceiling state
    if rec["result"] is not None and (s["turns"] == 0 or s["usage_missing"]
                                      or s["I"] + s["W"] + s["R"] + s["O"] == 0):
        return "invalid"                       # counters checked before any ceiling or censoring
    if rec["ceiling"]:
        return "censored"
    if rec["result"] is None:
        return "partial" if s["turns"] else "invalid"
    if preflight:
        return "preflight"
    if sub == "success":
        return "valid" if s["coverage_valid"] else "incomplete"
    return "censored"


def _w1h_share(steps):
    w = sum(s["cache_write"] for s in steps)
    return (sum(s["cache_write_1h"] for s in steps) / w) if w else 0.0


def locator_valid(loc, returned):
    path = os.path.normpath(str(loc.get("path", "")))
    if not inside(path):
        return False
    lines = returned.get(path)
    a, b = loc.get("start_line"), loc.get("end_line")
    if not lines or not isinstance(a, int) or not isinstance(b, int) or b < a:
        return False
    s = set(lines)
    return a in s and b in s


def _well_formed(it):
    if it.get("disposition") == "question":
        return isinstance(it.get("question"), str) and it["question"].strip() != ""
    if it.get("disposition") != "answered":
        return False
    claims = it.get("claims") or []
    return bool(claims) and all(isinstance(c.get("statement"), str) and c["statement"].strip()
                                and (c.get("locators") or []) for c in claims)


def dispositions(so, returned, frozen_ids):
    """Exactly one well-formed disposition per frozen id makes a valid completion.
    Evidence counts only answered items citing ranges the run's own tools returned inside the scope."""
    ids = list(frozen_ids or [])
    res = {"answered": 0, "evidenced": 0, "questions": 0, "missing": len(ids), "duplicates": 0,
           "unknown_ids": 0, "malformed": 0, "claims": 0, "locators": 0, "valid_locators": 0,
           "coverage_valid": False}
    if not isinstance(so, dict) or not isinstance(so.get("items"), list):
        return res
    seen = set()
    for it in so["items"]:
        iid = it.get("id") if isinstance(it, dict) else None
        if iid not in ids:
            res["unknown_ids"] += 1
            continue
        if iid in seen:
            res["duplicates"] += 1
            continue
        seen.add(iid)
        if not _well_formed(it):
            res["malformed"] += 1
            continue
        if it["disposition"] == "question":
            res["questions"] += 1
            continue
        res["answered"] += 1
        res["claims"] += len(it["claims"])
        ok = False
        for c in it["claims"]:
            for loc in c.get("locators") or []:
                res["locators"] += 1
                if locator_valid(loc, returned):
                    res["valid_locators"] += 1
                    ok = True
        res["evidenced"] += 1 if ok else 0
    res["missing"] = len(set(ids) - seen)
    res["coverage_valid"] = (res["missing"] == 0 and res["duplicates"] == 0 and res["unknown_ids"] == 0
                             and res["malformed"] == 0)
    return res
