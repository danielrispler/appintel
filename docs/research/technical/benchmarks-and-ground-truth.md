# Existing benchmarks, test applications and ground truth

Status: draft
Date: 2026-12-08
Ticket: [#11](https://github.com/danielrispler/appintel/issues/11)

Labels used below: **verified** (read in the source, path or URL given), **vendor claim** (a project's statement about itself, not checked), **assumption** (my inference, not tested), **proposal**.

Repositories were shallow-cloned and only read; nothing was built, installed or run. Commit SHAs read are in section 3.

## Short answer

No existing benchmark measures what AppIntel needs. The security benchmarks label vulnerabilities, not architecture or personal-data flow. The only GDPR code benchmark found (GDPR-Bench-Android) labels Android spyware and malware, not ordinary applications. The architecture-recovery datasets are real but cover Java or C systems, and the microservice one covers Java/Spring only. So the independent ground truth is partial:

- **Architecture and data flow:** the 17 manually built data-flow diagrams of Java/Spring microservice apps in microSecEnD (verified), plus the published architecture of the candidate apps. Juice Shop ships a Threat Dragon data-flow model (verified). The OpenTelemetry demo publishes an architecture diagram on its website (verified). None of these covers TypeScript/Python/Go apps beyond those two.
- **Personal-data flow and GDPR behaviour:** almost none. Useful seeded items exist: Juice Shop has two GDPR challenges (data erasure, data export) with source in `routes/` (verified), and the OpenTelemetry demo has an `emitRawPii` flag that makes checkout and payment emit raw email and card data into telemetry (verified). These are a handful of items, not a benchmark.
- **Contamination:** every candidate is public and most are old and popular. Juice Shop is the most exposed (2014, public solutions guide). Mutation-style mitigations are documented, but one paper tested 20 mitigation strategies and found none clearly better than leaving the benchmark unchanged (verified, abstract only). Plan on post-cutoff or privately authored material for headline numbers.
- **Harnesses:** Inspect (epochs, response cache, re-scoring from logs) and promptfoo (response cache, `--repeat`) both cover recorded responses and repeated runs (verified from their documentation).

**Recommendation:** use the candidate apps as real subjects, but author the ground truth ourselves (business profile, expected GDPR requirements, personal-data map, expected architecture facts) and keep part of it private. Add a small set of freshly written or mutated applications for the contamination check. Section 9 lists what must be authored.

## 1. Question

Which existing applications and benchmarks give independent ground truth for architecture understanding, personal-data flow and GDPR-relevant behaviour; how likely is each to be memorised by current LLMs; and what must AppIntel author itself?

## 2. Alternatives considered

### 2.1 The brief's candidates

| Candidate | Languages and shape | Documented architecture or expected findings | License | Fit |
|---|---|---|---|---|
| `nextjs/saas-starter` | TypeScript, Next.js, Drizzle, Postgres, Stripe. About 3,600 lines of `.ts`/`.tsx`. Five tables in `lib/db/schema.ts` (users, teams, team_members, activity_logs, invitations). | README feature list only. No architecture document, no privacy documentation, no expected findings. | MIT | Small, realistic SaaS with real personal data (email, password hash, Stripe ids, activity log). Good subject, no ground truth. |
| `open-telemetry/opentelemetry-demo` | Polyglot: .NET, Java, Kotlin, Python, Go, C++, Ruby, Elixir, TypeScript, JavaScript, PHP, Rust; about 30 directories under `src/`. | Architecture diagram and language legend on opentelemetry.io; protobuf contracts in `pb/demo.proto`; 22 fault flags in `src/flagd/demo.flagd.json`. | Apache-2.0 | Strong for architecture and runtime behaviour; contains personal data types (address, email, card number) in `PlaceOrderRequest`. |
| `juice-shop/juice-shop` | TypeScript, Express, Angular. About 33,000 lines of backend `.ts`, 63 route files, 24 models, 118 challenges. | `threat-model.json` (Threat Dragon data-flow diagram: 5 actors, 3 processes, 3 stores, 5 boundaries, 15 flows), challenge catalogue with hints, `SOLUTIONS.md`. | MIT | Best documented. Most likely memorised. Vulnerable by design. |
| `OWASP/crAPI` | Java/Spring (identity), Python/Django (workshop), Go (community, gateway), Python (chatbot), React and nginx (web), MailHog. | `docs/crAPI_architecture.md`, `docs/challenges.md` (18 numbered challenges plus 3 secret), `openapi-spec/crapi-openapi-spec.json`. | Apache-2.0 | Good polyglot microservice subject. Its own architecture document says it is not meant to demonstrate architecture and "technically ... works as a monolith". |
| `kolega-ai/Real-Vuln-Benchmark` | Not an application. A scoring framework and labelled corpus: 208 repositories, 9,059 labelled vulnerabilities, Python, TypeScript/JavaScript, Java. | Per-repo `ground-truth/<repo>/ground-truth.json` with file, line range, CWE, evidence source. | Apache-2.0 | Labels vulnerabilities only. Useful as a harness pattern and as extra vulnerability labels on Juice Shop. Does not label architecture, personal data or GDPR. |

All statements in the table are verified from the cloned sources unless the sourcing column says otherwise. Paths are relative to each repository.

### 2.2 Further application candidates (not cloned; metadata only)

| Candidate | What is verified | What is not |
|---|---|---|
| `GoogleCloudPlatform/microservices-demo` (Online Boutique) | Apache-2.0, 21,249 stars, created 2018, active (GitHub API) | Content not read. Assumption: polyglot microservice system with published architecture. |
| `FudanSELab/train-ticket` | Apache-2.0, 933 stars, created 2018 (GitHub API). A Baylor dataset of endpoint and data-entity dependency matrices extracted from it is on Zenodo, CC BY 4.0 (https://zenodo.org/record/8106860). | Repository content not read. |
| `spring-petclinic/spring-petclinic-microservices`, `sqshq/piggymetrics` and 15 others | Each has a manually built data-flow diagram in microSecEnD (section 2.3). | Repositories not read. |
| `OWASP/NodeGoat`, `WebGoat/WebGoat` | NodeGoat Apache-2.0, last push 2024-06-15; WebGoat license reported as NOASSERTION by GitHub (GitHub API). Both appear in Real-Vuln ground truth (as `realvuln-nodegoat`, `realvuln-webgoat`). | Not read. Check WebGoat licence before use. |

### 2.3 Academic datasets

| Dataset | What it is | Verified from | Limits |
|---|---|---|---|
| **microSecEnD** (Schneider and others, MSR 2023) | 17 manually created data-flow diagrams of open-source Java/Spring microservice apps, with security annotations, model-to-code traceability, rule mappings. Directories in `dataset/` include `spring-petclinic_spring-petclinic-microservices`, `sqshq_piggymetrics`, `ewolff_microservice`. Zenodo archive https://zenodo.org/records/7714926. | Clone at `63653e0`; arXiv 2412.08352 (HTML) | Java/Spring only. 63 endpoints were added later by one author and checked by another, and some paper authors also wrote the original set (arXiv 2412.08352). The repository `LICENSE` is an Apache-2.0 text headed "Copyright 2021 Google LLC", while GitHub reports NOASSERTION. Confirm the licence with the authors before redistributing. Data-flow diagrams model flows between services, not personal-data categories. |
| **Comparison of Static Analysis Architecture Recovery Tools for Microservice Applications** (Schneider and others, arXiv 2403.06941 registered report; 2412.08352 full paper; Empirical Software Engineering vol. 30) | Runs published recovery tools against the microSecEnD diagrams and reports precision, recall, F1. | arXiv abstract pages, 2412.08352 HTML | A reusable method for scoring recovered architecture against a diagram. Tool results are not ground truth. |
| **Curated dataset of microservices-based systems** (Rahman, Panichella, Taibi, arXiv 1909.03249) | 20 open-source microservice projects with inter-service calls and dependencies. | arXiv abstract page | The abstract page gives no dataset URL, and the dataset licence was not found. Not used further. Reported as CC BY-NC-SA 4.0 only by a search summary (unverified). |
| **Microservice Dependency Matrix** (Abdelfattah and Cerny, Zenodo 8106860) | Endpoint and data-entity dependency matrices for TrainTicket. | Zenodo record page | One system. CC BY 4.0. Data-entity dependencies are the nearest thing to a data-flow label found. |
| **Classic architecture-recovery ground truths** (Garcia and others, ICSE 2013; Lutellier and others, Purdue) | Ground-truth architectures for Bash, ITK, Chromium, Hadoop, ArchStudio in RSF format. | https://www.cs.purdue.edu/homes/lintan/ArchRecovery | C/C++/Java systems that are large, old and certainly in training data. Licence terms are in a separate disclaimer file I could not read. Authors report about 100 hours of expert work per ground truth for medium systems (search summary, unverified). |
| **ClassLAR dataset** (He and others, arXiv 2512.15980) | 20 popular Java projects with module ground truth derived from JPMS module declarations. | arXiv abstract page | No dataset link on the abstract page. Java-only and module-level, not application architecture. |
| **GDPR-Bench-Android** (Ran, Zhang, Tang, arXiv 2511.00619) | 1,951 annotated violation instances, 15 repositories, 23 GDPR articles, file/module/line levels; 11 methods compared. | arXiv abstract, clone at `78958b9` (`GDPR_dataset.json`, `README.md`) | The 15 repositories are Android RAT and spyware apps (`repos/AndroRAT`, `Android_Spy_App` and others), which violate GDPR by design. The arXiv abstract does not say this; the README does. Annotator process is described as "expert-annotated" in the README (vendor claim); the guidelines file it cites (`docs/annotation_guidelines.md`) was not checked. 6 stars, last push 2025-10-29. MIT. Not representative of web or backend applications. |
| **CompliBench** (same authors, arXiv 2511.00624) | Same format for LGPD, PDPA, PIPEDA. | arXiv abstract page | Not GDPR. Repository `Haoyi-Zhang/CompliBench` not read. |
| **PrivacyPR** | Reported as 4,131 pull requests with reintroduced privacy defects. | Only a secondary news summary (casrai.org) | No primary paper found. Treat as unverified; do not cite until a paper or repository is located. |
| **PrivaCI-Bench** (arXiv 2502.17041) | Legal and contextual-integrity compliance on court cases and policies. | Search result only | Not code. Not read. |

Gap, verified by the searches above: no dataset was found that gives personal-data-flow ground truth (which personal data, collected where, stored where, sent to whom) for a general web or backend application. This is an absence-of-evidence finding from a limited search, not proof.

### 2.4 Real products that publish privacy documentation (candidate independent expectations)

| Product | What is published | Verified | Gap |
|---|---|---|---|
| Nextcloud (AGPL-3.0, created 2016) | Admin manual has a GDPR section with subpages: personal data stored, responding to data subject requests, data retention, helpful apps, cookies. | https://docs.nextcloud.com/server/latest/admin_manual/gdpr/index.html (overview only) | Subpages not read (one fetch returned 404). Very large codebase. Document describes data held, and could serve as an expected data map. |
| Matomo (GPL-3.0, created 2011) | GDPR Manager features: access, withdrawal of consent, portability, objection, erasure, anonymisation of IPs and historical data. | https://matomo.org/gdpr/ (this is vendor marketing, so vendor claim) | Page does not state retention periods. |
| WordPress core (GPL-2.0) | Documented personal-data exporter filter `wp_privacy_personal_data_exporters`. | https://developer.wordpress.org/plugins/privacy/adding-the-personal-data-exporter-to-your-plugin/ | Eraser hook page not read. PHP, very large. |
| Juice Shop | GDPR Data Erasure and GDPR Data Theft challenges, with source `routes/dataErasure.ts`, `routes/dataExport.ts`, `views/dataErasureForm.hbs`. | `data/static/challenges.yml` lines 516 to 536; routes | Challenges describe security flaws, not a full compliance picture. |

Assumption: privacy documentation written by a vendor describes intended behaviour, so it measures claim-versus-code agreement, not compliance. Do not treat it as a legal gold standard.

## 3. Repositories and paths read (commit or version)

| Repository | Commit read | Commit date | GitHub metadata (API, 2026-12-08) |
|---|---|---|---|
| nextjs/saas-starter | `6e33e58b1e553a41fe22e6b941a7229a002de361` | 2025-12-11 | MIT; 16,288 stars; created 2024-09-10 |
| open-telemetry/opentelemetry-demo | `a0ee7bd6c26c3a0489be327331a82754e4b95e45` (`.env`: `IMAGE_VERSION=3.1.0`) | 2026-12-08 | Apache-2.0; 3,491 stars; created 2022-04-26 |
| juice-shop/juice-shop | `bbcf269708853b5b0456566e66f812e9104117cc` | 2026-11-28 | MIT; 14,696 stars; created 2014-09-19 |
| OWASP/crAPI | `b5fc307f3e5f875809b095b771108ef342a33724` (`VERSION` 1.1.5) | 2026-09-09 | Apache-2.0; 1,663 stars; created 2021-02-03 |
| kolega-ai/Real-Vuln-Benchmark | `d376b96b64337de19e01e17a51ddb2f54814f432` (benchmark version 3.1.1) | 2026-11-27 | Apache-2.0; 43 stars; created 2026-03-12 |
| Haoyi-Zhang/GDPR-Bench-Android | `78958b99c10544ce10ac94f7018c7b986169cdd3` | 2025-10-29 | MIT; 6 stars; created 2025-10-20 |
| tuhh-softsec/microSecEnD | `63653e09177b6d757eada4521f8bace8a8c20766` | 2025-01-06 | NOASSERTION (see 2.3); 8 stars |

Clones are in the session scratchpad under `research/benchmarks-and-ground-truth/`, outside the repo. Because the OpenTelemetry demo and Juice Shop move quickly, any evaluation must pin a commit; the SHAs above are valid pins for this research only.

## 4. Implementation details per candidate

**Juice Shop** (verified, `threat-model.json`): a Threat Dragon file with a "High Level Data Flow" STRIDE diagram. Its `diagramJson.cells` hold 5 `tm.Actor`, 3 `tm.Process`, 3 `tm.Store`, 5 `tm.Boundary` and 15 `tm.Flow` elements. The file is 31,858 bytes. It is a hand-drawn, high-level model that was not checked against the code, so it is a source of architecture facts, not a complete answer key. The 118 challenges in `data/static/challenges.yml` map to concrete code locations, and `SOLUTIONS.md` and the public Pwning guide document them. Real-Vuln adds 145 labelled findings on a fork (`kolega-ai-dev/realvuln-juice-shop`, commit `3b178fd`, 45,003 lines) with `human_authored` provenance.

**OpenTelemetry demo** (verified): services are listed in section 2.1; architecture and language legend are on https://opentelemetry.io/docs/demo/architecture/. The page has no service table, and languages appear only as diagram colours. `pb/demo.proto` defines `Address`, `CreditCardInfo` (number, CVV, expiry) and `PlaceOrderRequest` (user id, address, email, credit card). `src/flagd/demo.flagd.json` defines 22 flags, among them `emitRawPii`, default `off`, described as emitting raw `user.email`, `demo.payment.card_number` and `demo.payment.card_cvv` from checkout and payment, "independent of collector-side redaction which always runs". That gives a known personal-data leak path into telemetry that is toggled by configuration. Observing it needs runtime analysis; we did not run the demo.

**crAPI** (verified): `docs/challenges.md` lists 18 challenges grouped by OWASP API risk, several of which are personal-data issues (BOLA on another user's vehicle, "Find an API endpoint that leaks sensitive information of other users"). `openapi-spec/crapi-openapi-spec.json` is an API contract. The architecture document is prose with a single image and no component list; the compose files in `deploy/` and the `services/` tree are the better source of truth. Counting lines of `services/community` includes vendored Go dependencies, so size figures are not meaningful there.

**saas-starter** (verified): a compact Drizzle schema in `lib/db/schema.ts` with migrations in `lib/db/migrations`. It has no seeded flaws and no documentation of expected findings.

**Real-Vuln-Benchmark** (verified, `README.md`): ground-truth JSON schema with `is_vulnerable`, `primary_cwe`, `acceptable_cwes`, file, line range, severity and an evidence block. Matching is file + CWE + line tolerance of 10 lines. Entries marked `is_vulnerable: false` are false-positive traps (283, Python only). `scoring: "non_scoring"` marks unsettled locations that are excluded from scores. A quality gate asks for at least one trap per five true entries. The harness has pinned commit SHAs in `benchmark-manifest.json`, a content-hashed prompt version stamped into each run, a `--runs` option with mean and standard deviation, `--dry-run` cost estimates and a `--max-total-cost` limit. These design ideas are reusable for AppIntel's own benchmark (proposal), whatever we decide about the data.

## 5. Contamination

None of this was measured. Running a memorisation probe needs model calls, and the project rules require explicit approval for API spend.

Ordering by exposure (assumption, from age, popularity and published solutions; GitHub figures above):

| Candidate | Exposure | Reason |
|---|---|---|
| Juice Shop | Highest | Created 2014; 14.7k stars; public solutions guide, challenge hints and `SOLUTIONS.md` in the repo. Real-Vuln labels it `human_authored` and "pre-LLM" (verified in its ground truth), which says the code was not LLM-written, not that models have not seen it. |
| OpenTelemetry demo | High | 2022; widely copied; documentation on opentelemetry.io. Changes daily, so recent code is newer than any model cutoff, but the architecture is stable. |
| saas-starter | Medium to high | 2024; 16k stars; widely forked as a template. Small enough to memorise structurally. |
| crAPI | Medium | 2021; 1.7k stars; solutions are published but the audience is smaller. |
| microSecEnD apps (petclinic, piggymetrics and others) | High | Popular Java teaching projects. The diagrams are less likely to be memorised than the code. |
| Classic Purdue systems (Bash, Chromium, Hadoop) | Very high | Decades old. |
| GDPR-Bench-Android | Unknown | Dataset released 2025-10; repositories are older. |

Documented techniques and their evidence:

- **Context-free probe.** Liang, Garg and Moghaddam (arXiv 2506.12286, abstract page via search; second-hand figures) ask a model to name the buggy file from the issue text and repository name only. Reported: up to 76% on SWE-Bench-Verified versus about 53% on repositories outside it. A similar probe for AppIntel would ask a model for the architecture or data stores of a named repository with no code, and compare with unseen applications (proposal; costs API money).
- **Post-cutoff data.** LiveCodeBench (arXiv 2403.07974) tags problems with release dates and scores models only on problems newer than their cutoff; it reports a performance drop on newer problems for one model (verified from abstract page via search). For AppIntel the equivalent is a commit made after the model's cutoff, or a seeded change we author after the cutoff (proposal).
- **Mutation.** Guan and others (arXiv 2503.06643) apply semantic-preserving mutations, including variable renaming, to code benchmarks; all 10 models scored lower and rankings shifted (verified, abstract). Sun and others (arXiv 2503.16402) tested 20 benchmark-update strategies on 10 models and 5 benchmarks and found none significantly better than the unchanged benchmark (verified, abstract). Both studied function-level tasks, not repository architecture, so neither result transfers directly (assumption).
- **False-positive traps** (Real-Vuln's own mitigation). Its design document argues that memorising known vulnerabilities does not help avoid traps (`docs/superpowers/specs/2026-03-26-realvuln-paper-design.md`, line 227; vendor claim) and that post-cutoff repositories are planned for a later version (`paper/sections/discussion.tex`).
- **Authored absent facts.** Renaming domain terms, moving personal-data fields to different tables, or adding an undeclared third-party call to a known app creates facts no model has seen. This follows from the above but is not tested anywhere I found (proposal).

## 6. Evaluation harnesses

| Harness | Recorded responses | Repeated runs | Verified from |
|---|---|---|---|
| Inspect (`UKGovernmentBEIS/inspect_ai`, MIT, 3,470 stars) | Response cache keyed on model, prompt, epoch, config and tools; one-week default expiry, configurable; stored as JSON Lines. Eval logs can be scored later with `inspect score` (name verified, mechanism not described on the page). | `--epochs`, reducers `mean`, `median`, `mode`, `max`, `at_least_n`, `pass_at_k`, `pass_k_k` | https://inspect.aisi.org.uk/caching.html, https://inspect.aisi.org.uk/options.html |
| promptfoo (`promptfoo/promptfoo`, MIT, 28,137 stars) | Disk cache at `~/.promptfoo/cache`, 14-day expiry, errors not cached. | `--repeat N`, each index with its own cache namespace, so reruns reproduce | https://www.promptfoo.dev/docs/configuration/caching/ |
| Real-Vuln `llm-bench` | Run manifests and per-run metrics in the repo (`llm-bench/run-manifests/`). Replay of recorded responses was not found. | `--runs 3` with mean and standard deviation; content-hashed prompts | `README.md`, `llm-bench/README.md` |
| DeepEval (`confident-ai/deepeval`, Apache-2.0) | Not read | Not read | GitHub API metadata only |

Notes: caches replay model calls, so a recorded run is a regression test for the harness, not a measure of the model's variance. Variance needs fresh calls per epoch, which Inspect achieves by putting the epoch number in the cache key (verified). Real-Vuln's agentic mode runs in containers with the network disabled and repositories mounted read-only (README, vendor claim), which is a sensible pattern for analysing untrusted repositories.

## 7. License and maintenance summary

| Item | License | Maintenance (GitHub API, 2026-12-08) |
|---|---|---|
| saas-starter | MIT | Last push 2025-12-11 |
| opentelemetry-demo | Apache-2.0 | Active daily |
| juice-shop | MIT | Last push 2026-11-30 |
| crAPI | Apache-2.0 | Last push 2026-11-09 |
| Real-Vuln-Benchmark | Apache-2.0 | Last push 2026-11-27; 43 stars, young (created 2026-03) |
| GDPR-Bench-Android | MIT | Last push 2025-10-29; 6 stars |
| microSecEnD | unclear (Apache-2.0 text, NOASSERTION) | Last push 2025-01-06 |
| Microservice Dependency Matrix | CC BY 4.0 | Static Zenodo record |
| Inspect, promptfoo | MIT | Active |

Licenses of the application subjects permit reading and analysing them. None of that grants rights over data collected about personal behaviour; no real personal data is in any of these repositories (assumption: seed data is fictional, not checked).

## 8. Limits and risks

- **Wrong target.** Real-Vuln, Juice Shop and crAPI are built around security flaws. An engine tuned to them may learn security-scanner behaviour. GDPR obligations (lawful basis, retention, processors, transfers) are mostly not code properties, so these apps say little about them.
- **Deliberately vulnerable applications.** Reading is safe. Running them needs isolation; the project is read-only at this stage.
- **Documentation as ground truth is weak.** Juice Shop's threat model is high level and unchecked. crAPI's architecture page is vague. The OTel demo's diagram carries no data-flow or personal-data labels. Expect to correct or extend each by hand.
- **Moving targets.** The OTel demo and Juice Shop change often; unpinned runs are not comparable.
- **Real-Vuln scale claims are vendor claims.** 208 repositories and 9,059 vulnerabilities come from its README; I verified the schema and the Juice Shop file (145 findings), not the totals. It is a company-run benchmark (Kolega) with 43 stars.
- **GDPR-Bench-Android validity.** The reported best file-level accuracy is 17.38% and best multi-label macro-F1 is 5.75% (arXiv abstract via search), so even the benchmark authors' methods score low; annotation quality is unchecked and the subjects are malware.
- **Search coverage.** The literature search was a few web queries, not a systematic review. A missed dataset is possible, especially for privacy data-flow (for example static taint-analysis tool evaluations).

## 9. Ground truth that does not exist and must be authored

1. **Business profile and applicability.** For each subject application, an independently defined profile (who the operator is, which users, which jurisdiction, which processors) and the expected set of applicable GDPR requirements. No existing source provides this.
2. **Personal-data map.** Per application: personal-data categories, where each is collected, stored, logged, sent out, and who can read it. Only the seeded OTel and Juice Shop items above exist.
3. **Expected requirement outcomes.** For each requirement, expected status (supported, partial, contradicted, unknown) with the code location that justifies it. The nearest existing artefact is GDPR-Bench-Android, and only for Android malware.
4. **Architecture facts for the non-Java candidates.** Components, entry points, stores, external calls and data flows for saas-starter, crAPI, Juice Shop and OTel demo, at a level a reviewer can check. Reusable formats: microSecEnD diagrams and Threat Dragon.
5. **Change and regression cases.** Seeded edits that should flip a requirement (adding a tracker, removing a deletion path) plus the expected re-evaluation. Nothing found in the literature for GDPR; PrivacyPR (unverified) may be related.
6. **Negative cases.** Code that looks privacy-relevant but is compliant, in the style of Real-Vuln's false-positive traps. Real-Vuln has none for TypeScript/JavaScript (README, "Not Yet Implemented").
7. **Unseen subjects.** At least one application written or substantially mutated after the model cutoff, kept private, for contamination control.
8. **Repeat-run baselines.** Expected answer stability per question, which needs a first batch of runs to define.
9. **Evidence-quality labels.** Whether a cited location actually supports a claim; no benchmark found labels this.

## 10. Recommendation and remaining uncertainty

**Recommendation (proposal).**

1. Use saas-starter, crAPI and the OpenTelemetry demo as the first subject applications, with Juice Shop as a fourth only for the seeded GDPR challenges, and pin each to a commit.
2. Author the ground truth in section 9 ourselves, in a machine-readable format modelled on Real-Vuln's schema (pinned SHA, evidence source, acceptable alternatives, traps, non-scoring entries, ground-truth version and hash).
3. Seed GDPR-relevant changes into private forks, including at least one post-cutoff change, rather than relying on public documentation.
4. Use microSecEnD with a Java/Spring subject only if Java depth is chosen for the PoC; it is the only independent architecture ground truth found.
5. Build the evaluation on Inspect or promptfoo for recorded responses and repeated runs, instead of writing a harness (decision for the harness ticket).
6. Defer a memorisation probe until the user approves API spend; run it once on the chosen subjects and on one unseen application.

**Remaining uncertainty.**

- Memorisation level of each candidate: not measured.
- Whether better GDPR or data-flow datasets exist: search was limited; PrivacyPR could not be traced to a primary source.
- microSecEnD licence, and the full content of Real-Vuln's totals, Matomo/Nextcloud privacy subpages and the GDPR-Bench-Android annotation guidelines: not verified.
- Whether the OTel demo `emitRawPii` behaviour and the Juice Shop erasure and export flows are visible to the analysis engines chosen later: depends on tooling not yet selected.
- Whether authored ground truth, produced by us, will be accepted as "independent": the map notes require independently defined profiles, so the profiles should be written before the engine's output is seen.
