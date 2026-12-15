---
status: accepted (provisional, reversible)
date: 2026-12-10
decided-by: the owner, instruction of 2026-12-10 ("start building"), on the evidence below; recommendation by the planning agent
---

# Provisional stack: Rust, SQLite with a petgraph projection, Oxc, Opengrep; experiments stopped; build first

The pre-implementation experiments (decision 0014) were consuming disproportionate time and subscription usage. The owner accepts calculated technical risk and reversible, provisional technology decisions, and asked to stop experimenting and start building. This decision takes the stack decisions that decision 0014 reopened. It uses the evidence already measured, and moves every remaining technology question into a focused implementation spike.

Depth, verification quality, security boundaries and all three workflows are unchanged (decision 0014 §2).

## Evidence used, and its limits

**None of these results had their post-run independent review (R2/R3), and E1/E2 never ran on held-out code.** Each experiment was stopped on the owner's instruction. Raw outputs and scorer outputs are committed under `prototypes/`.

| Experiment | State when stopped | Result used |
|---|---|---|
| **E3 storage** (`prototypes/storage-bench/results-e3/`, `e3-analyze.py`) | All counted runs at size L and on Cal.com were valid. `migrate-L` was stopped after the transfer and the 19 table digests, with 54 of 464 read-equivalence checks passed. The NORMAL information run was not run | Both candidates pass every gate. The scorecard gives SQLite (synchronous=FULL, WAL) 70 and PostgreSQL 40, a clear outcome under the protocol's missing-evidence rule (N6 missing for SQLite). SQLite leads on install, supply chain, lifecycle and maintenance, and the two tie on recovery. PostgreSQL leads only on local performance (N7). SQLite's N7 deficits are Q7 run diff, small commits, the D2 reader and the CLI retained-process paths. The SQLite→PostgreSQL transfer at L took 11.6 s, with identical table digests |
| **E2 TypeScript extraction** (`prototypes/static-analysis/results/e2-*-tuning.json`) | Tuning repositories only (codu, sea-notes: 576 facts) | Oxc alone (X): precision 100% on every class except outbound calls (17/20, three tRPC calls that Amendment A2 records as a probable label gap). Recall 93–100% (cross-file call edges 56/60, ORM sites 117/121). tree-sitter (T) was close. TX gained four ORM sites. X+C6 (TypeScript 6 checker filling unresolved fields) filled 42 of 4,753 fields and gained three cross-file edges. The TypeScript 7.1 RC native API was driven from a Go client without Node (spike) |
| **E1 dataflow confirmation** (`prototypes/static-analysis/results/tuning/`) | Tuning candidates only: 22 (12 positive, 10 negative) | Opengrep O1: 2/12 positives credited, **0/10 false confirmations**, 22/22 evaluable; 55 s cold, 2.1 GB peak. Joern J1: 2/12, **3/8 false confirmations**, 19/22 evaluable; 15 s cold, 1.2 GB; needs a JVM and a patched file selection. K-stitch (J1 segments chained over Oxc call edges): 5/12, cross-file 4/11, 2/6 false confirmations. The def-use control C0: 1/12, 2/10 |
| **E5 investigation cost** (`prototypes/investigation-cost/results/preliminary-2026-12-10.json`) | 16 of 30 planned runs, all valid. The protocol's own rule reports insufficient evidence (no repository-2 medium GDPR and TASK runs) | One bounded investigation costs D an estimated $0.22–1.18 (median $0.38 at the low bound, $0.85 at the high bound), and lasts 46–138 s. 333 of 341 answers carried evidence |

## Decision

1. **Storage: SQLite in WAL mode with synchronous=FULL, plus the in-memory petgraph projection.** This supersedes the PostgreSQL half of decision 0001. The projection half and its four fixes stand.
   - One embedded file in AppIntel's data folder, outside every analysed repository (decision 0008). There is no database server to install, start or stop.
   - **Storage sits behind a store interface** (the repository layer the knowledge model already implies). Schema and queries are kept portable: plain SQL, no SQLite-only features in the knowledge schema without a recorded reason.
   - **The long-term path is PostgreSQL for a hosted or multi-user mode.** E3 measured the move: the full L store transferred in 11.6 s with identical content. The migration is a tool, not a redesign.
2. **TypeScript extraction: Oxc (parser, semantic analysis, resolver) is the single structural extractor**, ported from E2's arm X. This amends decisions 0003 and 0010. tree-sitter is not used for TypeScript in the PoC. The Tier-2 generic extractor remains deferred (decision 0014).
   - **Type-checker complement:** the extractor emits `unresolved` for any key field it cannot settle, and a checker may fill it through a fill-unresolved interface that never adds, removes or overrides facts (E2's merge rule). No checker ships in the first milestone. The candidates are the TypeScript 7.1 native API (no Node; currently a release candidate, driven through internal RPCs) and the TypeScript 6 compiler API (stable; needs Node). The choice is an implementation spike, made when unresolved fields matter on a real subject.
3. **Dataflow confirmation: Opengrep (v2.1.0, interfile taint, our own rules) in place of Joern.** This amends decisions 0003 and 0008.
   - Grounds: 0 false confirmations against Joern's 3 of 8, a single native binary instead of a JVM, and no patched file selection. Recall was equal (2/12) and low for both.
     *Qualified 2026-12-15 (#190): the 0 false confirmations rest largely on silence. On 28 further negatives no O1 finding starts at the source, and the same engine asked about those exact flows confirmed 7. The choice of Opengrep stands (`docs/prototypes/exact-position-rules-on-opengrep.md`).*
   - **What a confirmation establishes:** an Opengrep trace anchored at both endpoints is a deterministic engine observation that raises a candidate flow's standing under decision 0002. It is never a verified fact on its own. **Absence of a confirmation means unknown, never no flow** (decision 0006: incomplete path analysis keeps its uncertainty).
   - **Recall is the accepted weakness.** The recall lever is K-stitch: chaining engine segments over Oxc's resolved call edges, which raised Joern's credited positives on tuning from 2 to 5 of 12. It becomes an implementation spike on Opengrep.
     *Spike result 2026-12-15 (#108): no-go. On Opengrep it credited 4 of 12 with 1 false confirmation, and anchoring without chaining credited 5. Confirmation is unchanged (`docs/prototypes/kstitch-on-opengrep.md`).*
   - Opengrep is LGPL-2.1, run as a separate executable. Its upstream rule sets carry restrictive licences, so all rules are ours.
   - **Joern is not removed from the architecture.** It stays a possible engine behind the same engine-adapter interface, and is not built in the PoC.
4. **Sandbox: E4 is folded into the first milestone.** The engine that needs the macOS `sandbox-exec` boundary is now Opengrep (no network, analysed repository read-only, writes confined to scratch). The experiments ran every arm under such profiles. Decision 0008's boundary and its security tests are unchanged, apart from Joern becoming Opengrep.
5. **Budget and run plan (#112), provisional.** The per-investigation estimates above bound the D configuration's evaluation spend. The private application's size, the number of investigations per run and whether the C_api arm fits are set when the evaluation dataset is specified (M0), from these numbers. Every paid stage still needs the owner's explicit approval.
   *Amended 2026-12-11 (decision 0016, #174): this item pointed to the closed #84; it now points to #112, whose figures are set in `docs/evaluation/sizing-and-run-plan.md`.*
6. **Build first.** The experiments end here. The E1/E2 held-out ground truth is preserved as it stands (tuning final; ecommerce-platform and chadnext labelled by two families and cross-checked; skateshop single-family; nothing adjudicated or frozen). It is not completed. The corpus stays the development set and the exclusion list for the evaluation dataset (decision 0014).
7. **The roadmap starts with implementation.** This amends decision 0013 §6 and 0014 §9.
   - The **first milestone is M1, a deterministic walking skeleton** (below).
   - **M0 (the private evaluation application and its frozen dataset) moves from "before implementation" to "before AI-layer tuning" (before M4).** Its contamination guard is unchanged: implementers and prompt work never see the evaluation application or its labels until it is frozen, and the development corpus is its exclusion list. *Amended 2026-12-11 (decision 0016): the guard lasts until final scoring of the evaluation runs, not only until the freeze.*
   - Each later technology question is an implementation spike with a stated question, a time box and an exit, not a research cycle.

## First milestone (M1): deterministic walking skeleton

`appintel analyze --deterministic-only` runs on a development-corpus repository (codu). It extracts structural facts with Oxc and stores them, with their evidence, in SQLite. It confirms candidate flows with Opengrep under the sandbox, materialises claims with origin and standing, and exports them as JSON.

- **Includes:**
  - the workspace and CLI;
  - the environment manager (pinned Opengrep with its checksum);
  - trusted configuration and the store outside the analysed repository;
  - the SQLite schema behind the store interface;
  - the petgraph projection;
  - the Oxc extractor ported from arm X with its tests;
  - the Opengrep engine adapter with anchored queries;
  - the `sandbox-exec` profile;
  - the claim and evidence records (decisions 0002, 0005, 0006).
- **Exit:**
  - security tests 1 to 3, 8 and 10 to 13 pass. Tests 10, 12 and 13 move here from M2 because the engine adapter and locators are now in M1;
  - E2's tuning facts are reproduced by the ported extractor within its tuning scores;
  - every stored claim traces to evidence;
  - a second run on an unchanged repository reuses its results.

## Accepted risks

1. **Unreviewed, tuning-only evidence.** E1/E2 never ran on held-out code and had no R2. Tuning scores may be optimistic, and rule overfitting to two repositories is possible. *Response:* M1/M2 report extraction and confirmation quality on a further development-corpus repository before the evaluation dataset is built.
2. **Low dataflow recall.** Opengrep credited 2 of 12 tuning positives. Path-based GDPR results (transfers, recipients) will often stay unknown. *Response:* claims keep their uncertainty (never "no flow"), and the K-stitch spike is the recall lever. *The spike was a no-go (2026-12-15, #108), and so were exact-position rules (#190), so this risk stands with no lever in place.* **Raised to a major PoC risk on 2026-12-15 (owner).** Opengrep experiments stop for now, the engine and the verification rules stay as they are, and M4 measures whether evidence-backed investigations make up for the missing flows (#193, `docs/evaluation/m4-flow-recall-measurement.md`).
3. **SQLite local-performance deficits** (Q7 run diff, small commits, D2 concurrent reader, CLI retained process). *Response:* acceptable for a single-user local CLI. The store interface keeps PostgreSQL reachable.
4. **The TypeScript 7.1 native API is a release candidate** used through internal RPCs. *Response:* no checker in M1. TypeScript 6 on Node remains the stable fallback.
5. **Preliminary cost estimates** rest on 16 runs on two repositories through subscription Claude Code as a proxy for D, with its stated biases. *Response:* re-estimate at M4 before any paid stage.
6. **Opengrep's interfile mode is young** (since v2.0.0, 2026-11-13). Version 2.1.0 is pinned, and six Lambda files were omitted from its interfile graph on codu. *Response:* coverage is reported per run, and an omitted file lowers coverage instead of passing silently.

## Considered options

- **Finish E1/E2 held-out ground truth and E5 before deciding.** Rejected by the owner: hours more of subscription use and wall time for decisions that are reversible behind interfaces.
- **PostgreSQL (decision 0001 as written).** Rejected for the PoC: it lost E3's scorecard on install, lifecycle and maintenance. It remains the hosted-mode target behind the store interface.
- **Joern.** Rejected for the PoC: it had more false confirmations, needs a JVM and a patched file selection, and recall was no better. It is kept behind the engine-adapter interface.
- **TX or X+C6 in the first milestone.** Rejected: the gains on tuning were marginal (four ORM sites; three cross-file edges) against an extra parser or a Node runtime.

## Consequences

- **Amendment notes:** decisions 0001, 0003, 0008, 0010, 0013 and 0014 carry a dated note pointing here.
- **Documents updated:**
  - the architecture overview;
  - the extractor and language-coverage note;
  - the threat model's engine references;
  - the PoC scope roadmap;
  - the canvas.
- **Experiment records:** each experiment record carries a "Stopped" section with what ran and what did not.
- **Map tickets:**
  - **Closed:** E1 to E5, the corpus ticket, and the storage, substrate and budget decisions.
  - **Spikes:** E4 becomes part of M1. The checker choice and K-stitch on Opengrep become implementation spikes.
- **The implementation backlog** is created from M1.
