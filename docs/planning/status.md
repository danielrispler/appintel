# Planning status

Updated 2026-12-08.

## Phase

Architecture and product definition. No product code. Implementation needs the user's explicit approval after the planning destination is reached.

## Where we are

The Wayfinder map is charted: [issue #1](https://github.com/danielrispler/appintel/issues/1). The destination and the standing notes agreed with the user are in its body and are not repeated here.

Nineteen tickets exist as sub-issues of the map, with native GitHub blocking between them:

- **Twelve research tickets (#2 to #13)**, all started on 2026-12-08, one background agent each. Each writes one document under `docs/research/` on a branch named `research/<slug>`, pushes it, and comments on its ticket. None is merged or closed yet.
- **Seven decision tickets (#14 to #20)** to work with the user. Only "Claim statuses and the rules for moving between them" (#14) is takeable now; the rest wait on research.

The architecture-alignment milestone is "Overall system architecture" (#16). It waits on the substrate decision (#15), the claim statuses (#14) and six research tickets.

## Next

1. As each research agent reports: review its document, merge its `research/<slug>` branch into `main`, add its row to `docs/INDEX.md`, post the resolution on the ticket, close it, and add its line to the map's "Decisions so far".
2. Work "Claim statuses and the rules for moving between them" (#14) with the user. It needs no research.
3. Once #2, #3 and #12 are resolved, work "Static-analysis substrate and the Rust boundary" (#15), then the architecture milestone (#16).

## Concerns raised with the user (2026-12-08), not yet answered

- **Several ways to win needs a fixed rule.** The user accepted that matching Claude-with-tools on accuracy while being faster, cheaper or more consistent can justify the architecture. Without thresholds set in advance, almost any result could be read as success. "Acceptance criteria and the kill rule" (#18) must fix them before implementation.
- **Regression detection pulls change analysis into the PoC.** Evaluating "knowledge reuse and regression detection after a code change" means the PoC needs a persisted model and an incremental re-run, not a one-shot report.
- **Budget.** Four baselines, several repositories, several business profiles and repeated runs for consistency multiply quickly. The cost research (#13) will say how many runs $100 buys.
- **The repository is public.** The original reports, the research and the planning issues are visible to anyone.

## Unresolved inputs

- The NotebookLM synthesis mentioned in the brief has not been supplied.
