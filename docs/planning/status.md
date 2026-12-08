# Planning status

Updated 2026-12-08.

## Phase

Architecture and product definition. No product code. Implementation needs the user's explicit approval after the planning destination is reached.

## Where we are

The Wayfinder map is [issue #1](https://github.com/danielrispler/appintel/issues/1). Its body holds the destination, the standing notes and one line per resolved ticket; they are not repeated here.

- **First research wave: done.** Twelve research tickets (#2 to #13) are resolved. Their documents are on `main` under `docs/research/` and listed in `docs/INDEX.md`. All are `draft`: agent-written, structure-reviewed, with licence, archive and release claims spot-checked against GitHub. Each ticket's resolution comment says what was and was not checked.
- **Storage follow-up: research done, decision open.** The user questioned the SQLite-only recommendation. Two follow-up research tickets are resolved and on `main`: `research/open-source/graphify-and-flatgraph-reuse.md` (#22) and `research/technical/storage-architecture-comparison.md` (#23). The decision is "Storage architecture: review the findings and decide" (#24), taken with the user. **Nothing about storage is final before #24 closes.**
- **Decision tickets takeable now** (open, unblocked, unassigned): "Claim statuses and the rules for moving between them" (#14), "Static-analysis substrate and the Rust boundary" (#15), "Test applications and ground-truth method" (#17), "Storage architecture: review the findings and decide" (#24).
- **Still blocked:** "Overall system architecture" (#16) waits on #14, #15 and #24. "Acceptance criteria and the kill rule" (#18) waits on #17. "Knowledge model" (#19) waits on #14, #16 and #24. "GDPR pack" (#20) waits on #16.

## Next

1. Review the storage findings with the user in #24. Questions the research leaves to the user: whether hosted multi-writer use is in the long-term vision (it separates PostgreSQL from SQLite); whether to run a measurement prototype before deciding; and whether structural code facts come from Graphify, queried on demand or imported.
2. Work the other takeable decision tickets with the user, one per session: #14, #15, #17.
3. Then the architecture milestone (#16).

## Standing permissions from the user (2026-12-08)

- The public repository is intentional.
- Docs-only pull requests and research branches may be reviewed and squash-merged without asking; the index is updated and resolved research tickets are closed as part of that.
- Paid API runs still need explicit approval.

## What the first research wave changes (agent-reported, drafts)

- **Engines are reusable; rules and content are not.** Joern, Opengrep, tree-sitter, Regorus and the OpenTelemetry collector are usable. The Privado, Semgrep and Opengrep rule sets carry commercial restrictions, and no open catalogue encodes when a GDPR article applies. The personal-data rules, the applicability layer and most evaluation ground truth are ours to author.
- **Untrusted repositories need a sandbox policy.** SCIP indexers, some schema tools and several workspace tools execute the analysed project's code. This belongs in the threat model.
- **The evaluation as first described does not fit $100** (four configurations, three repositories, three repeats) except on a mid-tier model with batch processing. To settle in #18.
- **Sampling parameters are reported removed from the current API**, so consistency can be measured but not tuned. Not independently checked.
- **Two candidate test repositories do not fit as assumed:** Real-Vuln-Benchmark is a scanner benchmark, not an application, and crAPI describes itself as effectively a monolith.
- **eBPF runtime instrumentation is Linux-only.**

## Open questions for the user

- **ePrivacy scope.** Is cookie and consent-banner behaviour in scope beside the GDPR? Belongs in #20.
- **Evaluation size versus budget.** Belongs in #18.

## Unresolved inputs

- The NotebookLM synthesis mentioned in the brief has not been supplied.
