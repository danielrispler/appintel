# Planning status

Updated 2026-12-10.

## Phase

**Audit remediation (from 2026-12-10).** An independent audit (Gemini, 2026-12-09) was verified finding by finding: `docs/reviews/2026-12-10-audit-assessment.md`. The owner accepted the assessment, and decision 0014 records the result:
- **Narrower scope, same depth:** TypeScript only, macOS only, five GDPR requirements, runtime observation deferred.
- **Reopened:** decision 0001 (database) and decision 0003 (TypeScript substrate and dataflow engine).
- **Approved:** pre-registered, free experiments E1, E2, E3 and E5, with E4 conditional.

**Authorised now:** the experiments (no API spend) and the documentation remediation tickets on the map.

**Not authorised:** M0 dataset construction, product implementation, any paid API usage.

### E3 counted run interruption (#77)

**Verified, 2026-12-10.** The matrix reached `migrate-L` at 13:32:36 IST and recorded exit 143 after 6,075 s (`prototypes/storage-bench/results-e3/matrix.log`, lines 90–92). The macOS power log (`pmset -g log`) records idle sleep starting at 13:32:39, eight sleep intervals totalling 5,950 s, and full wake at 15:12:12. The migration cluster's `server.log` records completed checkpoints during brief wakes and a lost client connection at 15:13:53. The original runner launched the benchmark without an idle-sleep assertion. The exact operation interrupted after wake is unknown.

The runner now holds a macOS idle-sleep assertion for each counted command. P11 logs each table and verification phase to stderr and exits with an error if a phase exceeds 600 s. The transfer timer and revision 5 verification workload retain their original boundaries. An isolated S run matched the original binary on 19 tables, 100 commits and 446 reads. Resume the counted matrix at `migrate-L`, then run `run-sqlite-normal-L-rep0` and apply the existing validity checks.

**Next:**
1. Each experiment's protocol is drafted, independently reviewed, then run.
2. Measured results and recommended decisions go back to the owner.
3. Architecture and canvas updates follow, then a targeted independent review of the amendments only.

**Remediation in review:** "Verification semantics and knowledge-model corrections" (#82), on branch `docs/semantics-corrections`. It covers:
- coverage-qualified results, with coverage inside the result type;
- the standing-to-result rule;
- the condition type and order-independent `when`/`unless`;
- natural keys, claim scope and dependency sets, and execution groups;
- document evidence and approved context content.

Amendments are recorded in decisions 0001, 0002, 0004, 0005, 0006, 0007 and 0011. The ground-truth labelling rule for #83 is `docs/knowledge/verification.md` §3.8. It also fixes the standing diagram and the free-form description's origin, which #86 listed. The owner decided the open points on 2026-12-10: one doubt order everywhere, so `any_of` ranks unknown before needs review; exempt outranks not applicable under nesting; the conservative "never violated automatically" checks stand.

**Evaluation design corrections: in review** (#83, branch `docs/evaluation-corrections`), in `docs/evaluation/method.md` and `acceptance-criteria.md`, with amendments to 0009, 0012 and `gdpr-pack.md` §4.1:
- **Subjects and sets:** the private application is primary and saas-starter second; the E1/E2 corpus plus juice-shop is the development set and the M0 exclusion list; OTel is quarantined.
- **Inputs:** the private application's specification; the frozen per-subject provider catalogue; §3.8 labelling with a pinned Gemini model.
- **Rules:** ratio floors, C's own floors, τ = max(5 points, 2 items), ordered outcomes with a default row, facet semantics for every configuration, and a profile-approval step.
- **Configurations and probes:** the C_api attribution arm is defined; the memorisation probe is removed.
- **Waiting on #84:** budget, run plan, C_api's place in the cut order, and the private application's size.

**Earlier phase:** planning was declared complete on 2026-12-09 (decision 0013). That declaration is superseded by the audit.

## Where we are

The Wayfinder map is [issue #1](https://github.com/danielrispler/appintel/issues/1): destination, standing notes, one line per resolved ticket. Open tickets and blocking live there.

- **First research wave: done** (#2 to #13), drafts under `docs/research/`.
- **Storage: decided 2026-12-09** (#24, #41). PostgreSQL in every mode, an in-memory petgraph graph projection, versioning by unit versions and checkpoint+delta manifests, no graph database. Record: `docs/decisions/0001-storage-postgresql-with-in-memory-graph-projection.md`. Evidence: `docs/prototypes/storage-benchmark-results.md`. Vocabulary: `GLOSSARY.md`.
- **Working rule from the user (2026-12-09):** every experiment states the decision it resolves, a stopping condition and resource limits before it starts, and stops when the evidence suffices. Independent investigations run in parallel. Priority: the overall system architecture milestone (#16), with Mermaid diagrams.
- **Experiments done and merged:** Graphify versus direct tree-sitter (#42), Joern on representative repositories (#45), what runtime observation adds (#46).
- **Claim statuses: decided** (#14, decision 0002).
- **Static-analysis substrate: decided** (#15, decision 0003). Own tree-sitter extraction; Joern confirms specific flows on demand; SCIP and Graphify optional.
- **AI reasoning: decided** (#47, decision 0004, amended by the architecture review). Bounded investigations inside a controlled run; three workflows on one tool layer.
- **Architecture: accepted** (#16). `docs/architecture/overview.md` and the editable canvas `docs/architecture/appintel.excalidraw`.
- **Knowledge model: decided** (#19, decision 0005, `docs/knowledge/model.md`).
- **Verification and evidence: decided** (#48, decision 0006, `docs/knowledge/verification.md`).
- **GDPR pack: decided** (#20, decision 0007, `docs/requirements/gdpr-pack.md`). Legal content is an unreviewed draft until professional review.
- **Threat model and sandbox: decided** (#49, decision 0008, `docs/architecture/threat-model.md`). Proportionate local security: Claude Code keeps the agent's controls; AppIntel sandboxes Joern directly on `sandbox-exec`/`bwrap` and fails closed; only trusted configuration widens access; AI egress off by default; eleven offline security acceptance tests for the definition of done. First implementation spike: run Joern under `srt --debug` to record its sandbox paths.
- **Evaluation method: decided** (#17, decision 0009, `docs/evaluation/method.md`). juice-shop for development; saas-starter (two profiles), an OTel demo subset and a private post-cutoff SaaS for evaluation; ground truth by construction plus cross-family labels; answers private, encrypted and frozen in `danielrispler/appintel-evaluation` before implementation; configurations A to D with fairness rules. Building the dataset is the first execution phase, after planning approval, on subscriptions only.
- **Language and framework depth: decided** (#58, decision 0010, `docs/architecture/extractors-and-language-coverage.md`). One extractor interface with declared support levels; Tier 1 TS/JS and Go, Tier 2 generic structure; held-out framework patterns against overfitting.
- **Business context intake: decided** (#57, decision 0011, `docs/knowledge/business-context.md`). Declarations file holds only what was declared; proposals apart; approved context version in trusted configuration; proposed changes evaluated as a scope with impact.
- **Acceptance criteria: decided** (#18, decision 0012, `docs/evaluation/acceptance-criteria.md`). D's runs on API credits (about $78 of $99 planned); baselines A and C on subscription Claude Code with one list-price cost formula; free gates, floors, quality and operational routes; continue, fall back, stop or inconclusive.
- **PoC scope, definition of done, cost and roadmap: decided** (#70, decision 0013, `docs/product/poc-scope.md`). One CLI; a manual Claude Code demonstration; done means an honest outcome; subscriptions before credits (about $83 estimated, not authorised); milestones M0 to M6.
- **Security corrections from the review: in review** (#85, decision 0014; threat model, decision 0008's amendment). Human decision records count only by hash in trusted configuration; `verify` reads repository configuration from the base; the store stays outside every repository; engine identifiers must match their locators; injection limits stated as accepted risks; macOS DNS to be tested; seventeen security tests; gitleaks research note; fideslang licence choice. Engine-agnostic until E1 to E3 decide. Open for the owner: whether E4 (#81) runs depends on the chosen engines.

## Next

1. Independent review (Gemini through Antigravity), starting at `docs/review-guide.md`.
2. The user decides on the review's findings; any accepted change is recorded as an amendment to the affected decision.
3. On explicit approval: M0, the evaluation dataset in `danielrispler/appintel-evaluation`, then the routed implementation tickets for M1 to M5.

## Standing permissions from the user (2026-12-08)

- The public repository is intentional.
- Docs-only pull requests and research branches may be reviewed and squash-merged without asking; the index is updated and resolved research tickets are closed as part of that.
- Local experiments without API spend may run without asking.
- Paid API runs still need explicit approval, stage by stage.
- Subscription CLIs (Claude Code, Codex, Antigravity) may be used for development, labelling and baseline runs (decision 0012); AppIntel itself always uses an API key.

## What the first research wave changes (agent-reported, drafts)

- **Engines are reusable; rules and content are not.** Joern, Opengrep, tree-sitter, Regorus and the OpenTelemetry collector are usable. The Privado, Semgrep and Opengrep rule sets carry commercial restrictions, and no open catalogue encodes when a GDPR article applies. The personal-data rules, the applicability layer and most evaluation ground truth are ours to author.
- **Untrusted repositories need a sandbox policy.** SCIP indexers, some schema tools and several workspace tools execute the analysed project's code. Settled by decision 0008: analysed code is never executed and Joern is sandboxed.
- **The evaluation as first described does not fit $100** (four configurations, three repositories, three repeats) except on a mid-tier model with batch processing. To settle in #18.
- **Sampling parameters are reported removed from the current API**, so consistency can be measured but not tuned. Not independently checked.
- **Two candidate test repositories do not fit as assumed:** Real-Vuln-Benchmark is a scanner benchmark, not an application, and crAPI describes itself as effectively a monolith.
- **eBPF runtime instrumentation is Linux-only.**

## Open questions for the user

- **ePrivacy**: agreed out of the PoC evaluation (#20); tracking and cookie observations stay in the model.
- **Evaluation size versus budget.** Belongs in #18.
- **Professional legal review** of the GDPR slice before any legal-accuracy evaluation; engineering evaluation does not wait for it (#20, #18).
- **SQLite for a strictly local mode** was not adopted (decision 0001). It can be revisited through the storage interface.

## Unresolved inputs

- The NotebookLM synthesis mentioned in the brief has not been supplied.
