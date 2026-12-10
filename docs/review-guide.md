# Review guide

> **Under audit remediation (2026-12-10, decision 0014).**
> - **What changed:** an independent audit was checked finding by finding, and the plan is being corrected. The PoC is narrower: TypeScript only, macOS only, five GDPR requirements and no runtime observation. Decisions 0001 and 0003 are reopened.
> - **Where to read it:** the assessment is [reviews/2026-12-10-audit-assessment.md](reviews/2026-12-10-audit-assessment.md). Documents below may carry dated correction notes.
> - **Next:** an entry point for reviewing the amendments only will be added by "Amended architecture, canvas and the targeted review package" (#87). The guide below is kept as written on 2026-12-09.

This is the entry point for an independent architecture review of AppIntel's planning, as of 2026-12-09.

Everything here is a plan. There is no product code; the only code is throwaway experiment code under `prototypes/`. The full catalogue of documents is [INDEX.md](INDEX.md), and the planning history is the Wayfinder map, [issue #1](https://github.com/danielrispler/appintel/issues/1). Each closed ticket there holds its question rounds and the owner's answers.

## Reading order (about two to three hours)

1. **What and why.** [README](../README.md), then the map's Destination and Notes in issue #1.
2. **The whole system.** [architecture/overview.md](architecture/overview.md): Mermaid diagrams of context, components, dataflow, the investigation loop, standing, lifecycle and deployment. The same picture is in [architecture/appintel.excalidraw](architecture/appintel.excalidraw), open it at excalidraw.com.
3. **The decisions.** [decisions/](decisions/), 0001 to 0013, each with its considered options. They are short, so read all of them.
4. **The designs behind them:**
   - [knowledge/model.md](knowledge/model.md): entities, identity, flows, accumulation (0005).
   - [knowledge/verification.md](knowledge/verification.md): methods, combinators, confidence, human decisions, retention (0006).
   - [requirements/gdpr-pack.md](requirements/gdpr-pack.md): the 13-requirement slice, facets, transfers (0007). Its legal content is an unreviewed draft.
   - [knowledge/business-context.md](knowledge/business-context.md): declarations, proposals, approval (0011).
   - [architecture/extractors-and-language-coverage.md](architecture/extractors-and-language-coverage.md): extractors and support levels (0010).
   - [architecture/threat-model.md](architecture/threat-model.md): the security model and the security tests, seventeen since #85 (0008, amended by 0014).
5. **How success is judged.**
   - [evaluation/method.md](evaluation/method.md): subjects, ground truth, configurations A to D (0009).
   - [evaluation/acceptance-criteria.md](evaluation/acceptance-criteria.md): gates, floors, routes, outcomes, the run plan (0012).
6. **What gets built, and in what order.** [product/poc-scope.md](product/poc-scope.md): scope, definition of done, cost, roadmap M0 to M6 (0013).

## Evidence: research and experiments

- **Research** (agent-written drafts that follow a ten-point standard, with each finding marked verified, vendor claim, assumption or proposal): [research/](research/), listed with one line each in [INDEX.md](INDEX.md#research).
- **Experiments**, with code, data and results:

| Experiment | Code | Results | Fed |
|---|---|---|---|
| Storage: eight candidates on defined workloads, synthetic data and real Cal.com and Sentry data | `prototypes/storage-bench/` (`DESIGN.md`, `NOTES.md`, `results/`) | [prototypes/storage-benchmark-results.md](prototypes/storage-benchmark-results.md) | 0001 |
| Structural extraction: our own tree-sitter extraction compared with Graphify | `prototypes/structural-extraction/` (`README.md`, `results/`, reference labels) | [research/technical/graphify-versus-direct-tree-sitter.md](research/technical/graphify-versus-direct-tree-sitter.md) | 0003 |
| Joern: 29 hand-labelled personal-data flows in juice-shop and the OTel demo | `prototypes/joern-flows/` (`README.md`, `labelled-flows.tsv`, queries) | [research/technical/joern-on-representative-repositories.md](research/technical/joern-on-representative-repositories.md) | 0003 |
| Repository scale and history shape of five real repositories | (measurement scripts described in the document) | [research/technical/real-repository-scale-measurements.md](research/technical/real-repository-scale-measurements.md) | 0001, 0005 |
| What runtime observation adds | (described in the document) | [research/technical/runtime-observation-what-it-adds.md](research/technical/runtime-observation-what-it-adds.md) | architecture, 0009 |

## Where review would add the most

These are the plan's least-tested assumptions. Each is recorded in the document named.

| Assumption | Where | Status |
|---|---|---|
| A structured engine (D) beats a strong coding agent with the same tools (C) by a measurable margin | 0012 | The central hypothesis, with a kill rule that falls back to "Claude with tools" |
| Unit costs: about $4 per application analysis on a mid-tier model | acceptance criteria §8 | Estimated, replaced by the pilot |
| Joern handles Next.js TSX and server actions | 0010 §5 | Untested. Complement first, then partial support |
| Running baselines on a subscription is within "ordinary, individual usage" | 0012 §1 | Interpretation of published terms. Falls back to API credits |
| The same model gives equivalent results through the subscription and the API | 0012 §2 | Assumed, not tested |
| Cross-family model labels plus deterministic validation give trustworthy ground truth | 0009, 0013 §5 | Mitigated: headline numbers rest on constructed facts |
| macOS `sandbox-exec` remains usable, and nested sandboxes are handled by failing closed | 0008 | Deprecated but shipped. Nesting untested on macOS |
| Single runs per cell with 10-point margins are informative | 0012 §9 | Statistical significance is explicitly not claimed |
| The GDPR slice's legal readings | gdpr-pack.md | Unreviewed draft. Legal accuracy is not part of the PoC outcome |

## Conventions

- **Terms** are defined in [GLOSSARY.md](../GLOSSARY.md). Words like "verified", "standing", "facet", "basis" and "configuration" have precise meanings there.
- **Status values** in [INDEX.md](INDEX.md): draft, proposed, accepted, superseded.
- **Superseded decisions** are amended in place with a dated section, never silently overwritten.
