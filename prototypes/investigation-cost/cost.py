"""Per-run costs in USD (protocol section 8, formulas 1 to 4)."""
import e5conf as C

M = 1e6


def raw(s):
    """Proxy cost as observed: modelUsage counters, cache writes split 5m/1h by the per-step share."""
    w1 = s["W"] * s["W1h_share"]
    return (s["I"] * C.P_IN + (s["W"] - w1) * C.P_W5 + w1 * C.P_W1H
            + s["R"] * C.P_R + s["O"] * C.P_OUT) / M


def warm(s):
    """D, observed hit pattern: same counters, every write at the 5-minute rate."""
    return (s["I"] * C.P_IN + s["W"] * C.P_W5 + s["R"] * C.P_R + s["O"] * C.P_OUT) / M


def cold(s):
    """D, cold start: the first request writes its whole prefix; each later request reads the
    previous request's context and writes only what is new. A shrinking context (compaction)
    is written again in full."""
    total, prev = 0.0, None
    for x in s["contexts"]:
        if prev is None or x < prev:
            total += x * C.P_W5
        else:
            total += prev * C.P_R + (x - prev) * C.P_W5
        prev = x
    return (total + s["O"] * C.P_OUT) / M


def proposal(s, case):
    """Net cost of replacing the final JSON by proposal-tool calls (the content itself is
    already paid in O). low: one extra request at the end; high: one request per claim or question."""
    n = s["claims"] + s["questions"]
    xt = s["contexts"][-1] if s["contexts"] else 0
    if n == 0:
        return 0.0
    if case == "low":
        return (xt * C.P_R + n * C.PROP_LOW["ack_tokens"] * C.P_W5) / M
    h = C.PROP_HIGH
    return n * (xt * C.P_R + h["ack_tokens"] * C.P_W5 + h["framing_out"] * C.P_OUT) / M


def d_cost(s, case):
    """Cost of one D investigation: the higher of cold and warm, plus the proposal adjustment."""
    return max(cold(s), warm(s)) + proposal(s, case)
