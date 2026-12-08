Status: draft
Date: 2026-12-08
Ticket: [#8 Requirement, control and evidence models, and policy engines](https://github.com/danielrispler/appintel/issues/8)

# Requirement, control and evidence models, and policy engines

Marks used below: **[V]** verified in a primary source (path or URL given), **[VC]** vendor claim (the project's own README or docs, not checked against behaviour), **[A]** assumption, **[P]** proposal. I read source only. Nothing from any cloned repository was built, installed or run, so every statement about runtime behaviour is from code, docs or tests as written, not observed.

## Short answer

1. No single option covers the need. Nothing examined can express "unknown" as a result, an applicability condition as an expression, and machine-verifiable evidence together.
2. **Adapt OSCAL** as an interchange and export shape only. Its catalog and control model is a good vocabulary for requirements, but its assessment `status` has only `satisfied` and `not-satisfied`, and applicability is only a prose-plus-property convention. Its tooling is Java, with no mature Rust library found.
3. **Adopt SARIF 2.1.0** as the findings carrier. Its `result.kind` already has `pass`, `fail`, `open` (insufficient information), `review` and `notApplicable`.
4. **Adopt in-toto Statement v1** as an optional signed envelope for a result bundle, with a custom predicate. Do not use it as the internal model.
5. **Learn from, do not adopt**: Probo (a Go SaaS GRC app whose controls are human-managed, with no machine verification), ASVS (the level scheme and the JSON/CycloneDX export, but CC BY-SA 4.0), Cedar (authorization-shaped, allow/deny only), CEL (its value/error/unknown evaluation result is a good model, but cel-rust has no unknown support).
6. **Policy engine**: the best fit is Rego, evaluated by **Regorus** (Rust, MIT) behind an adapter, with OPA (Go, Apache-2.0) as the reference and fallback. Regorus is the only candidate with Rust-native embedding, Rego compatibility and a partial-evaluation/explanation effort, but that effort is default-off, pinned to OPA v1.2.0 conformance (OPA is at v1.23.0), and its producer API is "later work".
7. Own the core model (requirement, applicability, check, evidence, result). Do not let any external schema define it.
8. The heyGRC plugin does not encode framework checks at all (see section 9). It is a closed server-side GitHub App; the framework logic is not inspectable.

## 1. Alternatives and what each is for

| Candidate | What it is | Role I recommend |
|---|---|---|
| OSCAL 1.2.3 | NIST metaschema-defined models: catalog, profile, mapping, component-definition, SSP, assessment plan/results, POA&M | Adapt (export/import) |
| Probo | MIT Go GRC platform | Learn only |
| ASVS 5.0.0 | Requirements list with levels, in JSON/CSV/XML/CycloneDX | Learn; possibly a second pack |
| SARIF 2.1.0 | OASIS static-analysis result format | Adopt as findings carrier |
| in-toto attestation v1 | Signed statements about subjects | Adopt, optional envelope |
| OPA / Rego | Reference policy engine, Go | Reference and fallback |
| Regorus | Rego interpreter, Rust | Primary candidate behind an adapter |
| Cedar | Authorization policy language, Rust | Learn only |
| CEL (cel-spec, cel-rust) | Expression language | Learn only |
| heyGRC plugin | Installer for a hosted GitHub App | Nothing to reuse |

## 2. Repositories read, with commit

Shallow clones, read only, in the session scratchpad. SHAs are the heads read on 2026-12-08.

| Repo | Commit | Version / release | License |
|---|---|---|---|
| usnistgov/OSCAL | `2b6c31a9c9f825d1c021689f4941df0d07458239` (2026-12-01) | v1.2.3 (2026-08-07) | CC0 1.0 plus NIST fair-use notice (`LICENSE.md`) |
| getprobo/probo | `6279648ab04444d9b006b0c5aabba76730c3797d` (2026-12-08) | probod v0.365.0 | MIT (`LICENSE`) |
| OWASP/ASVS | `55c2dab2cbfc9b80c8e838c114febf3b9dea733d` (2026-12-08) | 5.0.0 | CC BY-SA 4.0 (`LICENSE.md`) |
| in-toto/attestation | `50bf01716982189898823e90586075f37cd9bb7d` (2026-10-21) | v1.2.0 (2026-03-18) | Apache-2.0 |
| oasis-tcs/sarif-spec | `1742a253eb654bf8a4ed7c60eaef7412b2c23553` (2026-10-15) | SARIF 2.1.0 CS; 2.2 in progress | OASIS IPR terms (`LICENSE.md`) |
| open-policy-agent/opa | `964d30fbd5be935e60dfdca7d449cde7349b724d` (2026-12-08) | main is 1.24.0-dev; release v1.23.0 | Apache-2.0 |
| microsoft/regorus | `d55cb5df6af6cca59b8ab2f989ba12d23710dce4` (2026-12-04) | 0.15.0 | `LICENSE` is MIT; `Cargo.toml` says `MIT AND Apache-2.0 AND BSD-3-Clause` |
| cedar-policy/cedar | `83cf0081995b66acaad87d652b5195fcce11c749` (2026-12-04) | cedar-policy 4.15.0 | Apache-2.0 |
| cel-rust/cel-rust | `bf9d201c4d80292872830b5e57a5c0544d9850d9` (2026-11-28) | cel 0.16.0 in `Cargo.toml`; release v0.16.1 | MIT |
| google/cel-spec | `4edab63ee49062ba5d171b06244041b28e0c3b6b` (2026-12-04) | no release read | Apache-2.0 |
| better-isms/heygrc-plugin | `41512bf65a165351a4055df5729a402ccab5f340` (2026-10-21) | n/a | MIT |

Release dates and license identifiers come from `gh api repos/<owner>/<repo>` and `/releases/latest` **[V]**. Licenses were also checked in each `LICENSE` file **[V]**.

## 3. OSCAL

**What the models contain [V]** (all from `src/metaschema/*.xml` at the SHA above):

- Catalog (`oscal_catalog_metaschema.xml`): `catalog` > `group` > `control`, with `part`, `parameter`, `props`, `links`. Controls can nest (enhancements).
- Profile (`oscal_profile_metaschema.xml`): `import` with `include-all` or `select-control-by-id`, `merge`, parameter setting and `modify`. This is how you select and tailor a catalog.
- Mapping (`oscal_mapping-common_metaschema.xml`): `map` with a `relationship`, `confidence-score`, `coverage`, `gap-summary`. Useful for GDPR-article-to-control mapping.
- Component definition (`oscal_component_metaschema.xml`): `defined-component` with `control-implementation` and `implemented-requirement`.
- Assessment results (`oscal_assessment-common_metaschema.xml`, `oscal_assessment-results_metaschema.xml`): `result` holding `observation`, `finding`, `risk`.

**Applicability [V]**: there is no expression-valued applicability condition. The only support is (a) an allowed prop value `status=conditional`, "only applicable under certain conditions described in the remarks" (`oscal_catalog_metaschema.xml:294`), and (b) the implementation state `not-applicable`, "as justified in the remarks" (`oscal_implementation-common_metaschema.xml:347`). Both are prose. Profiles select controls statically by id, not by a predicate over facts. A `parameter-constraint` has a `test/expression` field "expected to be evaluated by a tool" (`oscal_control-common_metaschema.xml:209-214`), but that constrains parameter values, not applicability.

**Evidence and results [V]**:
- `observation` (`oscal_assessment-common_metaschema.xml:891`) has `method` (`EXAMINE`, `INTERVIEW`, `TEST`, `UNKNOWN`; "UNKNOWN" is only for converting historic content), `type`, `origin` (the tool or person), `subject`, `relevant-evidence` with `href`, `collected` (required) and `expires` (optional). This is a good evidence shape, including freshness.
- `finding-target` has a required `status` with `state` in `{satisfied, not-satisfied}` and a `reason` token (`pass`, `fail`, `other`, other values allowed) (`:771-800`). There is **no unknown or not-assessed state** at the objective level. `reason=other` is the nearest escape hatch.

**Tooling [V/VC]**:
- Release assets include JSON and XML schemas per model (`oscal_catalog_schema.json`, `oscal_assessment-results_schema.json`, and others) via `gh api repos/usnistgov/OSCAL/releases/latest` **[V]**.
- The reference CLI is `usnistgov/oscal-cli` (Java, Maven `pom.xml`); its latest release v1.0.3 is from 2024-02-02 though commits continue (pushed 2026-12-03) **[V]**. `liboscal-java` is likewise v3.0.3 from 2024-02-01 **[V]**.
- Rust: crates.io search for "oscal" shows `roscal_lib` 0.1.0 (last updated 2024-02), `oscal` 0.2.0 (about 934 downloads) and a few unrelated crates **[V]** (crates.io API). I did not read their source, so their completeness is unknown **[A: immature]**.

**Weight for a local CLI [A]**: the complete model is large (about 15 metaschema files). Producing a subset of JSON (catalog, assessment-results) by serialising our own types is cheap. Consuming arbitrary OSCAL, resolving profiles, or validating needs Java tooling or a Rust re-implementation.

**License [V]**: public domain / CC0 in the US and CC0 worldwide, with a "carry a notice if modified" and "acknowledge NIST" condition on the data (`LICENSE.md`). Compatible with any product licence.

**Maintenance [V]**: very active (v1.2.3 patch release 2026-08-07, commits 2026-12-01).

**Verdict**: adapt. Use OSCAL names and nesting where free, emit OSCAL `catalog` and `assessment-results` as an export, and put the unknown state in `finding-target.status.reason` (for example `unknown`, allowed by `allow-other="yes"`) with `state=not-satisfied`. That mapping is lossy and must be stated in the export **[P]**.

## 4. Probo

**Where [V]**: schema in `pkg/coredata/*.go` (`db:` struct tags) and `pkg/coredata/migrations/*.sql`. Server code in `pkg/probo` (services), API in `pkg/server/api/{console,mcp,...}`, CLI in `pkg/cli` and `cmd`.

**Model [V]**:
- `Framework`: `reference_id`, `name`, `description`, logos (`framework.go`).
- `Control` (a framework requirement, for example an ISO clause): `section_title`, `framework_id`, `name`, `description`, `best_practice` (bool), `not_implemented_justification`, `maturity_level` in `NONE, INITIAL, MANAGED, DEFINED, QUANTITATIVELY_MANAGED, OPTIMIZING` (`control.go`, `control_maturity_level.go`).
- `InternalControl` (the organisation's own measure; renamed from `measures` in migration `20261006T092010Z.sql`): `state`, `control_type` in `PREVENTIVE, DETECTIVE, CORRECTIVE`, `nature` (only `MANUAL` was seen in `internal_control_nature.go`'s first lines; I did not list the rest), `operating_mode`, `evidence_cadence`, `testing_cadence`, `next_evidence_due`, `next_test_due`, `implementation_status` in `NOT_IMPLEMENTED, IN_PROGRESS, IMPLEMENTED, OPERATING`, owner and reviewer (`internal_control.go`). Linked to framework controls through `controls_internal_controls`.
- `Evidence`: `internal_control_id`, optional `task_id`, `state` in `REQUESTED, FULFILLED`, `type` in `FILE, LINK`, `url`, a file id, an AI-written `description` with `description_status` (`evidence.go`, `evidence_state.go`, `evidence_type.go`, `pkg/probo/evidence_description_worker.go`).
- `Task`, `Finding`, `Audit`, `Risk`, `ApplicabilityStatement` (a `StatementOfApplicability` row per control with boolean `applicability` and free-text `justification`, `applicability_statement.go`), and `ControlObligation` with `ObligationType` `LEGAL` or `CONTRACTUAL`.

**What it does not have [V by absence]**: no policy or rule language, no machine verification of evidence against a requirement, no unknown state (an evidence item is requested or fulfilled; a control has an implementation status). A grep of `pkg`, `cmd`, `apps`, `data` for "gdpr" found only `pkg/cookiebanner/*` and `pkg/cmd/obligation/create/create.go`, so there is no shipped GDPR requirements pack in this repo **[V]**; `data/mitigations.json` maps measures to ISO 27001 and SOC 2 control ids only (as the first entry shows) **[V]**.

**API [V]**: GraphQL (`contrib/merge-graphql-schema.sh`, `pkg/server/api/console`) and an MCP server (`pkg/server/api/mcp`). Not read in depth.

**License [V]**: MIT (`LICENSE`). **Maintenance [V]**: very active (probod v0.365.0 on 2026-12-07; schema renamed in October 2026, so the model is still moving).

**Verdict**: learn only. Worth copying as ideas: the separation of framework control from internal control, evidence cadence and next-due dates, applicability statement with justification, and obligation typing. The code is a multi-tenant Go web application with Postgres; reusing it would conflict with "local CLI, no premature platform". The human-managed workflow also assumes a person asserts implementation status, the opposite of our evidence-backed model **[A]**.

## 5. OWASP ASVS 5.0.0

**Formats [V]** (`5.0/docs_en/`): `…en.json` (nested chapter > section > requirement with `Shortcode`, `Description`, `L`), `…en.flat.json` (fields `chapter_id, section_id, req_id, req_description, L`), `.csv`, `.xml`, and `…en.cdx.json` (CycloneDX 1.6 with `declarations.standards`). Version-to-version mapping files in `5.0/mappings/*.yml`. The generator is `5.0/tools/export.py` and `cyclonedx.py`.

**Level scheme as applicability [V]**: each requirement carries one level `L` in `{1,2,3}`. Counts from the flat JSON: 345 requirements, L1 70, L2 183, L3 92. `en/0x03-What-is-the-ASVS.md` says a level includes the requirements of lower levels and that levels are priority-based on risk reduction versus effort, with the caveat that organisations may pull higher-level items forward. So applicability is a single ordinal threshold chosen by the assessor, not a condition over facts about the application.

**Takeaways [P]**: (a) model applicability as a predicate over facts in addition to a profile level; (b) a profile level is still useful as a simple selector; (c) the flat JSON is a convenient shape for a pack file. ASVS requirements are phrased "Verify that…", which maps naturally to a check plus a verification method.

**License [V]**: CC BY-SA 4.0 (`LICENSE.md`, and the CycloneDX metadata). ShareAlike applies to adapted material, so copying ASVS text into a pack could make that pack share-alike **[A]; legal question, not resolved here**. Referencing requirement ids, not copying text, avoids it **[A]**. `en/0x04-Assessment_and_Certification.md` states OWASP does not certify and that claims of official ASVS certification are not endorsed, consistent with our no-certification rule **[V]**.

## 6. SARIF and in-toto

**SARIF 2.1.0 [V]** (`sarif-2.1/schema/sarif-schema-2.1.0.json`, `sarif-2.1/prose/sarif-v2.1.0-committee-specification.htm` section 3.27.9):
- `result.kind` enum: `notApplicable, pass, fail, review, open, informational`; default `fail`. Spec text: `open` means "the tool concluded that there was insufficient information to decide whether a problem exists"; `review` means "requires review by a human"; `notApplicable` means the rule "was not evaluated, because it does not apply to the analysis target".
- `result.level` (`none, note, warning, error`) is separate from `kind`. `baselineState`, `suppressions` (with justification), `fingerprints` and `partialFingerprints` (stable identity across runs), `rank`, `taxa` (references into a taxonomy, so a GDPR article can be a taxon), `codeFlows`, `relatedLocations`, and a free `properties` bag.
- `reportingDescriptor` (the rule) plus `toolComponent.taxa` give a place to put requirement ids and help text.

SARIF therefore carries all five of our needed outcomes natively, plus locations in source, which our evidence needs. Gaps: no first-class evidence object or freshness (use `properties`/`attachments`), no confidence field (use `properties`), no epistemic status (observed vs declared vs AI-inferred; use `properties`) **[V by absence, P]**.

**License [V/A]**: OASIS Technical Committee repository, OASIS IPR policy (`LICENSE.md`); the spec is intended to be freely usable **[A: I did not review the IPR terms in detail]**. GitHub Code Scanning and many viewers consume SARIF **[VC]**.

**Status**: 2.1.0 is the stable one. `sarif-2.2/` in the same repo is a work in progress **[V]** (directory listing; I did not read its content).

**in-toto attestation v1 [V]** (`spec/v1/statement.md`, `spec/predicates/*`): a Statement has `_type` (`https://in-toto.io/Statement/v1`), `subject` (array of ResourceDescriptor, each required to have `digest`; "Subject artifacts are matched purely by digest"), `predicateType` (a URI) and `predicate` (free-form per type). Predicates in the repo include `test-result` (`result` is `PASSED|WARNED|FAILED`, plus `passedTests`, `failedTests`, `configuration`), `vsa`, `svr` (Simple Verification Result: verifier id, policy references, `timeCreated`, list of verified `properties`), `vuln`, `scai`, `runtime-trace`. Envelope and bundle specs are in `spec/v1/envelope.md` and `bundle.md`.

Fit: strong for *tamper-evident, reproducible results tied to an exact commit digest* (subject = repository snapshot or file digests; predicate = our result set; policy and tool identified in the predicate). Weak as a data model: the results predicates are pass/fail only, so we would define a custom `predicateType` for ours **[P]**. This is the right place to record "which engine version, which pack version, which input digest" for reproducibility **[P]**. Libraries exist in Go, Java, Python and Rust (`go/`, `java/`, `python/`, `rust/` directories at the SHA) **[V by directory listing; quality not read]**.

Maintenance **[V]**: active (v1.2.0 2026-03-18, commits to 2026-10-21 on the SHA read, repo pushed 2026-12-07).

## 7. Policy engines

### 7.1 OPA and Rego

- **Source/doc [V]**: `docs/docs/policy-language.md`, `docs/docs/filtering/*`, `docs/docs/wasm.md`, `cmd/eval.go`.
- **Unknown handling**: Rego has *undefined* as a distinct outcome from false: a rule whose body does not hold is undefined, and expressions referring to undefined values are undefined, "including comparisons such as `!=`" (`policy-language.md:80-99`). `default` can turn undefined into a chosen value (`## Default Keyword`). That gives us a workable idiom: a rule that explicitly emits `unknown` when required facts are absent, instead of relying on undefined **[P]**. Negation (`not`) over an undefined value succeeds, which is the usual trap for "unknown treated as compliant"; this is by language definition **[V: `## Negation` section, not re-derived here]** and the policy pack must guard against it **[A]**.
- **Partial evaluation [V]**: `opa eval --unknowns` (`cmd/eval.go:366`, `errIllegalUnknownsArg`) and the data-filtering docs produce residual queries for inputs listed as unknown. This is the nearest thing in any engine to first-class unknown input, but it is designed for query translation, not for reporting "which evidence is missing" **[A]**.
- **Explanation [V]**: `opa eval --explain` with modes `off, full, notes, fails, debug` (`cmd/eval.go:108`). Trace output is a stream of events (enter, eval, fail, redo); turning it into a user-readable proof is our work **[A]**.
- **Rust integration**: no Rust SDK in this repo. Options are compile to Wasm (`docs/docs/wasm.md`; the core language is fully supported but some built-ins such as `http.send` are not natively supported in Wasm, lines 24-26) and run in a Rust Wasm host, run the `opa` binary as a subprocess, or use Regorus **[V for the Wasm statements; the Rust host crate was not examined]**.
- **License / maintenance [V]**: Apache-2.0; v1.23.0 released 2026-11-26; main moved the same day as this research; 12.5k stars.
- **Weight**: Go binary of tens of MB **[A]**; for a local CLI, a subprocess or sidecar dependency.

### 7.2 Regorus

- **What [V]**: "A fast, lightweight Rego (OPA policy language) interpreter", Rust, `no_std` capable, version 0.15.0, bindings for C, C++, C#, Go, Python, Java, JS (`README.md`, `Cargo.toml`). Engine API: `add_policy`, `add_data`, `set_input`, `eval_rule`, `eval_query(query, enable_tracing)`; undefined is a distinct `Value::Undefined` (README example returns `Value::Undefined`, `src/engine.rs:1269`). Coverage reports via `get_coverage_report` (`src/engine.rs:1712`).
- **Completeness against OPA [V]** (`README.md` "OPA Conformance", `tests/opa.rs`, `tests/opa.passing` with 215 entries): runs the OPA test suite pinned to **v1.2.0**, while OPA is at v1.23.0, so 21 minor releases of drift, unquantified **[A]**. Suites that do not fully pass because of missing built-ins: `globsmatch, graphql, invalidkeyerror, jwt*` (all JWT suites), `net.cidr*` (contains_matches, intersects, merge, overlap), `net.lookup_ip_addr`, `providers-aws`, `rego.metadata.chain`, `rego.metadata.rule`, `rego.parse_module`, `rendertemplate`. Cryptographic built-ins are unsupported "by design". Deliberate incompatibility: negated unification (`not x = value`, `not x := value`) is rejected (`CHANGELOG.md` Unreleased; `README.md`). None of the missing items matter for GDPR rule logic **[A]**. Counts of how many individual tests pass were not computed.
- **Explanation / unknowns [V]**: `src/explain/mod.rs` describes a default-off `explanations` cargo feature (`Cargo.toml:40`), produced by the RVM only, with `ExplanationReport`, `PartialEvalResult` (residual conditions) and `ResidualStatus` `exact|partial`, plus a rule that consumers "fail closed" on partial results. The same module doc says "No API returns one yet; the producer API is later work." `src/rvm/vm/partial_eval.rs` implements partial evaluation with unknown roots and returns `Unsupported` for anything it does not handle. Conclusion: the types and an experimental partial evaluator exist; the public production path was not complete at this commit **[V]**, and its stability is **[A: unknown]**.
- **License [V]**: `LICENSE` MIT (Microsoft); `Cargo.toml` declares `MIT AND Apache-2.0 AND BSD-3-Clause`, so check bundled third-party code (for example `mimalloc/`) before redistribution **[A]**.
- **Maintenance [V]**: 0.15.0 on 2026-11-09, commits through 2026-12-04, 380 stars, backed by Microsoft (used for Azure Policy per the `azure_policy` feature **[V]**).
- **Risk**: breaking parser changes still land (rejecting negated assignment, `CHANGELOG.md`), so policy packs need a pinned version and a conformance test of our own.

### 7.3 Cedar

- **Source [V]**: `cedar-policy/src/api.rs`, `cedar-policy-core/src/authorizer.rs`, `cedar-policy/Cargo.toml`.
- Decision is `Allow` or `Deny` only (`authorizer.rs:700`), and Deny is also returned for errors "such that no decision could be safely reached". `Diagnostics` has `reason` (policy ids that contributed) and `errors` (`api.rs:1303`). That is a good explanation shape, but evaluation errors do not produce a third outcome.
- Partial evaluation exists (`is_authorized_partial`, `PartialResponse`, `reauthorize`; `api.rs:1146`; and a newer `tpe` module) but only behind the `partial-eval` and `tpe` features, marked "This feature is experimental" (`experimental_warning.md`) **[V]**.
- The model is principal, action, resource, context over entity hierarchies; it is built for authorization, and rules cannot be expressed over arbitrary application facts without encoding them as entities **[V by language design; fit is my assessment, A]**. It also ships a schema validator and an SMT-based analysis crate (`cedar-policy-symcc`) **[V by directory]**, which is interesting for checking pack consistency but out of scope here.
- Apache-2.0, 4.15.0, very active **[V]**. Verdict: learn only.

### 7.4 CEL

- **Spec [V]**: `google/cel-spec` `doc/langdef.md` and `proto/cel/expr/eval.proto`. An evaluation result can be a value, an error, or **unknown** ("An expression can resolve to a value, error or unknown", `eval.proto:53`; unknowns "behave identically to Error with regards to propagation" and only unknowns in the critical path are reported, `eval.proto:75-79`). Logical `&&`/`||` are commutative and absorb errors (`langdef.md:690, 1268-1306`), so `false && <error or unknown>` is `false`. There is also an `explain.proto` (marked deprecated at line 29).
- **cel-rust [V]**: crate `cel` 0.16.0 (MIT), runs the official conformance suite through `conformance/`, with **688 entries** in `conformance/src/bin/ignored.txt`. A case-insensitive search of `cel/src` for "unknown" matched `registry.rs`, `functions.rs` and `env.rs`; I read only the `env.rs` hit (a doc comment about unknown field names) and not the other two, so absence of unknown-value support is **[A]**, not verified.
- Verdict: the evaluation semantics (three-valued propagation) are the thing to copy into our result model; the Rust implementation does not provide unknown handling today. CEL is also an expression language, not a rule or pack format **[A]**.

### 7.5 Comparison on the ticket's three criteria

| | Rust integration | Explanation / trace | Unknown inputs |
|---|---|---|---|
| OPA | none native; Wasm or subprocess | `--explain` trace events | undefined is distinct; partial eval with `--unknowns` |
| Regorus | native crate, MIT | coverage report, tracing flag; `explanations` feature default-off with no public producer yet | `Value::Undefined`; partial-eval and residual types exist, experimental |
| Cedar | native crate | `Diagnostics.reason` and `errors` | allow/deny only; partial eval experimental |
| CEL (cel-rust) | native crate | none found | none confirmed in cel-rust (A); CEL spec defines unknown |

## 8. How the pieces compose

Proposal **[P]** (not tested):

- **Core model (ours)**: `Requirement` (id, source citation, text reference) -> `Applicability` (predicate over model facts, evaluated three-valued: applies, does not apply, unknown) -> `Check` (verification method: deterministic rule, AI-assisted review, human attestation) -> `Evidence` (fact reference, origin tool or person, epistemic status, `collected`, `expires`, content digest) -> `Result` with states `satisfied, violated, unknown (insufficient evidence), needs-review, not-applicable`, each carrying the evidence ids and the rule trace. This mirrors AGENTS.md "Epistemic status is explicit".
- **Pack**: requirements and checks as data files (OSCAL-like catalog shape), rules in Rego, pinned by version and digest.
- **Engine**: Rego rules must return an explicit outcome object (including `unknown` with the list of missing facts) rather than relying on undefined, and must not use `not` over facts that could be absent **[P]**. Evaluate with Regorus; keep a conformance script that also runs OPA on the same inputs and diffs outputs **[P]**.
- **Export**: SARIF 2.1.0 (findings: `kind` mapping `satisfied->pass, violated->fail, unknown->open, needs-review->review, not-applicable->notApplicable`), OSCAL assessment-results (lossy for unknown), in-toto Statement (signed bundle: subject = repo snapshot digest).
- **AI**: an AI-inferred claim enters as `Evidence` with epistemic status `ai-hypothesis`; rules can require non-AI evidence for `satisfied`. SARIF `properties` carries the status.

## 9. heyGRC plugin

- **Source [V]**: `better-isms/heygrc-plugin` at the SHA above, MIT, 7 content files. `skills/review/SKILL.md` and `README.md` describe a plugin that "does not review code locally. The review runs server-side once the heyGRC GitHub App is installed." The plugin only guides installation, API-key setup and config.
- **How framework checks are encoded**: they are **not** in this repository. Config is `PUT https://api.heygrc.com/v1/config` with a free-form `profile` JSON and a list of framework ids (`ISO_27001`, `SOC_2`, `GDPR`, `EU_AI_ACT`, …) (`SKILL.md`). The documented API reference (https://docs.heygrc.com/docs/api-reference) describes `GET /v1/frameworks` returning an id/name/region catalog and says nothing on control ids, rule definitions or findings schema **[V]**.
- **Observable output behaviour [VC]** (`SKILL.md`): inline findings "with a control reference and a short reason", a neutral check run ("never fails a check or blocks a merge"), one sticky summary comment. Whether checks are LLM-driven or rule-driven is not stated **[unverified]**.
- **Priced/hosted [VC]**: free for public repositories, per-review charge for private ones.
- **Verdict**: nothing to reuse. Closed, hosted, and the "informs, does not gate" posture is a useful product reference only.

## 10. Reusable parts, license summary

| Part | Reuse | License | Compatible with a closed or open product |
|---|---|---|---|
| OSCAL schemas and names | adapt as export | CC0 plus NIST notice | yes |
| ASVS ids, level idea | learn; copy of text is share-alike | CC BY-SA 4.0 | caution on text |
| SARIF 2.1.0 schema | adopt | OASIS | yes (A) |
| in-toto Statement v1 | adopt | Apache-2.0 | yes |
| Regorus | adopt behind adapter | MIT and others | yes (check bundled code) |
| OPA | reference, fallback | Apache-2.0 | yes |
| Probo, Cedar, CEL | learn | MIT / Apache-2.0 / MIT | yes |

## 11. Limits, risks, and contradictions with the brief

- **Contradiction candidate**: the original premise that OSCAL could be the evidence model is not supported. OSCAL has no unknown state at objective level and no applicability expression (sections 3). Treat OSCAL as export.
- **Regorus maturity**: conformance is measured against OPA v1.2.0; explanations and partial evaluation are default-off and incomplete. A policy pack should be tested against both engines.
- **Rego pitfalls**: `not` over undefined values; the semantics must be encoded in pack lint rules **[A]**.
- **SARIF fit**: designed for code locations; our facts about runtime or documents need `logicalLocations` or `properties`, and consumers may ignore them **[A]**.
- **ASVS share-alike** may constrain a requirements pack that copies its text.
- **GDPR text and legal mapping** (requirement-to-article mapping and applicability conditions such as "controller vs processor") are legal content and out of scope here; the engine must not claim certification.
- **No alternative evaluated** for non-Rego rule formats (for example plain Rust predicates). For a proof of concept with a handful of rules, plain Rust may beat any engine **[A]**. Decision for an ADR once the pack size is known.

## 12. Remaining uncertainty

1. Whether Regorus exposes a stable way to obtain partial-eval/explanation reports in a published release. Not verified on crates.io; only source at HEAD was read.
2. Real behaviour of any engine on unknown input, since nothing was run. A throwaway prototype (explicit-outcome Rego rule with missing facts, under both Regorus and OPA) would settle it and is allowed only if a Wayfinder prototype ticket calls for it.
3. The size and quality of the Rust OSCAL crates (`oscal`, `roscal_lib`): not read.
4. OASIS IPR terms for SARIF and the legal reading of CC BY-SA for derived packs.
5. How many OPA test cases Regorus passes in total: only suite names were read (`tests/opa.passing` has 215 lines).
6. Probo's GraphQL schema and MCP tools were located but not read in detail.
7. How heyGRC encodes checks: not inspectable; only the documented API was read.
