# K-stitch on Opengrep (spike #108)

Status: done, 2026-12-15. About 10 minutes of the 2-hour limit, $0, no model calls. Tuning evidence only.

## Result

**No-go for K-stitch as designed.** It confirmed one false flow, which the rule below makes a no-go whatever the recall gain. With today's rules, chaining lowers recall.

| Arm | Credited positives (of 12) | Cross-file (of 11) | False confirmations / evaluable negatives | Evaluable (of 22) |
|---|---:|---:|---:|---:|
| O1 (baseline, reproduced) | 2 | 1 | 0/10 | 22 |
| KO-rules: chaining over today's rules | 1 | 0 | 0/7 | 17 |
| **KO-anchored: chaining over anchored segments (primary)** | **4** | **3** | **1/7** | **17** |
| Direct-anchored: anchored, no chaining (control) | 5 | 4 | 1/10 | 22 |
| *Post hoc:* KO-anchored with the call site added to each path | 6 | 5 | 1/7 | 17 |
| *For reference:* K-stitch on Joern (E1) | 5 | 4 | 2/6 | 16 |

Verified by `scorer/e1.py`: `prototypes/static-analysis/results/tuning/ko-tuning.json`. Two checks on the set-up passed: O1's 22 rows and all 22 chain plans are identical to the ones E1 committed.

**What the spike learned beyond the question:**
1. **Most of the gain comes from anchoring, not chaining.** Asking Opengrep about a flow's exact two ends, with no chaining, goes from 2 to 5 of 12. O1's rules miss these flows mainly because no rule matches the source.
2. **The false confirmation also comes from anchoring, not chaining.** It is a flow inside one function, so it has no call to chain over, and the control makes the same error.
3. **O1's 0/10 false confirmations say less than they seem to.** For 7 of the 10 negatives, no O1 finding starts on the source's line, so O1 may never have tested those flows.

## Causes, per candidate

| Candidates | What happened | Cause |
|---|---|---|
| E1-T-013 (N2 negative), confirmed by both anchored arms and by Joern | An email is sent to `fetch`; the response holds a provider-issued ID; the ID goes into a second `fetch`. The trace runs through all of it (`server/lib/newsletter.ts` 28 → 59 → 60 → 77 → 78 → 81) | Verified: Opengrep carries taint through a call it has no source for, so an external service's *response* counts as the value sent to it |
| E1-T-009, gained only by chaining | `billingService.createCustomer(user.email, …)` | The Oxc call edge reaches the implementation. Inferred: Opengrep cannot, because the service comes from a factory and is typed by an interface |
| E1-T-014, E1-T-015, confirmed by chaining but not credited | The flow is right; the path is scored invalid | Verified: `kstitch.py` joins argument to parameter without recording the call between them. With the call site added, both are credited. E1's Joern run lost the same two |
| E1-T-002, E1-T-004 (positives) and E1-T-007, E1-T-016, E1-T-020 (negatives), unknown to chaining | No chain is searched | Verified: arm X lists no unique enclosing definition for the source or sink, so there is no function to start from. The control credits both positives |
| E1-T-006, E1-T-010, E1-T-011, missed by every arm | Values passed as JSX props | Verified for chaining: the plans hold no chain, since JSX element use is not a call edge. Why the control misses them was not looked into |
| E1-T-017, missed | `db.user.update(id, dbUser)` into a Prisma call | Verified on synthetic code: Opengrep 2.1.0 does not analyse an arrow function held in an object in a class field (`class S { user = { update: async (…) => … } }`) |
| E1-T-021 (N1 negative), rejected here but confirmed by Joern | Same class-field shape | Inferred: rejected because of that blind spot, not because the arm told the values apart |

## Recommendation

1. **Do not open a K-stitch integration ticket.** Flow confirmation stays as it is: O1's rules, and an unconfirmed flow stays unknown.
2. **Proposal, for the owner to decide: a separate spike on anchored confirmation.** *Approved and run the same day (#190): no-go, 7 of 28 fresh negatives falsely confirmed (`exact-position-rules-on-opengrep.md`).* It is the cheaper lever, since it needs one generated rule per candidate and no chain search. Before it could raise any claim's standing it needs two things: a general rule that an external call's response is not the value sent, and negatives on code that was not used here. Fixing E1-T-013 and re-scoring these 22 candidates would prove nothing.
3. **Revisit chaining only on top of that.** Chaining adds three flows that anchoring alone misses (E1-T-009, E1-T-014, E1-T-015), all calls on a service object. Together the two reach 8 of 12 here, with the same one false confirmation (post hoc).

## Limits and remaining uncertainty

- 22 candidates from two repositories, the ones O1's rules were written on. One negative is 10 to 14 points of false confirmation rate. No interval here separates the arms.
- The rows marked post hoc were worked out after the labels were opened. They explain the result and do not support a go.
- The call edges are E2 arm X's committed output, not the product extractor's current output.
- Anchored scans took 1.8 and 3.5 s on codu and 0.6 and 1.1 s on sea-notes, against 59.9 and 64.6 s and 2.1 and 8.2 s for O1's rules (two runs; O1 always ran first, so a warm file cache may flatter the anchored scans). Memory was not measured.
- A second full run, with the commands below, gave identical rows, segments and scores.

## How an anchored rule works

Opengrep rules match patterns, not positions. A `pattern-regex` of the form `\A(?:[^\n]*\n){line-1}[^\n]{column-1}\K<the span's text>` matches exactly one span, because `\K` drops everything before it from the match. Columns count characters, as E1's spans do. `arms/e1/ko/test_anchor.py` checks this on 13 synthetic cases covering parameters, shorthand properties, object and template arguments, non-ASCII text, a sanitised value and two wrong-argument negatives.

## Re-run

From `prototypes/static-analysis/`, with the E1 tuning inputs (`$T`) and the pinned Opengrep 2.1.0 (`$OG`, SHA-256 `0beb6012…19bdd`). The run needs no network. Its wrapper below keeps the corpus read-only; the first run used Claude Code's command sandbox instead, because macOS sandboxes do not nest.

```sh
W=$(cd "$(mktemp -d)" && pwd -P)
python3 -IB arms/e1/ko/test_anchor.py "$OG"
sandbox-exec -D "SCRATCH=$W" -f arms/e1/prerun.sb \
  python3 -IB arms/e1/ko/run.py "$T/corpus" "$T/candidates_tuning.jsonl" raw/X "$W/run" "$OG"
python3 -IB arms/e1/ko/posthoc.py raw/X "$W/run"
python3 -IB arms/e1/ko/score.py "$T" "$W/run" "$W/ko-tuning.json"
```

Raw rows, segment answers and timings: `prototypes/static-analysis/raw/KO/`. Opengrep is LGPL-2.1 and runs as a separate executable, as before.

## Bounds, written before any run

Written 2026-12-15, before any engine run or any look at a segment result.

**Decision it resolves.** Decision 0015 §3 and accepted risk 2: does AppIntel add K-stitch (Opengrep segments chained over Oxc's resolved call edges) to flow confirmation, yes or no? The issue asks for a go/no-go "for M2". M2 has closed, so the answer applies to whether an integration ticket is worth opening at all.

**Question.** On the 22 E1 tuning candidates, does chaining Opengrep segments raise credited positives without raising false confirmations, compared with O1 alone (2/12 credited, 1/11 cross-file, 0/10 false confirmations)?

**Rule, fixed in advance.**

| Outcome on the 22 tuning candidates | Answer |
|---|---|
| At least 2 more credited cross-file positives than O1 (the increment in `config/e1.json`) and 0 false confirmations | go: open an integration ticket |
| Any false confirmation | no-go as designed, whatever the recall gain; name the cause |
| Fewer than 2 more credited cross-file positives and 0 false confirmations | no-go: the lever does not work on this engine; name where chains break |

A go is provisional: the tuning set was used to write O1's rules, and it is small.

**Stop condition.** Stop at the first of:
1. all 22 candidates are scored by `scorer/e1.py` and each candidate whose outcome differs from O1's, and each missed positive, has a named cause;
2. a result that already settles the rule and cannot be reversed by the remaining work;
3. a limit below is reached. Then the result is reported as partial.

No tuning round follows the scored run: rules, generator and bounds are not adjusted to improve the score. Fixing a defect in the spike's own adapter is allowed and is recorded.

**Limits.**
- At most 2 hours of wall time, from 11:13 to 13:13 IST.
- No paid API calls and no model calls of any kind: the engine, the generator and the scorer are local.
- Development corpus only: codu and sea-notes, the E1 tuning repositories. No held-out candidate set, and nothing from the private evaluation.
- No change to `crates/`. Spike code goes under `prototypes/static-analysis/`.

### Arms, also written before any run

The chain plans are the ones the Joern arm used: `methods/e1/kstitch.py` over the committed arm X output (`raw/X/`), 40 segment queries over the 22 candidates. Reading those plans (they are label-blind) showed that most segments start at a function parameter, which O1's pattern rules do not match as a source. So there are two ways to ask Opengrep about a segment, and one control:

| Arm | What runs | Role |
|---|---|---|
| KO-rules | O1's frozen rules, unchanged; their findings filtered to each segment's two spans | What the product gets with today's rules |
| **KO-anchored** | One generated taint rule per segment, whose source and sink match only the segment's two locations; O1's sanitizer catalogue | **Primary: the decision rule applies to this arm** |
| Direct-anchored | The same generated rule for the candidate's own two ends, with no chaining | Control: separates what chaining adds from what anchoring adds |

If Direct-anchored gains as much as KO-anchored, chaining is not the lever, and the answer for K-stitch is no-go with that reason.
