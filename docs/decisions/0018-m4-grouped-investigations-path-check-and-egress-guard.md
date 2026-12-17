---
status: accepted
date: 2026-12-17
decided-by: the owner, in the M4 grilling session of 2026-12-17 (#113)
---

# M4: four grouped objectives, a non-AI path check for AI-found flows, and an egress guard on every request

**Amends** decision 0004 (rules 6, 9 and 11, and the objective list), decision 0008 (egress) and `docs/evaluation/m4-flow-recall-measurement.md`. Everything else in them stands: AI never verifies, the engine fixes coverage, tools, budget and checks, and the contamination guard lasts until final scoring.

## Context

- At E5's upper bound the budget pays for about two to four investigations per application analysis (`docs/evaluation/sizing-and-run-plan.md` §4), and `poc-scope.md` listed seven objectives.
- No requirement check reads a flow claim, and log calls are not candidate sinks, so finding more flows would change no result (verified 2026-12-17: `crates/pack/src/security.rs`, `candidates` in `crates/appintel/src/analysis.rs`).
- Only an anchored Opengrep trace raises a flow to supported, and Opengrep credits 1 of 53 development flows (#190).
- From M4 the model reads source text. The redactor of M2 leaves `my.token` in `https://my.token/rest@host.example/a`, `canaryuser` in `https://canaryuser#x:pw@host.example/a`, and all of `postgres://app:hunter2@localhost:5432/app` (verified 2026-12-17 by running it).

## Decisions

1. **Scope.** M4 is the AI layer of application analysis. Task analysis, change verification, the A and C harness and C_api are M5.
2. **Four objectives:** application understanding (architecture and business processes), data inventory, flows, and open questions. Interpreting documents runs only when documents are supplied. Explaining a finding runs only on request.
3. **A path check may raise an AI-found flow to supported.** The model cites each step, and Oxc must prove that each step joins the next. It has three answers:
   - **unchanged:** every step carries the same value, tracked by field and by assignment;
   - **transformed:** every step joins, through named operations from a closed list. A hash, encryption or truncation is never reported as the original arriving;
   - **unproven:** everything else. The flow stays proposed.

   It ships only if a time-boxed spike passes its gate: on a small sealed set it has not seen, no false confirmation and at least half of the positives proven. If it fails, M4 goes ahead without it. The set never overlaps #193's 94 flows, which stay unopened.
4. **Flows reach one requirement check:** requirement 12, no personal data in logs. Log calls become sinks. Personal data that arrives unchanged or only reformatted is violated. Hashed, encrypted or truncated data needs review.
5. **Other AI claims stay proposed,** unless an existing non-AI check confirms that exact claim.
6. **The flows objective covers sinks, not candidates,** ranked by risk and requirement relevance and investigated in groups of related sinks. A group saves budget only: a claim covers the sinks it cites, and the group's other sinks are listed as not examined.
7. **An egress guard runs on every outgoing request, last.** No host bypasses it:
   - credentials before a host are removed, and the host is kept;
   - literal query values, fragments and secret-like path segments are redacted on every host, known ones included;
   - a URL with an `@` after its authority is withheld, unless its host is on a compiled list of public hosts and the rest does not look like a password and a host;
   - a host known only from such a URL is withheld from the model wherever it is stored.

   The local store and the report keep the host. #202's remainder is therefore **not** accepted for egress.
8. **Spending cap.** Trusted configuration sets a cap per run ($4 by default). A repository can only lower it. The worst case of each request is reserved before it is sent. What the cap leaves undone is reported as incomplete coverage.
9. **Five read tools and two proposal tools.** Opengrep is not a model tool: the engine runs it on AI-found flows afterwards.
10. **One model for every objective,** the same for A, C and D. The per-objective table of 0004 rule 11 is not built.
11. **Subscription results are preliminary.** #193's outcome is final only after D's own client has run with the same frozen prompts and checks, in a paid stage with its own approval. Without it, #193 stays "preliminary, D not measured" and M6 does not start.

## Considered options

- **No path check; measure first.** Rejected: "Makes up for it" would be unreachable, and the 94 flows can be scored only once per task.
- **The 28 negatives of #190 as the path check's gate.** Rejected: it would spend #193's unseen negatives.
- **A known-host list that exempts URLs from redaction.** Rejected by the owner: a known host can still carry credentials or personal values.
- **Accepting #202's remainder.** Rejected by the owner.

## Consequences

- A small sealed set is a screen, not proof: 0 false confirmations on 20 negatives leaves a 95% upper bound near 14%. #193 tests the check again on 28 other negatives, and its Unsafe row still applies.
- "Understood" will often be low, because AI interpretations stay proposed.
- The extractor gains log call sites and a mark on ambiguous hosts, so stored runs need a new analysis before AI may use them.
- The pinned evaluation model is recorded in the private MANIFEST. The owner confirms its ID before prompts are frozen.
