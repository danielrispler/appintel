# AppIntel documentation index

Read this first, then open only the documents your task needs. Keep entries to one row each.

Status values: draft, proposed, accepted, superseded, archived.

## Start here

| Document | Contents | Read when | Status |
|---|---|---|---|
| [review-guide.md](review-guide.md) | Entry point for an independent reviewer: reading order, where every decision, design, research document, experiment (code and results), the PoC scope, acceptance criteria and roadmap are, and the least-tested assumptions | Reviewing the plan, or orienting in the repository | accepted |
| [reviews/2026-12-10-audit-assessment.md](reviews/2026-12-10-audit-assessment.md) | Finding-by-finding verification of the independent audit (2026-12-09) against code, raw results and documents: verdicts, evidence, what the audit missed, confirmed planning mistakes | Before acting on any audit finding, or reviewing the amendments | accepted |
| [../README.md](../README.md) | What AppIntel is, current status, where to start | First contact with the repository | accepted |

## Planning (canonical records)

The Wayfinder map and its tickets are the canonical planning records. This index points at them and does not restate them.

| Document | Contents | Read when | Status |
|---|---|---|---|
| [planning/status.md](planning/status.md) | Current phase, what the last session did, what the next session should do | Start of every session | draft |
| [Wayfinder map (issue #1)](https://github.com/danielrispler/appintel/issues/1) | Destination, standing notes, decisions so far, what is not yet specified, what is out of scope. Its sub-issues are the tickets; open, unblocked, unassigned ones are takeable | Start of every planning session | accepted |

## Research

All research documents are status `draft`: agent-written, structure-reviewed and spot-checked, not yet relied on by an accepted decision. Each lists its own remaining uncertainty. "Feeds" names the decision ticket that uses it.

| Document | Contents | Read when | Feeds |
|---|---|---|---|
| [research/open-source/code-property-graph-engines.md](research/open-source/code-property-graph-engines.md) | Joern as an external dataflow engine: languages, how to drive it, limits; why privado-core is not a base | Choosing the analysis engine or writing dataflow rules | #15, #16 |
| [research/open-source/structural-matching-and-taint-tools.md](research/open-source/structural-matching-and-taint-tools.md) | tree-sitter, ast-grep, Opengrep taint, SCIP indexers; rule-set licences; what this path lacks versus a code graph | Choosing the analysis engine or planning extraction queries | #15, #16 |
| [research/academic-papers/hybrid-llm-static-analysis.md](research/academic-papers/hybrid-llm-static-analysis.md) | Published LLM plus static-analysis systems: architectures, accuracy, cost, instability, prompt injection | Designing the AI reasoning layer or the evaluation | #15, #16 |
| [research/open-source/architecture-and-deployment-discovery.md](research/open-source/architecture-and-deployment-discovery.md) | Parsers for manifests and infrastructure files; Backstage vocabulary; what artifacts cannot reveal | Designing service and deployment discovery or the entity vocabulary | #16, #19 |
| [research/open-source/runtime-observation-opentelemetry.md](research/open-source/runtime-observation-opentelemetry.md) | OpenTelemetry collector and eBPF instrumentation; attributes that match runtime to static entities; privacy defaults | Deciding how much runtime observation the PoC includes | #16 |
| [research/open-source/requirement-evidence-models-and-policy-engines.md](research/open-source/requirement-evidence-models-and-policy-engines.md) | OSCAL, SARIF, in-toto, Probo, ASVS; Regorus, OPA, Cedar, CEL; result states including "unknown" | Designing requirements, results, evidence export or the rule language | #16, #20 |
| [research/competitors/closest-commercial-architectures.md](research/competitors/closest-commercial-architectures.md) | How Apiiro, Privado, heyGRC, Kosli, HoundDog, Aikido, Escape and Pynt represent applications and evidence | Positioning a design choice against existing products | #16 |
| [research/open-source/local-knowledge-stores-and-provenance.md](research/open-source/local-knowledge-stores-and-provenance.md) | Embedded stores, provenance and identity standards, versioning patterns. Its SQLite recommendation is **superseded** by decision 0001 | Background on provenance and identity standards | #24, #19 |
| [research/open-source/graphify-and-flatgraph-reuse.md](research/open-source/graphify-and-flatgraph-reuse.md) | Graphify and Joern's flatgraph read at source level: what each stores, identity and persistence limits, how they complement each other, and three reuse options with costs | Before the storage decision or when deciding where structural code facts come from | #24, #15, #16 |
| [research/technical/storage-architecture-comparison.md](research/technical/storage-architecture-comparison.md) | Defined query and write workloads, then SQLite, PostgreSQL, Neo4j, MongoDB, embedded graph engines and hybrids compared against them; separation of graph and operational data; a replaceable storage interface; what a prototype must measure. A ranked comparison, not a decision | Before the storage decision or when designing the storage interface | #24, #19, #16 |
| [research/technical/runtime-observation-what-it-adds.md](research/technical/runtime-observation-what-it-adds.md) | What OpenTelemetry spans add to the static model, checked on the OpenTelemetry demo (code and config only, no live capture): static vs runtime vs both per fact type, matching keys, privacy risks and a minimal safe capture | Deciding whether the PoC includes runtime observation and how a span is matched to a static entity | #16, #19 |
| [research/technical/real-repository-scale-measurements.md](research/technical/real-repository-scale-measurements.md) | Five real repositories (OTel demo, Online Boutique, Juice Shop, Cal.com, Sentry) measured: size, Graphify graph size and run time, commit history shape (merges, squash, files per commit); the storage size assumptions checked against them; per-commit manifest versus delta | Before sizing storage, versioning or a benchmark dataset | #41, #24, #19 |
| [research/technical/joern-on-representative-repositories.md](research/technical/joern-on-representative-repositories.md) | Joern v4.0.705 measured on juice-shop (TS) and four otel-demo services (JS, Go, C#, Ruby): recall on 29 hand-labelled personal-data flows, false positives in bulk sweeps, build and query cost, server-mode on-demand queries, location mapping per frontend; recommends targeted verification for JS/TS and Go | Choosing the dataflow engine, writing flow rules, or designing how engine results become claims | #15, #16 |
| [research/technical/graphify-versus-direct-tree-sitter.md](research/technical/graphify-versus-direct-tree-sitter.md) | Graphify against a direct tree-sitter extractor on hand-checked samples of OTel demo and Juice Shop (TypeScript, Go, Python): precision and recall for definitions, imports and calls, location precision, identity stability, integration and maintenance cost; recommends direct extraction with Graphify as an optional cross-check. Code: `prototypes/structural-extraction/` | Deciding where structural code facts come from, or building the extractor | #15, #19 |
| [research/technical/sandboxing-and-local-security-in-comparable-tools.md](research/technical/sandboxing-and-local-security-in-comparable-tools.md) | Anthropic sandbox-runtime read at source (Node, platforms, filesystem and network model, no resource limits, caveats); what Claude Code's sandbox and permissions cover, MCP servers outside it; how CodeQL, Semgrep and Privado handle untrusted code and code leaving the machine; bubblewrap, Landlock, nsjail; recommends Seatbelt/bwrap directly for Joern with adapter limits | Designing the Joern sandbox, the threat model, or what to leave to Claude Code | #49 |
| [research/technical/claude-api-capabilities-and-cost.md](research/technical/claude-api-capabilities-and-cost.md) | Claude API features, calling from Rust, a parametrised cost model, how many evaluation runs fit in $100 | Designing the AI layer, budgets or the evaluation plan | #16, #18 |
| [research/open-source/personal-data-taxonomies-and-detectors.md](research/open-source/personal-data-taxonomies-and-detectors.md) | fideslang, DPV, Privado rules, detectors, schema parsers, third-party recognition | Designing personal-data classification or schema extraction | #19 |
| [research/technical/gdpr-sources-and-vocabularies.md](research/technical/gdpr-sources-and-vocabularies.md) | Official GDPR text formats and ids, DPV, EDPB and CNIL material, absence of an applicability catalogue, a first article sorting | Designing the GDPR pack | #20 |
| [research/technical/benchmarks-and-ground-truth.md](research/technical/benchmarks-and-ground-truth.md) | Candidate test applications, existing ground truth, contamination, harnesses, what must be authored | Choosing test applications or designing the evaluation | #17 |
| [research/market/original-reports-digest.md](research/market/original-reports-digest.md) | English digest of both original reports, their conflict with the current brief, and claims to treat with care | Before citing either report, or when scoping the product | n/a |
| [research/original-reports/](research/original-reports/README.md) | The two original Hebrew reports, unmodified, with checksums (status: archived) | Only to check a specific claim from the digest | n/a |

## Decisions and glossary

| Document | Contents | Read when | Status |
|---|---|---|---|
| [../GLOSSARY.md](../GLOSSARY.md) | Project vocabulary: knowledge model, claims, evidence, origin, standing, verification, requirements and results, analysis and reasoning (objectives, investigations, workflows), evaluation, business context, language coverage, trust and egress, units, versions, projections | Before naming anything in a design or a document | accepted |
| [decisions/0001-storage-postgresql-with-in-memory-graph-projection.md](decisions/0001-storage-postgresql-with-in-memory-graph-projection.md) | PostgreSQL in every mode, an in-memory petgraph projection for graph queries, versioning by unit versions and manifests; rejected options | Before any storage, versioning or query design | accepted; **reopened by 0014** (database choice; projection stands) |
| [decisions/0002-claims-evidence-origin-and-standing.md](decisions/0002-claims-evidence-origin-and-standing.md) | Evidence carries its origin and claims a derived standing (proposed, supported, verified, contradicted, withdrawn); AI cannot verify; verification criteria per claim type; contradiction needs the same scope; ordinal confidence; unknown is a result or an open question | Before designing claims, evidence, verification, the AI layer or reports | accepted |
| [decisions/0003-structure-from-own-extraction-dataflow-confirmed-by-joern.md](decisions/0003-structure-from-own-extraction-dataflow-confirmed-by-joern.md) | Own Rust tree-sitter extraction (plus ast-grep) for structure; Joern confirms specific flows on demand through fixed templates (JS/TS, Go); SCIP and Graphify optional; engines behind process adapters; what the Rust core owns; measurement limits | Before extraction, engine adapter or language-coverage design | accepted |
| [decisions/0004-ai-reasoning-as-bounded-investigations.md](decisions/0004-ai-reasoning-as-bounded-investigations.md) | Controlled stages around bounded investigations; engine-held objectives, coverage, tools, budgets; candidates from discovery and AI; the model is the memory; read-only tools; read-set caching; three workflows on one tool layer | Before designing the AI layer, tools, budgets, caching or the coding-agent interface | accepted |
| [decisions/0005-knowledge-model-identity-flows-and-accumulation.md](decisions/0005-knowledge-model-identity-flows-and-accumulation.md) | General core with namespaced pack concepts; one datastore kind and data fields; natural keys with continuity links; flows as entities identified by trigger, source, destination operation and data; structural index apart from knowledge; content versus analysis identity, working states, the basis; claims accumulate across executions | Before designing claim types, extractors, change verification or anything that stores or reads claims | accepted |
| [decisions/0006-verification-results-and-evidence-retention.md](decisions/0006-verification-results-and-evidence-retention.md) | What methods establish; bounded negative claims; five combinators; confidence with caps; four human decision kinds; locators plus verification records; one minimisation rule for everything persisted | Before designing checks, packs, reports or storage of evidence and traces | accepted |
| [decisions/0007-gdpr-pack-obligations-facets-and-plans.md](decisions/0007-gdpr-pack-obligations-facets-and-plans.md) | Independently evaluable obligations with covers and excludes; three facets and no automated legal conclusions; measures, acceptance criteria and guidance through existing objectives; roles per activity; 13-requirement slice; transfer facts; plans as a scope; professional review | Before designing the GDPR pack, reports, task analysis or the legal evaluation | accepted |
| [decisions/0008-proportionate-local-security-and-joern-sandbox.md](decisions/0008-proportionate-local-security-and-joern-sandbox.md) | Proportionate local security: the coding agent's controls stay its own; AppIntel isolates Joern with sandbox-exec or bwrap and fails closed; only trusted configuration widens access; AI egress off by default; path containment and locator validation; eleven security acceptance tests; rejected options including sandbox-runtime as a dependency | Before designing engine adapters, configuration, the AI client, file tools or the definition of done | accepted |
| [decisions/0009-evaluation-subjects-ground-truth-and-configurations.md](decisions/0009-evaluation-subjects-ground-truth-and-configurations.md) | juice-shop for development only; three evaluation subjects including a private post-cutoff SaaS; seven accuracy dimensions and five operational measures; ground truth by construction plus cross-family labels with deterministic validation and adjudication; private, encrypted, frozen answers; four configurations with fairness rules; an independent scorer | Before designing the export format, the evaluation, the private application or the run plan | accepted |
| [decisions/0010-extractor-interface-tiers-and-held-out-patterns.md](decisions/0010-extractor-interface-tiers-and-held-out-patterns.md) | One extractor interface with declared support levels per capability; Tier 1 (TS/JS, Go) and Tier 2 (generic structure); general patterns with a CI guard; held-out framework patterns; Prisma for the private application; Joern complements before accepting TSX limits | Before designing extractors, coverage statements or adding a language or framework | accepted |
| [decisions/0011-business-context-declarations-and-approved-versions.md](decisions/0011-business-context-declarations-and-approved-versions.md) | Declarations file authoritative only for what was declared; proposals kept apart; grouped acceptance; approved context version in trusted configuration; proposed context changes evaluated as a scope with impact; quote existence versus semantic relevance; question ordering | Before designing context intake, questions, reports or change verification of context | accepted |
| [decisions/0012-acceptance-criteria-outcomes-and-run-plan.md](decisions/0012-acceptance-criteria-outcomes-and-run-plan.md) | API credits only for D; baselines and development on subscription CLIs; fairness under mixed authentication; free gates; floors; quality and operational routes; continue, fall back, stop, inconclusive; staged plan of about $78 | Before any evaluation run, any spend, or the PoC definition of done | accepted |
| [decisions/0013-poc-scope-definition-of-done-and-roadmap.md](decisions/0013-poc-scope-definition-of-done-and-roadmap.md) | PoC is one CLI over decisions 0001 to 0012; manual Claude Code demonstration; done means an honest outcome (inconclusive allowed); subscriptions before credits; reduced labelling with validation and agent adjudication; milestones M0 to M6; no phase without approval | Before starting any phase, or judging whether the PoC is done | accepted |
| [decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md](decisions/0014-audit-remediation-narrower-poc-and-reopened-decisions.md) | After the independent audit: TypeScript only, macOS only, five GDPR requirements, runtime deferred, same depth; 0001 and 0003 reopened; pre-registered experiments E1, E2, E3, E5 (E4 conditional); evaluation and semantics corrections; nothing authorised beyond the experiments | Before any work after 2026-12-10; read before 0001, 0003, 0007 to 0010, 0012, 0013 | accepted |

## Prototypes

Throwaway measurements and their results. The code lives under `prototypes/`; the conclusions live here.

| Document | Contents | Read when | Feeds |
|---|---|---|---|
| [prototypes/storage-benchmark-results.md](prototypes/storage-benchmark-results.md) | Eight storage candidates (SQLite, PostgreSQL, flat and delta version storage, petgraph, LadybugDB and Neo4j projections) measured on the defined workloads at three synthetic sizes and on real Cal.com and Sentry data, with correctness cross-checked; a recommendation. **Defects found in review (0014):** D2/D3 projection rows are SQL numbers; scaling misreported. Code: `prototypes/storage-bench/` | Before the storage decision, the knowledge model, or designing the storage interface | #24, #19, #16 |
| [prototypes/storage-rebenchmark-e3-protocol.md](prototypes/storage-rebenchmark-e3-protocol.md) | Draft pre-registration for E3, the corrected storage re-benchmark: sqlite-delta+petgraph against pg-delta+petgraph; the fixes each with its proving test; workloads (L, Cal.com, CLI-shaped, crash, cold start, install); exact metrics; gates, weighted non-performance scoring and tie-breaker fixed in advance; review checkpoints, time-box, $0 cost | Before running E3, or reopening decision 0001 | #77, #79 |

## Architecture

| Document | Contents | Read when | Status |
|---|---|---|---|
| [architecture/overview.md](architecture/overview.md) | The architecture milestone, in Mermaid diagrams: context, components and their interfaces, the application-analysis dataflow, the investigation loop, coverage versus understanding versus verification, claim standing, the development lifecycle (task analysis, implementation, change verification), deployment with automated setup and trust boundaries, a record sketch; PoC versus complete vision; the user's review answers | Before any component design, or to see how decisions 0001 to 0004 fit together | accepted |
| [architecture/appintel.excalidraw](architecture/appintel.excalidraw) | The same architecture as an editable Excalidraw canvas in nine numbered sections, from product vision to deployment, with a legend for decided, proposed, PoC and vision | To explain or present the system, or to edit the picture | accepted |
| [architecture/threat-model.md](architecture/threat-model.md) | Assets, adversaries and trust; who covers what (AppIntel, Claude Code, reused OS mechanisms, hosted future); trusted versus repository configuration; injection containment by authority; path containment and locator validation; the Joern sandbox and failing closed; egress off by default with best-effort redaction; output escaping; local services; eleven offline security acceptance tests; accepted risks; what is deliberately not built | Before designing any engine adapter, configuration, the AI client, file tools, reports, or the PoC definition of done | accepted |
| [architecture/extractors-and-language-coverage.md](architecture/extractors-and-language-coverage.md) | The extractor interface and capability declarations; supported, partial and unsupported levels; Tier 1 and Tier 2; Tier-1 frameworks and language-agnostic artifacts; overfitting guards and held-out patterns; the Joern spike on Next.js and its complements | Before designing or adding an extractor, or reading a coverage statement | accepted |

## Knowledge model

| Document | Contents | Read when | Status |
|---|---|---|---|
| [knowledge/model.md](knowledge/model.md) | Entity kinds in four layers plus flows, natural keys and continuity links, declarative namespaced claim types, hops versus flow entities, the structural index, content versus analysis identity, working states, the evaluation basis, executions and the validity of accumulated claims, views | Before designing extractors, claim types, change verification, the GDPR pack or any query over the model | accepted |
| [knowledge/verification.md](knowledge/verification.md) | What each method can establish; negative and universal claims; discovered versus possible paths; applicability and results; the five combinators with propagation rules; confidence levels and caps; four kinds of human decision; locators, verification records and one minimisation rule with retention for everything persisted | Before designing checks, requirement packs, reports, evidence storage or anything that persists analysis data | accepted |
| [knowledge/business-context.md](knowledge/business-context.md) | Facts business context carries; declarations, proposals and documents; low-friction onboarding with a skeleton and grouped acceptance; question ordering; approved context versions and proposed changes evaluated as a scope; quote existence versus semantic relevance; versioning and invalidation | Before designing context intake, questions, the documentation facet or reports | accepted |

## Requirements packs

| Document | Contents | Read when | Status |
|---|---|---|---|
| [requirements/gdpr-pack.md](requirements/gdpr-pack.md) | The GDPR pack: requirement records; technical, documentation and legal facets; applicability with roles per processing activity; the 13-requirement PoC slice with what each covers and excludes; international-transfer facts, catalogue and adequacy conditions; acceptance criteria and guidance; plans as a scope for task analysis. Unreviewed legal draft | Before writing checks, the pack's YAML, reports, task analysis, or the GDPR ground truth | accepted (legal content: unreviewed draft) |

## Agent configuration

Read by the engineering skills (`wayfinder`, `to-tickets`, `to-spec`, `triage`, `domain-modeling`, `ship-it` and others).

| Document | Contents | Read when | Status |
|---|---|---|---|
| [agents/issue-tracker.md](agents/issue-tracker.md) | GitHub Issues as the tracker: `gh` commands, and how the Wayfinder map and tickets are stored | Before creating, reading or closing an issue or ticket | accepted |
| [agents/triage-labels.md](agents/triage-labels.md) | The five triage roles and their label strings | When a skill applies a triage label | accepted |
| [agents/domain.md](agents/domain.md) | Where the glossary and ADRs live, and how skills must use them | Before exploring the domain or proposing a design change | accepted |
| [agents/ship.md](agents/ship.md) | How a pull request is merged: no checks, squash, steps after the merge | Before merging a pull request | accepted |

## Evaluation

| Document | Contents | Read when | Status |
|---|---|---|---|
| [evaluation/method.md](evaluation/method.md) | Subjects and their roles; seven accuracy dimensions (including task analysis) and five operational measures; ground truth by construction, cross-family labels, deterministic validation, risk-proportionate review; the private application; business profiles with deliberate gaps; seven change and task scenarios; the private evaluation repository, separation and freezing; configurations A to D and fairness rules; the independent scorer; runtime fixtures; what #18 still decides | Before designing the export schema, the evaluation runs, the private application, or acceptance criteria | accepted |
| [evaluation/acceptance-criteria.md](evaluation/acceptance-criteria.md) | Where each run executes (API versus subscriptions) and the terms; fairness under mixed authentication; engineering gates; floors for D including task-analysis precision and latency; quality and operational routes over C; four outcomes; held-out independence; the staged run plan with costs, cut order and protected core; reporting | Before any evaluation run or spend, or when judging PoC results | accepted |

## Product

| Document | Contents | Read when | Status |
|---|---|---|---|
| [product/poc-scope.md](product/poc-scope.md) | What the PoC builds and excludes; the end-to-end demonstration; definition of done; cost (subscriptions first, about $83 of API credits estimated, not authorised); reduced labelling; roadmap M0 to M6 with working deliverables, parallel work and approval points; top risks | Before planning or starting any implementation work | accepted |
