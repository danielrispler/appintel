# How the closest commercial products are built

Status: draft. Date: 2026-12-08. Ticket: [#9](https://github.com/danielrispler/appintel/issues/9).

Labels: **verified** (read in source, repository files or vendor documentation, with path or URL), **vendor claim** (marketing or documentation assertion we could not check), **assumption** (our inference), **proposal** (what we suggest for AppIntel). Confidence is given for the judgement calls.

## Short answer

The closest products fall into three families, and none of them is AppIntel.

1. **Code-derived graphs of data and architecture** (Apiiro, Privado, HoundDog.ai). Facts come from deterministic static analysis (AST, call graph, dataflow). AI sits on top to reduce false positives or write prose. The one open engine we could read is Privado's, a Joern code-property-graph pipeline with a YAML rule layer and a JSON export. Apiiro's graph internals are not public. HoundDog's scanner is a closed binary.
2. **Evidence ledgers** (Kosli). Kosli does not look at code. It stores "this control ran on this thing and passed" as attestations bound to a trail (one run of a process) and an artifact (a fingerprint), and evaluates them against a template or policy. Its data model is the best reference for the evidence side of AppIntel.
3. **Behavioural testing** (Escape, Pynt) and **finding aggregation** (Aikido). These start from running traffic or from other scanners' output. They are not models of the application. Their useful lesson is the oracle: a behavioural finding exists only after a replayed request shows the effect.

Where a product already does what AppIntel proposes: Privado and HoundDog already produce code-derived personal-data maps and GDPR records of processing (RoPA); Apiiro already ships a prompt-enrichment tool over MCP; heyGRC already posts GDPR-framed pull-request findings. None of the seven publicly shows a model that separates observed facts, user declarations, AI hypotheses and verified claims, or a re-checkable evidence record per claim. That separation is AppIntel's open ground (assumption, medium confidence: this rests on absence in public sources).

**Recommendation (proposal).** Copy: Privado's pipeline shape (deterministic extraction, then rules as data, then policy evaluation, then JSON export with a code path per flow) and, if a code-property-graph is wanted, reuse Joern through an adapter instead of writing one; Kosli's separation of subject (artifact by fingerprint), process run (trail) and evidence (attestation with control, result and attachment), with first-class override records. Avoid: LLM-only judgement in the merge path (heyGRC's own docs say recall is "strong but not perfect") and any pass or fail without a reproducible trace. Set apart: store every claim with its epistemic status and the evidence ids behind it, and never let an AI conclusion become a verified fact without a deterministic or behavioural oracle.

## Source coverage and limits

| Product | What we read | Gap |
|---|---|---|
| Apiiro | `apiiro/mcp-server` repository; Google Patents page; vendor claims via press and search summaries | apiiro.com product pages render client-side: fetching them returned navigation only (also via `curl`), so graph internals rest on press and third-party summaries; no public docs site found |
| Privado | `Privado-Inc/privado-core` source; rules repo files via API; docs.privado.ai; vendor blog | Commercial cloud (RoPA, GenAI) is closed; only vendor text |
| heyGRC | `better-isms/heygrc-plugin`; docs.heygrc.com team-rules page | The reviewing service is closed; a `how-heygrc-works` docs URL returned 404 |
| Kosli | `kosli-dev/cli` source and ADRs; docs.kosli.com concepts page | The server (policy engine, storage) is not in the repository |
| HoundDog.ai | `hounddogai/hounddog` repository; docs.hounddog.ai | Scanner is a binary; no source |
| Aikido, Escape, Pynt | Vendor documentation pages | No source; Aikido normalisation internals undocumented |

Repositories examined (shallow clones, read only; nothing built or run). The SHA is the default-branch head the GitHub API reported minutes after the clone; I could not read the clone's own HEAD because the sandbox refused those git commands (assumption: they are identical).

| Repository | Commit read | Date | License | Notes |
|---|---|---|---|---|
| `apiiro/mcp-server` | `4de4bee00bae26d76e3003aebf9507465fb3b3f8` | 2026-06-22 | Apache-2.0 | Manifests and one skill only; no server code |
| `Privado-Inc/privado-core` (main) | `8f6de3b9965ffb0929afe97b288105e9b37a5ab2` | 2024-08-29 | LGPL-3.0 | Default branch is stale; `dev` head `8cfa0697f537149a9bb82ed569870f8be43d2b7f` is 2024-11-21 |
| `Privado-Inc/privado` (rules; read via API, not cloned) | `2de3b2f5ccf2a0d512e72f852e1256bdb032aa55` | 2026-10-14 | LGPL-3.0 | `rules/{sources,sinks,collections,policies,threats}` |
| `better-isms/heygrc-plugin` | `41512bf65a165351a4055df5729a402ccab5f340` | 2026-10-21 | MIT | Setup skill only; reviews run server-side |
| `kosli-dev/cli` | `373995e314f8075306ca62e48626676ca03a9f56` | 2026-12-08 | MIT | Go CLI; server not included |
| `hounddogai/hounddog` | `9fe239bc8be955afa7839b41544502da1aadb673` | 2026-12-08 | none declared (GitHub API reports none) | Docs, installers, self-hosting compose; no scanner source |

## 1. Apiiro

**Verified**
- Patent [US11301356B2](https://patents.google.com/patent/US11301356B2/en) (Apiiro Ltd.) claims a "Spacetime Graph, being a multidimensional graph detailing a current state of the application or infrastructure", with a Material Changes dimension. The spec describes analyzers over historic and live commits, a developer-behaviour profiler, material-change detectors, and a risk engine scoring each change on technical, behavioural and process factors. Example material changes: collecting a new sensitive data type, new or changed APIs, new libraries, altered data flows, changed authentication or authorization. No schema or scoring formula is disclosed. It is an older filing, so it shows the origin of the idea, not today's product (assumption, medium confidence).
- `apiiro/mcp-server` holds `README.md`, `server.json`, `mcp.json`, `gemini-extension.json` and one skill, `skills/apiiro-mcp-secure-prompt/SKILL.md`. There is no server implementation: `server.json` points to a hosted streamable-HTTP endpoint, `https://mcp.apiiro.com/mcp`; auth is OAuth or an optional `APIIRO_API_TOKEN` bearer token (README). The Apache-2.0 license covers only this connector.
- Tool surface, partly: `apiiro_resolve_repository_key(repository_name, [branch], [remote_url])` returns a `repository_key`; `apiiro_secure_prompt(developer_prompt, repository_key, [file_path])` returns the enhanced prompt as a plain string. The skill says it targets new features, API or auth changes, data model updates and integrations, and to skip refactors and docs. The README lists: query risks, trigger diff scans, analyse repositories, manage findings. Third-party directories name more tools such as `apiiro_trigger_diff_scan`; we could not read their parameters (unverified). The skill warns the server "may not expose" a tool, so the surface varies by deployment.

**Vendor claim**
- Deep Code Analysis (DCA) uses AST semantic analysis to map components and how they connect over time. A Software Graph (entities as nodes, directed edges such as "module contains API" or "component uses secret") is generated from DCA plus runtime context. A Risk Graph adds findings, policies and risk signals; together a "Context Graph" and an "XBOM". AI-SAST runs AST scanning, then AI agents validate each finding using call flow, data flow and reachability; "Applicative Fingerprinting" links code to build and production artifacts. Sources: [Help Net Security](https://www.helpnetsecurity.com/2025/12/18/apiiro-ai-sast/), [SiliconANGLE](https://siliconangle.com/2025/04/28/apiiro-debuts-dynamic-software-mapping-streamline-vulnerability-management), [Sequenced summary](https://sequenced.ai/articles/apiiro-blueprint). Help Net notes no independent benchmark and no named models.
- Secure Prompt enriches the prompt with Software Graph and Risk Graph context before it reaches the coding agent. The content of the enrichment is not public; the skill says output may come back nearly identical to input when the task is thin.

**Reading for AppIntel**
- Sequenced (a secondary summary) says the graph is the "evidence model" and the agent an interface over it, and cautions that missing edges are not proof of safety. AppIntel should keep "not observed" distinct from "absent" (proposal).
- Apiiro already covers a narrow slice of "intent to implementation": security guidance injected before generation. No per-claim evidence record is published.
- Reuse: nothing technical. The graph is closed and the patent gives no licence to the idea. Treat Apiiro as a reference for product framing only (proposal).

## 2. Privado

**Open core, verified in source.** `Privado-Inc/privado-core` (LGPL-3.0, Scala 3.4.1, sbt) is a pipeline on Joern:
- `build.sbt` depends on `io.joern` front ends (`x2cpg`, `javasrc2cpg`, `pysrc2cpg`, `rubysrc2cpg`, `kotlin2cpg`, more) at `joernVersion` 0.1.18, plus Go and .NET `astgen` helpers. It builds a code property graph (CPG), runs custom passes, and queries it with Joern's dataflow engine (`io.joern.dataflowengineoss`).
- Stages under `src/main/scala/ai/privado/`: `entrypoint/ScanProcessor.scala` runs a per-language processor from `languageEngine/{java,python,javascript,go,ruby,php,kotlin,csharp,c,...}`; `tagger/` marks nodes as sources (data elements), sinks (third parties, storages, logs, internal APIs) and collections; `dataflow/Dataflow.scala` computes source-to-sink paths; `policyEngine/PolicyExecutor.scala` and about twenty classes in `threatEngine/` evaluate policies and threats (for example `DataLeakageToLogs`, `PIIHavingDifferentRetentionPeriod`, `CookieConsentMgmtModule`, `PIIShouldNotBePresentInMultipleTables`); `exporter/` writes results.
- Output (`model/Constants.scala`): `.privado/privado.json` with top-level keys including `sources`, `sinks`, `collections`, `dataFlow`, `violations`, `probableSinks`, `gitMetadata`; intermediates `intermediate.json`, `fileLinkingMetadata.json`, `unresolved-flow.json`, `cpg.bin`, and an Excel audit report. A data-flow path is a list of excerpts with file name, line, column and code excerpt (`model/exporter/DataFlow.scala`), so each flow carries its trace. This is the closest thing to an evidence record we saw in open code.
- Rules are data. The rules repo `Privado-Inc/privado` has `rules/{sources,sinks,collections,policies,threats}`. A policy is YAML with id, name, `type: Compliance`, `action: Deny|Allow`, `dataFlow.sources` and `dataFlow.sinks` as regex ids (for example `Data.Sensitive.ContactData.*` to `Data.Sharing.Slack`), an optional repository filter, tags and a `fix` text (`rules/policies/prevent_contact_data_sharing_with_slack.yaml`). This is a clean model of "requirement as a data-flow constraint", close to what a GDPR pack needs.
- Not in the open core: a search of `privado-core/src/main` finds no records-of-processing logic and no LLM calls.

**Commercial layer, vendor claim**
- docs.privado.ai: the scan is local; it "creates a knowledge graph of personal data flows"; output is JSON and a cloud dashboard (data elements, data flow diagrams, data inventory, code analysis, issues). OSS supports Java (GA) and Python (alpha); enterprise covers all languages; the free cloud platform generates RoPA reports.
- [RoPA post](https://www.privado.ai/post/how-privado-uses-genai-to-automate-ropa-reports): static analysis gives a baseline; a GenAI step "strictly analyzes the results of the static code analysis and the code itself" for classification, flow mapping and RoPA text; fine-tuned open models run locally. It names processing activities, data subjects and purposes as RoPA elements and describes no check of GenAI output against the baseline.

**Reading for AppIntel**
- Copy (high confidence): deterministic extraction, rules as data, a policy layer, a flat export where each finding carries its path; AI only on extracted results.
- Reuse candidate (proposal, medium confidence): Joern behind an adapter. Joern's own license and maintenance were not checked here. `privado-core` is LGPL-3.0 Scala on the JVM; running it as a separate process lowers the licence burden, but that needs a legal check before any reuse (assumption). The rule files could seed a data-element taxonomy under the same check.
- Limits: the default branch has not moved since 2024-08-29 and `dev` since 2024-11-21, while the rules repo is active through 2026-10, so the OSS engine is only partly current. OSS language coverage is narrow per the docs. The export has no place for user-declared facts or AI hypotheses (verified by reading the export keys).

## 3. heyGRC

**Verified**
- `better-isms/heygrc-plugin` is a setup plugin. README: "This plugin does **not** review code on your machine"; reviews run in a GitHub App. Contents: per-agent manifests (`plugin.json`, `.claude-plugin`, `.codex-plugin`, `.cursor-plugin`, `gemini-extension.json`), one skill (`skills/review/SKILL.md`), setup text. No review logic to reuse.
- How reviews are driven (SKILL.md, README): install the GitHub App (read-only contents and metadata; read and write on checks and pull requests); a review runs on a pull request or when an owner, member or collaborator comments `/heygrc`. Output: inline findings with a control reference, a neutral check run that never fails, one sticky summary comment. Optional `PUT https://api.heygrc.com/v1/config` with a free-form `profile` JSON and a frameworks list (ISO 27001, SOC 2, GDPR, EU AI Act, DORA, NIS 2).
- [Team rules docs](https://docs.heygrc.com/docs/team-rules): rules live in `.heygrc.md`, read from the base branch so a PR cannot change its own rules; first 8,000 characters used, files over 64,000 skipped, and the review then runs without them and does not warn. The review is model-driven ("strong but not perfect recall"). In the vendor's own test, a convention-style rule was raised 0 of 17 times and the same rule written as a compliance control 4 of 4 times (vendor claim, tiny sample). Secret-shaped values are redacted before review.
- Contradiction inside the vendor's repository at commit `41512bf`: README says private repos are "free for 10 pull requests a month" and public repos get 500 reviews per organization per month; `skills/review/SKILL.md` says private repos are "free up to 25 reviews per month" with on-demand private reviews "$0.49 each". This explains the 10 versus 25 conflict in the original-reports digest: both figures are in current vendor text, so pricing stays unknown. Both texts say the check never blocks a merge (verified), which matches report 02.

**Reading for AppIntel.** heyGRC is an LLM reviewer over a diff, with context from a profile and a rules file. It keeps no application model and shows no trace. It confirms a GDPR-framed PR comment is commodity (report 02's claim, now verified for this vendor). Copy: rules from the base branch, a neutral advisory check status. Avoid: silent fallback when the rules file is unusable.

## 4. Kosli

**Data model (verified: [concepts page](https://docs.kosli.com/understand_kosli/concepts/))**

| Concept | Meaning |
|---|---|
| Flow | A repeatable process; container for runs |
| Flow template | Lists the artifacts and attestations every trail must contain; defines "compliant" |
| Trail | One run of the flow, with a caller-chosen id (commit SHA, PR number, ticket) |
| Artifact | A deliverable identified by SHA-256 fingerprint, not name or tag |
| Attestation | A record that a control ran, with its result, attached to a trail or artifact; optional evidence files |
| Environment, snapshot | A monitored runtime and periodic captures of what runs there |
| Environment policy | What may run in an environment; others flagged unless allowlisted |
| Audit package | Archive of metadata and evidence for a trail, artifact or attestation |

A trail is compliant only if every template item is present; a running artifact links to its trail through its fingerprint.

**CLI source (verified, `kosli-dev/cli` at `373995e`)**
- All attestation payloads share `CommonAttestationPayload` (`cmd/kosli/attestation.go`): artifact fingerprint, git commit info, repo info, attestation name, target artifacts, external URLs, origin URL, free-form user data, description, annotations, attachment upload id. Typed attestations add `is_compliant` (`attestGeneric.go`) or `type_name` and `attestation_data` (`attestCustom.go`).
- `attest decision` "record[s] a compliance decision against a control" with `control` and `is_compliant`; its help says the decision "is the evidence that a governance requirement was assessed" (`attestDecision.go`). `attest override` records a reason, the new status, the original attestation type and the control (`attestOverride.go`). Overrides are records, not edits.
- Built-in attestation commands include JUnit, Snyk, Sonar, Jira, pull requests (GitHub, GitLab, Bitbucket, Azure), in-toto, generic and custom (`cmd/kosli/attest*.go`).
- ADR `docs/adr/20260302-client-side-policy-evaluation.md` (status Proposed): the CLI embeds OPA/Rego; a policy must use `package policy` with an `allow` rule (`internal/evaluate/rego.go`). The authors say plainly that fetch, local evaluation and post-back "breaks the chain of trust" and that the target is server-side evaluation.
- The server is not in the repository: `docker-compose.yml` uses an image variable `KOSLI_SERVER_IMAGE` (assumption: closed platform; high confidence).

**Reading for AppIntel**
- Copy (high confidence): subject by content hash; process run, evidence and policy as separate records; requirements checked against a template of required evidence; overrides as auditable records with a reason. Rego with an `allow` rule plus violations is a candidate policy form (proposal).
- Avoid: an attestation's `is_compliant` is a boolean asserted by the reporter, and the CLI shows no check that the underlying tool was right (assumption from payload shape; not tested). AppIntel should require a verified claim to carry the deterministic result behind it.
- Gap that remains AppIntel's: Kosli has no code understanding. Its subjects are binaries and runtimes, not features or data flows.

## 5. HoundDog.ai

**Verified (repository)**
- `hounddogai/hounddog` holds docs, installers, a self-hosting compose bundle and generated lists; no scanner source and no license file. Install is `curl ... | sh` of a prebuilt binary from releases (the script falls back to a Google Cloud copy), and the CLI auto-updates at most daily unless disabled. Treat the scanner as closed; note the pipe-to-shell installer and auto-update as a supply-chain point for any adoption.
- `data-elements.md`: 103 data elements (33 high, 50 medium, 20 low sensitivity), generated 2026-12-08. `data-sinks.md`: sinks by language (Python, TypeScript, Java, C#/.NET, Go, Kotlin, Rust, Swift) with supported, partial and not-yet states. The README says "900+" sinks; the docs site says "800+" (vendor inconsistency).
- Report model (`sample-report.md`, dated 2026-01-29): data elements and their occurrences, sinks and their occurrences, dataflows classed safe or risky with severity, and a remediation section. Safe means a known-safe sink, or an unsafe sink with the element explicitly allowlisted. A small, readable fact model with an explicit allowlist.

**Vendor claim**
- Deterministic Rust engine; the same commit gives the same result; millions of lines "in under a minute" on a laptop; powers Replit's Security Agent at 100k daily scans; optional AI (Bedrock, Anthropic, OpenAI, Gemini, Azure OpenAI, or a HoundDog-managed model) that sees only each finding's dataflow trace and source file and reduces false positives; data map, dataflow triage and RoPA reports on the platform ([docs](https://docs.hounddog.ai/)). One third-party source mentions SARIF output; the vendor page we read does not (unverified).

**Reading for AppIntel.** HoundDog is the plainest statement of "deterministic facts, AI for reasoning", including scoping AI input to the trace. The digest says "free local deterministic scanner, not open source, 100+ data types": closed binary and 103 elements are confirmed; "free" was not checked (pricing not read). Not reusable as a component (no license, no source). Reusable as a spec: the data-element and sink taxonomy shape and the allowlist idea.

## 6. Aikido

**Verified (docs)**
- [Prioritisation page](https://help.aikido.dev/getting-started/core-functionalities/how-aikido-prioritizes-security-findings): a 0-100 score. Dependency and container CVEs start at CVSS times 10; SAST from the matched rule's base score; cloud from rule severity. Adjustments: ignore rules, environment (dev and staging lowered), data sensitivity, internet connectivity, CISA KEV (+5), public proof of concept (+1), EPSS rules, reachability (only an explicit "unreachable" auto-ignores), manual overrides (never re-scored). Banded Critical to Low. How SAST and cloud starting values are calibrated against CVSS is not explained, and that is the actual normalisation question.
- The Main Feed "groups similar issues"; how findings from different scanner types are matched is not stated. [SAST AutoTriage](https://help.aikido.dev/aikido-agent/sast-autotriage) order: reachability filtering before any LLM, Aikido-defined rules for most issues, reasoning models only for complex cases, then priority adjustment. What data goes to the LLM is not stated.

**Vendor claim**
- Combines open-source scanners with its own code and reports one issue rather than duplicates; internal evaluation says reasoning-based triage finds about twice as many false positives on complex cases, with no method or data. Aikido says it leads maintenance of Opengrep (a Semgrep fork); its container page lists AWS Inspector, Syft and Grype; a customer quote mentions Trivy and ZAP. We could not settle which engines run where.

**Reading for AppIntel.** Copy the order: deterministic reachability, then rules, then a model only for hard cases, each adjustment explainable. Normalising to one number loses provenance (assumption); AppIntel should keep per-finding provenance and not collapse to a score.

## 7. Escape and Pynt

**Escape (verified from docs)**
- [Multi-user testing](https://docs.escape.tech/documentation/dast/multi-user-testing/index.md): a "Main User" is the victim; other users and the public user replay the main user's eligible requests (successful exchange, at least one argument; DELETE is never replayed); ID enumeration tries object ids found in the crawl. A finding is raised when another user's response has the same fingerprint as the main user's, or by a custom detector, or by a plain-language policy that an LLM compiles into detection logic. Roles are free text and decide whether a test is privilege escalation or tenant isolation. Testing runs one way, from other users toward the main user.
- [Graph reasoning](https://docs.escape.tech/documentation/ai-pentesting/graph-reasoning/index.md): the graph is built from endpoints (parameters, auth, response shapes), data (shape and classification of values), identity (roles and permissions per run) and state transitions; nodes and edges are not specified. [Proof of exploit](https://docs.escape.tech/documentation/ai-pentesting/proof-of-exploit/index.md): a reporter agent reproduces each candidate on the live target and attaches request chain, screenshots, logs and a severity; whether this is deterministic is not stated. "Business-logic aware" is vendor marketing; the documented access-control mechanism is replay plus response comparison.

**Pynt (verified from docs)**
- [Overview](https://docs.pynt.io/documentation/api-security-testing/security-testing-overview.md): traffic from existing functional tests builds a model of the API; attacks derived from the model are run; an API is flagged only when an attack succeeds. "Near-zero false positives" is a vendor claim with no stated criteria.
- [Business logic tests](https://docs.pynt.io/documentation/api-security-testing/pynt-security-tests-coverage/business-logic-tests.md): cases BL001 to BL009 check whether one user can read or change another user's data, and whether identifiers are guessable; mapped to OWASP API1 and API5 and CWE-284, 285, 639. Inputs and verification are not described there.

**Reading for AppIntel.** Both support report 02's point that tenant isolation has a good deterministic oracle (user B's response equals user A's for A's object). They need a running app, several user credentials and valid traffic, so they sit beside a static model, not inside it (assumption, high confidence). Neither models intent; the expected rule comes from role labels or an LLM-compiled policy.

## Cross-product comparison

| Question | Apiiro | Privado | HoundDog | heyGRC | Kosli | Aikido | Escape, Pynt |
|---|---|---|---|---|---|---|---|
| Subject | Repos, software, runtime | Repo code | Repo code | PR diff | Artifacts, trails, environments | Many scan types | Running API |
| Fact source | DCA (vendor claim) | Joern CPG plus rules | Rust engine plus rules | LLM over diff | Reporter-asserted | Third-party engines | Replayed traffic |
| Where AI sits | Validation, prompt enrichment | RoPA text, classification | Optional, finding-scoped | Core of review | None seen | Late-stage triage | Policy compile, agent |
| Evidence per claim | Not public | Code path per flow (verified) | Trace in report (verified) | Quoted policy, no trace | Attestation plus attachment | Score and adjustments | Request chain (Escape) |
| Source we can read | Connector only | Core and rules | None | Setup plugin | CLI | None | None |

## What to copy, avoid, differentiate

**Copy (proposal)**
1. Extraction, rules as data, policy evaluation and export as separate steps (Privado).
2. Every flow carries its code path as evidence (Privado, HoundDog).
3. Subject by content fingerprint; process run, evidence and policy separate; overrides as records with a reason (Kosli).
4. Rules read from the base branch, not the change under review (heyGRC).
5. Deterministic reachability and rules before any model call; the model sees only the finding's trace (Aikido, HoundDog).
6. Behavioural findings counted only after the attack succeeds (Pynt, Escape).

**Avoid (proposal)**
1. LLM-only compliance review with no trace (heyGRC), and silent fallback when configuration is unusable.
2. A single number that hides which engine said what (Aikido).
3. Reporter-asserted booleans treated as verified (Kosli's attestation shape taken alone).
4. A closed scanner as a dependency (HoundDog, Apiiro).
5. Reading "no edge" as "no risk".

**Differentiate (proposal, medium confidence)**
1. One model that keeps observed facts, user declarations, AI hypotheses, verified claims and contradictions apart.
2. Claim-level traceability: each requirement result links to the facts and the oracle that produced it.
3. A requirements pack (GDPR first) evaluated against that model, with unknowns reported rather than defaulted.

## Where products already do what AppIntel proposes

- Code-derived personal-data flow map: Privado (verified in source) and HoundDog (vendor claim).
- GDPR RoPA from code: Privado and HoundDog (vendor claim; the Privado OSS core has none).
- GDPR requirements applied to PRs: heyGRC (verified in vendor repository and docs).
- Architecture graph with sensitive data and material changes: Apiiro (vendor claim; the patent describes the concept).
- Requirement as a source-to-sink policy: Privado `policies/*.yaml` (verified).
- Evidence ledger bound to commit and artifact: Kosli (verified in CLI source).
- Intent-aware prompt enrichment: Apiiro Secure Prompt (vendor claim; two tools verified in the skill).

## Licenses and maintenance

Apiiro connector Apache-2.0 (no logic). Privado core and rules LGPL-3.0 (core default branch stale since 2024-08; rules active 2026-10). heyGRC plugin MIT (no logic). Kosli CLI MIT (active, same-day commit). HoundDog repository has no declared license and the scanner is closed. Aikido, Escape and Pynt are closed.

## Remaining uncertainty

1. Apiiro's graph schema, DCA outputs and Secure Prompt content: only vendor and press summaries, as the vendor site was not machine-readable. We did not sign up or probe the service, per the brief.
2. Privado cloud: what the GenAI produces, how it is validated, whether it has any notion of declared or uncertain facts.
3. Joern's license and maintenance, and whether the LGPL Scala code can be consumed without linking. Not checked; needs its own ticket.
4. Aikido normalisation internals and engine list.
5. Escape and Pynt: whether findings are deterministic after reproduction; success criteria.
6. Kosli: server-side policy evaluation, flow-template format, snapshot cadence (not in the repository).
7. HoundDog: scanner licence terms, pricing, SARIF output.
8. heyGRC pricing differs inside its own repository (10 versus 25 free reviews).
