"""Writes the synthetic stream-json traces in tests/fixtures/. No model is involved.

The shape follows Claude Code's documented stream-json events (system/init, assistant with
message.id and usage, user tool_result, result with modelUsage). Token numbers are chosen
so the expected costs in test_e5.py can be computed by hand. The subject root is /subj.
"""
import json
import os

D = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")
INIT = {"type": "system", "subtype": "init", "session_id": "s", "model": "claude-sonnet-5-5",
        "tools": ["Read", "Grep", "Glob", "StructuredOutput"], "apiKeySource": "none",
        "claude_code_version": "2.1.332", "mcp_servers": []}


# Every real run so far carried this billing event (no overage); completed traces must have one.
RATE = {"type": "rate_limit_event", "rate_limit_info": {
    "status": "allowed", "isUsingOverage": False, "overageStatus": "rejected",
    "unifiedWindows": {"five_hour": {"utilization": 0.3, "resetsAt": 1796907600, "status": "allowed"}}}}


def asst(mid, blocks, i, w, r, w1=0, parent=None):
    return {"type": "assistant", "parent_tool_use_id": parent, "message": {
        "id": mid, "model": "claude-sonnet-5-5", "content": blocks,
        "usage": {"input_tokens": i, "cache_creation_input_tokens": w, "cache_read_input_tokens": r,
                  "output_tokens": 1,
                  "cache_creation": {"ephemeral_5m_input_tokens": w - w1, "ephemeral_1h_input_tokens": w1}}}}


def tool(tid, name, inp):
    return {"type": "tool_use", "id": tid, "name": name, "input": inp}


def result(tid, text):
    return {"type": "user", "parent_tool_use_id": None, "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": tid, "content": text}]}}


def claim(kind, path, a, b):
    return {"kind": kind, "statement": "s", "basis": "observed",
            "locators": [{"path": path, "start_line": a, "end_line": b}]}


def final(so, subtype="success", mu=None):
    return {"type": "result", "subtype": subtype, "is_error": subtype != "success", "num_turns": 3,
            "duration_ms": 60000, "duration_api_ms": 50000, "total_cost_usd": 0.12, "stop_reason": "end_turn",
            "usage": {"input_tokens": 30, "output_tokens": 3000},
            "modelUsage": mu or {
                "claude-sonnet-5-5": {"inputTokens": 30, "outputTokens": 3000, "cacheReadInputTokens": 22000,
                                      "cacheCreationInputTokens": 14000, "costUSD": 0.1},
                "claude-haiku-5-5": {"inputTokens": 500, "outputTokens": 50, "cacheReadInputTokens": 0,
                                     "cacheCreationInputTokens": 0, "costUSD": 0.001}},
            "permission_denials": [], "structured_output": so}


VALID_SO = {"items": [
    {"id": "ARCH-001", "disposition": "answered", "claims": [claim("responsibility", "src/a.ts", 2, 3)]},
    {"id": "ARCH-002", "disposition": "answered", "claims": [claim("entry_point", "src/a.ts", 40, 41)]},
    {"id": "ARCH-003", "disposition": "answered", "claims": [claim("integration", "src/b.ts", 7, 7)]},
    {"id": "ARCH-004", "disposition": "question", "claims": [], "question": "q"}]}

INVALID_SO = {"items": VALID_SO["items"][:3] + [
    {"id": "ARCH-003", "disposition": "question", "claims": [], "question": "duplicate"},
    {"id": "ARCH-999", "disposition": "question", "claims": [], "question": "unknown id"},
    {"id": "ARCH-004", "disposition": "question", "claims": [], "question": ""}]}

BODY = [
    # step 1: two parallel tool calls share one message id; all writes 1-hour (subscription)
    asst("m1", [tool("t1", "Read", {"file_path": "/subj/src/a.ts", "offset": 1, "limit": 5})], 10, 10000, 0, w1=10000),
    asst("m1", [tool("t2", "Grep", {"pattern": "stripe\\.", "output_mode": "content", "-n": True})], 10, 10000, 0,
         w1=10000),
    result("t1", "     1\timport x\n     2\tconst a = 1\n     3\tconst b = 2\n     4\t\n     5\texport {}"),
    result("t2", "src/b.ts:7:stripe.charges.create(x)\nsrc/b.ts:9:stripe.refunds"),
    asst("sub1", [{"type": "text", "text": "x"}], 999, 999, 999, parent="t9"),   # subagent: ignored
    asst("m2", [tool("t3", "Glob", {"pattern": "**/*.prisma"})], 10, 1000, 10000),
    result("t3", "/subj/prisma/schema.prisma"),
    asst("m3", [{"type": "text", "text": "done"}], 10, 3000, 12000),
]

# Component-scoped run (scope src/server under /app): reads and searches inside the component.
COMPONENT = [
    INIT,
    asst("c1", [tool("u1", "Read", {"file_path": "/app/src/server/orders.ts"}),
                tool("u2", "Grep", {"pattern": "sendMail", "path": "/app/src/server/mail", "output_mode":
                                    "files_with_matches"})], 10, 5000, 0),
    result("u1", "     1\texport const o = 1\n     2\tx"),
    result("u2", "Found 1 file\n/app/src/server/mail/send.ts"),
    asst("c2", [tool("u3", "Read", {"file_path": "/fixtures/prior.json"})], 10, 500, 5000),
    result("u3", "     1\t[]"),
    asst("c3", [{"type": "text", "text": "done"}], 10, 500, 5500),
    RATE,
    final({"items": [{"id": "ARCH-001", "disposition": "answered",
                      "claims": [claim("entry_point", "orders.ts", 1, 2)]},
                     {"id": "ARCH-002", "disposition": "answered",
                      "claims": [claim("entry_point", "../../../fixtures/prior.json", 1, 1)]}]}),
]

T1 = [INIT,
      asst("k1", [tool("r%d" % i, "Read", {"file_path": "/subj/f%d.ts" % i}) for i in range(5)], 10, 9000, 0)] + \
     [result("r%d" % i, "     1\tline\n     2\tline") for i in range(5)] + \
     [asst("k2", [{"type": "text", "text": "ok"}], 10, 1200, 9000), RATE, final({"counts": []})]

FIXTURES = {
    "success.jsonl": [INIT] + BODY + [RATE, final(VALID_SO)],
    "invalid_coverage.jsonl": [INIT] + BODY + [RATE, final(INVALID_SO)],
    "partial.jsonl": [INIT] + BODY,                                   # killed: no result event
    "ratelimit.jsonl": [INIT, BODY[0], {"type": "system", "subtype": "api_retry", "error": "rate_limit",
                                        "attempt": 10, "max_retries": 10}],
    "noinit.jsonl": BODY[:1] + [INIT],
    "maxturns.jsonl": [INIT, asst("m1", [tool("t1", "Read", {"file_path": "/subj/x.ts"})], 5, 8000, 0), RATE,
                       final(None, "error_max_turns", {"claude-sonnet-5-5": {
                           "inputTokens": 5, "outputTokens": 200, "cacheReadInputTokens": 0,
                           "cacheCreationInputTokens": 8000}})],
    "apikey.jsonl": [dict(INIT, apiKeySource="ANTHROPIC_API_KEY")],
    "component.jsonl": COMPONENT,
    "t1.jsonl": T1,
}


def main():
    os.makedirs(D, exist_ok=True)
    for name, evs in FIXTURES.items():
        with open(os.path.join(D, name), "w") as f:
            for e in evs:
                f.write(json.dumps(e) + "\n")


if __name__ == "__main__":
    main()
