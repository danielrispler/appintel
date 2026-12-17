---
status: accepted
date: 2026-12-09
decided-by: the user, in "AI reasoning: pipeline or agent loop, tools, budgets and authority" (#47)
---

# AI reasoning runs as bounded investigations inside a controlled run

## Context

The literature cannot choose between a staged pipeline, a single agent loop and subagents. No study compares them on the same task and budget (`docs/research/academic-papers/hybrid-llm-static-analysis.md`, section 9). What it does show:

- **Deterministic support carries accuracy.** In RepoAudit's ablations, an LLM explorer that follows call edges function by function, without its abstraction step, fell from 78% to 40% precision. Without its validators it gave 31 more false positives.
- **A tool-using agent costs more.** For false-positive triage, an agent loop used about 4 to 14 times the tokens of one-shot prompting. It helped only with strong models.
- **Instability and prompt injection are measured problems.**

The user chose to let the model steer its own investigation, while the engine controls what must be covered, what the model may touch, and what counts as verified.

## Decision

1. **A run has controlled stages at both ends and investigations in between.**
   - Deterministic discovery runs first. Evaluation and standing derivation run last.
   - Between them, the engine runs **investigations**, each against one **objective**.
   - Within an investigation, the model chooses its strategy, its tools, their order and its follow-up questions. It may revisit earlier conclusions.
2. **The engine, not the model, fixes for every objective:**
   - the mandatory coverage;
   - the available tools and their permissions;
   - the budget;
   - the termination conditions;
   - the verification rules (decision 0002).

   An investigation is not finished until every mandatory item ends as claims with cited evidence, or as an open question.
3. **Candidates come from two sources.** Deterministic discovery proposes candidate sources, sinks and flows from extraction rules and the graph projection. Investigations add their own. Coverage never depends only on what the model thinks to investigate.
4. **The knowledge model is the memory between investigations; transcripts are not.**
   - Each investigation starts with a fresh context and reads the model through tools.
   - To revisit a conclusion, it cites new evidence, or proposes a contradiction or a withdrawal. Standing still follows decision 0002.
   - This keeps contexts short and makes each investigation replayable.
5. **No model-spawned subagents in the PoC.** The engine may run independent investigations in parallel.
6. **Tools are structured, parameterised and read-only, with two proposal tools.** Read tools work at a stated snapshot.

   | Family | Covers |
   |---|---|
   | Model | Architecture, entities, flows, schemas, dependencies, requirements, claims and evidence |
   | Code | Read a file range; search with ast-grep or text |
   | Engines | A Joern query template; SCIP where enabled |
   | Runtime | Runtime observations, where present |

   The two proposal tools: propose a claim with cited evidence; raise an open question for the user.

   No shell, network access, repository writes or free-form engine code.
7. **Budgets are configured per objective type** (tool calls, tokens, wall time), with a dollar cap per run that the user sets.
   - When a budget runs out, the objective ends as unknown with a record of what was tried.
   - Non-interactive runs use the batch API. *Corrected 2026-12-10: investigations cannot use batch; see "Amended by decision 0014".*
8. **Results are cached by what an investigation actually read.**
   - The cache key is the objective, the prompt version, the model, and the versions of everything the investigation read: unit versions, configuration, business context and the requirement pack.
   - A change to any of them invalidates the entry.
   - Caching is switched off when consistency is being measured.
9. **Prompt injection is contained mainly by authority.** Outputs are proposals only (decision 0002). Repository content and tool output are passed as marked, untrusted data. Secrets and personal values are redacted before anything is sent. Tools cannot act. The full threat model is "Threat model and sandbox" (#49).
10. **Consistency comes from structure.**
    - Outputs follow fixed schemas, and inputs are given in a fixed order.
    - Every investigation's trace (tool calls, inputs, outputs, tokens, cost) is stored.
    - The evaluation measures run-to-run differences.
    - No repeated sampling or voting in the PoC, unless the measured instability requires it.
11. **The model is chosen per objective type in configuration.** The default is a mid-tier model. There is no routing logic beyond that table.
12. **One tool layer serves three workflows.** The tool layer is exposed over MCP later, so coding agents can run the same investigations.

    | Workflow | What it does | In the PoC |
    |---|---|---|
    | Application analysis (`analyze_application`) | Analyses a whole application | Built |
    | Task analysis (`analyze_task`) | Answers before a coding change: which requirements and constraints apply to the code a planned task will touch | Accommodated, not built |
    | Change verification (`verify_changes`) | Answers after a change: which claims and requirement results a diff between snapshots affects | Accommodated, not built |

    *Status updated 2026-12-10: all three workflows are built in the PoC (decisions 0013 and 0014); see "Amended by decision 0014".*

## Amendment, 2026-12-09 (architecture review, "Overall system architecture" #16)

The user refined four rules. Where they conflict with the rules above, these win.

- **Rule 2, coverage.** Each mandatory item is reported with three separate measures:
  - **covered:** it ended as claims or as an open question;
  - **understood:** it has claims at supported or better that answer the objective;
  - **verified:** those claims reached verified.

  Full coverage is never reported as success by itself.
- **Rule 8, caching.** The read set also records every model query and code search, with its parameters and a fingerprint of its result. A cache entry is reused only when no read item changed and every recorded query and search, re-run on the new snapshot, returns the same fingerprint. New files, entities and relations therefore invalidate entries whose searches would now find them.
- **Requirement evaluation may raise objectives.** When a requirement's evaluation lacks a claim it needs, it raises an open question, and the orchestrator runs a bounded investigation for it before the result is fixed. Follow-up rounds per run are capped.
- **Rule 12, workflows.** Basic CLI versions of task analysis and change verification are candidate PoC deliverables, beside application analysis.

Objective types now include architecture understanding and business-process understanding (`docs/architecture/overview.md`, section 3).

## Amended by decision 0014 (2026-12-10)

Corrections from `docs/reviews/2026-12-10-audit-assessment.md` §4 and §5. The rules above are kept as written.

- **Rule 7, batch.** "Non-interactive runs use the batch API" does not hold for investigations.
  - **No tool loops.** The Message Batches API cannot drive a multi-turn tool loop, because each turn depends on the previous result (`docs/research/technical/claude-api-capabilities-and-cost.md` §3.5). Investigations therefore always use the ordinary Messages API.
  - **Single calls at most.** Batch is allowed only for a genuinely single-call stage, and only if one exists.
  - **Retention.** Batch is not eligible for zero data retention, and its results are kept for 29 days (same source). Any use of batch has to weigh that against the threat model.
- **Rule 12, workflows.** The table's "Accommodated, not built" is out of date. Task analysis and change verification, including change verification on a working state, are built in the PoC beside application analysis (decision 0013, kept by decision 0014; `docs/product/poc-scope.md`, "Workflows"). This replaces "candidate PoC deliverables" in the 2026-12-09 amendment.
- **Rule 8, caching** (from "Verification semantics and knowledge-model corrections", #82; details in `docs/knowledge/model.md` §7). These refine rule 8 and its 2026-12-09 amendment:
  - **Executions are grouped** by (objective, prompt version, model, target). The read set no longer groups them; it checks each execution's validity. Grouping by read set put no two executions together, so consistency could not be counted.
  - **Recorded query results are fingerprinted over natural keys,** never by line and column. Items that are new in a re-executed query are evaluated, not only treated as a cache miss.
  - **An engine result's read set is the engine's whole input file set** for the analysed component, plus its version and configuration, until "Static-analysis substrate: decide from E1 and E2" (#80) decides the engines.

## Amended by decision 0018 (2026-12-17)

- **Objectives.** Four in an application analysis: application understanding, data inventory, flows and open questions. Interpreting documents and explaining a finding run only when needed.
- **Rule 6, tools.** Five read tools and two proposal tools. Opengrep is not a model tool; the engine runs it on AI-found flows afterwards.
- **Rule 9.** An egress guard runs last on every request.
- **Rule 11.** One model for every objective; the per-objective table is not built.

## Consequences

- Cost per run varies more than in a fixed pipeline. Budgets bound it, and the evaluation reports it.
- Debugging and evaluation depend on stored traces.
- The mandatory-coverage lists per objective are design work for the knowledge model (#19) and the GDPR pack (#20). *Since decided: decisions 0005 and 0007.*
- Whether investigations beat a fixed pipeline at equal cost stays open. It is measured in the evaluation only if the budget allows.

## Considered options

- **A fixed pipeline with bounded single calls.** Rejected: the model cannot follow leads it finds.
- **A free agent with no engine-held coverage.** Rejected: its coverage depends on what the model thinks to look at, and its cost is unbounded.
- **Subagents.** Deferred: no evidence they help at this scale.
