---
status: accepted
date: 2026-12-10
decided-by: the user, in "Independent review findings: assessment and revised PoC scope" (#73), after the assessment in `docs/reviews/2026-12-10-audit-assessment.md`
---

# After the independent audit: a narrower PoC of the same depth, decisions 0001 and 0003 reopened, pre-registered experiments

An independent audit of the plan (2026-12-09) was checked finding by finding against the repository. About two thirds of its findings held. Several were overstated or wrong, and the verification found further defects of similar weight. The assessment is `docs/reviews/2026-12-10-audit-assessment.md`.

The owner's principle for every change below: **reduce breadth, not depth or engineering quality.** The PoC is a narrow but deep proof of the core architecture, not a disposable prototype or a shallow scanner.

## Decision

1. **The PoC is narrower.** This amends decisions 0007, 0010 and 0013.
   - **Language:** TypeScript and JavaScript only, analysed deeply.
   - **Frameworks:** Next.js App Router including server actions, Express, Prisma and Drizzle.
   - **Deferred:** Go, Tier-2 generic extraction and other languages. The extractor interface and support levels stay.
   - **Platform:** macOS only.
   - **Runtime observation:** the OTLP adapter and the runtime fixtures leave the PoC. The runtime-observation origin stays in the model.
   - **GDPR:** five requirements of the thirteen, evaluated in depth with their facets. They are:
     - Art. 17 erasure;
     - Art. 32(1) security signals;
     - Arts. 44 to 46 and 49 transfers;
     - Arts. 13 and 14 recipients;
     - Art. 5(1)(e) storage limitation.

     This mixes bounded-inventory obligations with path and absence obligations, and covers all three facets. The final set is confirmed when the pack is amended.
2. **Depth is preserved.** Every one of these stays:
   - the extensible Rust architecture and the knowledge model;
   - business context with declarations, approval and proposals;
   - bounded AI investigations, verification, and the four human decisions;
   - incremental analysis, including query re-execution, which is corrected rather than replaced by file-hash invalidation;
   - all three workflows;
   - the sandbox seam.
3. **Decision 0001 is reopened.** No database is chosen in advance. The corrected benchmark E3 informs the decision. It weighs local performance, installation complexity, reliability, concurrency, maintenance and future migration cost, and must not optimise for the PoC alone. The petgraph projection half stands, with its four fixes.
4. **Decisions 0003 and 0010 are reopened for the TypeScript substrate and dataflow engine.** Experiments E1 and E2 inform them. Rules:
   - mature reusable engines are preferred over our own semantic or dataflow engine;
   - complementary combinations of Oxc, tree-sitter, the TypeScript compiler API, Joern and Opengrep are evaluated, and no single engine has to win everything;
   - what each analysis method establishes, and its limits, is defined. A low false-confirmation rate does not make an engine result verified evidence.
5. **Verification semantics are corrected before the dataset is frozen.**
   - Results over bounded, enumerated inventories may be coverage-qualified. Incomplete path analysis and broad absence claims keep their uncertainty.
   - Coverage is inseparable from the reported result.
   - Also resolved before the freeze:
     - standing-to-result rules;
     - condition semantics;
     - natural keys;
     - execution grouping;
     - the inconsistencies in document evidence.
6. **Evaluation is corrected.**
   - The OTel demo leaves headline evaluation, and its committed labels are quarantined.
   - The primary subject is a private, multi-component TypeScript application. It must be realistic, with cross-service flows, external integrations and meaningful business processes.
   - Claude Code (configuration C) stays the primary baseline. A limited C_api attribution arm is added, subject to budget approval.
   - The rules, the contamination risks and the statistical limits confirmed in review are corrected.
7. **Experiments are pre-registered.**
   - **Approved:** E1 (dataflow confirmation), E2 (TypeScript extraction), E3 (corrected storage benchmark) and E5 (investigation cost). E4 (macOS sandbox) runs only if the chosen engines need it.
   - **Before running:** each experiment defines its hypotheses, datasets, ground truth, metrics, decision criteria and stopping conditions, and an independent review checks the protocol and the benchmark code.
   - **After running:** raw results are verified against the reported conclusions.
   - **Case coverage:** positive, negative, held-out and cross-component cases are included where relevant.
   - **Discipline:** independent experiments run in parallel, and each stops once its evidence suffices. This is not a new research phase.
   - **Cost:** the experiments spend no API credits.
8. **Corrections are recorded, never overwritten.** Original research and decisions stay. Each correction is a dated amendment or supersession note.
9. **Still not authorised:** M0 dataset construction, product implementation and paid API usage. After the experiments, the measured results and the recommended final decisions return to the owner. The architecture and canvas are updated once those decisions are made. A targeted independent review then covers the amendments only.

## Refinements raised while recording (2026-12-10)

- **The private application's size is set from E5's measurements.** "Too large to fit in a coding agent's context" is not the criterion: current windows hold large codebases, and D's cost grows with size against a $99 budget. The application must be large and connected enough that incremental reuse and cross-component reasoning matter.
- **The E1/E2 corpus becomes the development set.** It consists of public Next.js, Prisma, Drizzle and Express repositories. juice-shop stays for Express only, because it lacks the new stack. The corpus is recorded as an exclusion list for the evaluation dataset, so the experiments cannot contaminate the held-out patterns.
- **E5 makes no API calls**, not even token counting, which needs an API key. It uses subscription Claude Code headless as a proxy for D's own loop, and its biases are stated.
- **The TypeScript compiler API brings a Node runtime into a Rust product.** E2 weighs this against tsgo, a native binary.

## Considered options

- **The audit's scope cut as proposed.** Partly rejected. These parts would have reduced depth:
  - deferring query re-execution, which would make inventory questions unsound after a change;
  - treating Technical facets as violation detectors;
  - replacing business context with a static profile;
  - deferring the OS sandbox entirely;
  - dropping the OTel demo without adding a multi-component subject.
- **SQLite chosen on the audit's evidence.** Rejected for now: the evidence came from a benchmark with confirmed bugs, and the owner weighs long-term migration cost. E3 decides.
- **Opengrep in place of Joern on paper.** Rejected: its interfile taint was four weeks old and has never been measured. E1 decides.
- **Configuration C replaced by an ablation of AppIntel's own loop.** Rejected, as in decision 0009: C answers the product question. C_api is added for attribution only.
- **Repeating every evaluation cell three times.** Rejected as unaffordable. The tolerance becomes max(5 points, 2 items), and the private application keeps its three runs.

## Consequences

- **Amendment notes added:** decisions 0001, 0003, 0007, 0008, 0009, 0010, 0012 and 0013 now carry a note pointing here.
- **Remediation tickets:** the map holds them, from "Static-analysis corpus and ground truth for E1 and E2" to "Amended architecture, canvas and the targeted review package". The storage and static-analysis decisions are taken with the owner once their experiments report.

## Amended by decision 0015 (2026-12-10)

[Decision 0015](0015-provisional-stack-and-build-first.md) stops the pre-implementation experiments and takes the provisional stack and budget decisions on the available evidence. E4 is folded into M1.
M1 starts the roadmap, with the remaining technology questions handled as implementation spikes.
