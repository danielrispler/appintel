"""Writes the synthetic stream-json traces in tests/fixtures/. No model is involved.

The shape follows Claude Code's documented stream-json events (system/init, assistant with
message.id and usage, user tool_result, result with modelUsage). The token numbers are
chosen so that the expected costs in test_e5.py can be computed by hand.
"""
import json
import os

D = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")
INIT = {"type": "system", "subtype": "init", "session_id": "s", "model": "claude-sonnet-5-5",
        "tools": ["Read", "Grep", "Glob", "StructuredOutput"], "apiKeySource": "none",
        "claude_code_version": "2.1.332", "mcp_servers": []}


def asst(mid, blocks, i, w, r, w1=0, parent=None):
    return {"type": "assistant", "parent_tool_use_id": parent, "message": {
        "id": mid, "model": "claude-sonnet-5-5", "content": blocks,
        "usage": {"input_tokens": i, "cache_creation_input_tokens": w, "cache_read_input_tokens": r,
                  "output_tokens": 1,
                  "cache_creation": {"ephemeral_5m_input_tokens": w - w1, "ephemeral_1h_input_tokens": w1}}}}


def result(tid, text):
    return {"type": "user", "parent_tool_use_id": None, "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": tid, "content": text}]}}


def claim(kind, path, a, b):
    return {"kind": kind, "statement": "s", "basis": "observed",
            "locators": [{"path": path, "start_line": a, "end_line": b}]}


SO = {"items": [
    {"id": "ARCH-001", "disposition": "answered", "claims": [claim("responsibility", "src/a.ts", 2, 3)]},
    {"id": "ARCH-002", "disposition": "answered", "claims": [claim("entry_point", "src/a.ts", 40, 41)]},
    {"id": "ARCH-003", "disposition": "answered", "claims": [claim("integration", "src/b.ts", 7, 7)]},
    {"id": "ARCH-003", "disposition": "question", "claims": [], "question": "duplicate"},
    {"id": "ARCH-999", "disposition": "question", "claims": [], "question": "unknown id"},
    {"id": "ARCH-004", "disposition": "question", "claims": [], "question": "q"}]}

SUCCESS = [
    INIT,
    # step 1: two parallel tool calls share one message id; all writes 1-hour (subscription)
    asst("m1", [{"type": "tool_use", "id": "t1", "name": "Read",
                 "input": {"file_path": "/subj/src/a.ts", "offset": 1, "limit": 5}}], 10, 10000, 0, w1=10000),
    asst("m1", [{"type": "tool_use", "id": "t2", "name": "Grep",
                 "input": {"pattern": "stripe\\.", "output_mode": "content", "-n": True}}], 10, 10000, 0, w1=10000),
    result("t1", "     1\timport x\n     2\tconst a = 1\n     3\tconst b = 2\n     4\t\n     5\texport {}"),
    result("t2", "src/b.ts:7:stripe.charges.create(x)\nsrc/b.ts:9:stripe.refunds"),
    # a subagent's message must be ignored
    asst("sub1", [{"type": "text", "text": "x"}], 999, 999, 999, parent="t9"),
    asst("m2", [{"type": "tool_use", "id": "t3", "name": "Glob", "input": {"pattern": "**/*.prisma"}}], 10, 1000, 10000),
    result("t3", "/subj/prisma/schema.prisma"),
    asst("m3", [{"type": "text", "text": "done"}], 10, 3000, 12000),
    {"type": "result", "subtype": "success", "is_error": False, "num_turns": 3, "duration_ms": 60000,
     "duration_api_ms": 50000, "total_cost_usd": 0.12, "stop_reason": "end_turn",
     "usage": {"input_tokens": 30, "output_tokens": 3000},
     "modelUsage": {"claude-sonnet-5-5": {"inputTokens": 30, "outputTokens": 3000, "cacheReadInputTokens": 22000,
                                          "cacheCreationInputTokens": 14000, "costUSD": 0.1},
                    "claude-haiku-5-5": {"inputTokens": 500, "outputTokens": 50, "cacheReadInputTokens": 0,
                                         "cacheCreationInputTokens": 0, "costUSD": 0.001}},
     "permission_denials": [], "structured_output": SO},
]

MAXTURNS = [
    INIT,
    asst("m1", [{"type": "tool_use", "id": "t1", "name": "Read", "input": {"file_path": "/subj/x.ts"}}], 5, 8000, 0),
    {"type": "result", "subtype": "error_max_turns", "is_error": True, "num_turns": 1, "duration_ms": 5000,
     "stop_reason": "tool_use",
     "modelUsage": {"claude-sonnet-5-5": {"inputTokens": 5, "outputTokens": 200, "cacheReadInputTokens": 0,
                                          "cacheCreationInputTokens": 8000}},
     "permission_denials": []},
]

APIKEY = [dict(INIT, apiKeySource="ANTHROPIC_API_KEY")]


def main():
    os.makedirs(D, exist_ok=True)
    for name, evs in (("success.jsonl", SUCCESS), ("maxturns.jsonl", MAXTURNS), ("apikey.jsonl", APIKEY)):
        with open(os.path.join(D, name), "w") as f:
            for e in evs:
                f.write(json.dumps(e) + "\n")


if __name__ == "__main__":
    main()
