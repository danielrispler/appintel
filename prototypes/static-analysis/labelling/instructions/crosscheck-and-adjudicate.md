# Blind cross-check and adjudication

## Blind cross-check (the other family)

You receive packets made by `kit/agree.py packets`. Each packet holds a source span, a sink span, their fields and the question. You do not see who proposed the item, its polarity, its stratum or its reasoning.

For each packet:
1. Read the code.
2. Answer with one JSON line:
   ```
   {"id", "verdict": "flow" | "no_flow" | "transformed" | "unsure", "hops": [span], "reason": "one line"}
   ```
   - `hops` lists the functions the value crosses, in order.
   - `transformed` means it arrives only hashed, pseudonymised, encrypted or truncated.

## Adjudication

The adjudicator works in a separate Claude Code session. It never builds or tunes an arm, and it never sees arm code or output.

For each row of `to_adjudicate.jsonl`:
1. Read the code.
2. Write one JSON line:
   ```
   {"id", "decision": "accept" | "reject" | "edit" | "unresolved", "label": {...} (for edit), "reasoning": "what in the code settles it"}
   ```
   - Use `unresolved` only when the code does not settle the question. Unresolved items are excluded from binary scoring and counted.
   - `reasoning` is mandatory.

Your work list is `to_adjudicate.jsonl` together with `audit_roster.jsonl`.
- **Disagreements** in `to_adjudicate.jsonl` cover missing items, attribute differences (`disagreement: "attributes"`, with the partner row attached), polarity, hops and negative kind.
- **Roster:** the roster is the seeded 20% of agreed items. Every id on it needs a decision. `finalize` refuses otherwise.
- **Escalation:** if more than 10% of a group's roster is wrong, `finalize` asks you to decide every agreed item of that group.
- **Draw conflicts:** if the draw refuses because two accepted proposals with the same endpoints disagree, or because two halves of a pair disagree, decide which item stands and reject the other.

During scoring, omissions are adjudicated blind. You receive facts or flows that are absent from the ground truth, pooled from every arm and shuffled, without the arm's name. You decide each as above. The result is a sensitivity analysis only, and the frozen labels stay primary.
