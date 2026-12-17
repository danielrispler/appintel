# Planning status

> **HOLD since 2026-12-17 (owner).** Active development is paused, not abandoned. Do not start a ticket, research or a paid run until the owner lifts the hold. Open tickets and decisions stay as they are. Restart from [resume.md](resume.md).

Updated 2026-12-17.

## Phase

**On hold. Implementation ran from 2026-12-10. M1 to M3 are built and M0 is frozen; M4 is planned and ticketed but not started (see [Next](#next)).** On 2026-12-10 the owner stopped the pre-implementation experiments and asked to start building, accepting reversible, provisional technology decisions. Decision 0015 records the stack and the approach:
- **Storage:** SQLite (WAL, synchronous=FULL) plus the petgraph projection, behind a store interface; PostgreSQL stays the hosted-mode path (E3: SQLite 70, PostgreSQL 40, both pass every gate).
- **TypeScript extraction:** Oxc as the single extractor, with a fill-unresolved checker interface and no checker in M1 (E2, tuning only).
- **Dataflow confirmation:** Opengrep v2.1.0 with our own rules. A confirmation raises standing and never verifies; absence means unknown (E1, tuning only: 0/10 false confirmations, 2/12 recall).
- **Sandbox:** E4 is folded into M1 (mandatory, not conditional: `acceptance-criteria.md` corrected 2026-12-11, decision 0016).
- **Budget:** bounded by E5's preliminary estimates ($0.22–1.18 per investigation for D).
- **Roadmap:** M1 first; M0 (evaluation application and frozen dataset) moves before M4, with its contamination guard unchanged. *Amended 2026-12-11 (decision 0016): the guard lasts until final scoring of the evaluation runs, not only until the freeze. Where older text here says the dataset is frozen "before implementation", read "before AI-layer tuning (before M4)".*

**M1 built (2026-12-10):** all twelve tickets (#97–#107, #115, #116) merged on branch `integ/m1`, then into `main` as `2743e21` (PR #117). Every ticket passed on its first attempt (Route outcome lines on each closed issue). Known M1 limits: no redaction pass yet (a secret inside a route-path literal would persist); exports carry the absolute repository path; flow candidates are attributed per module; reuse is per snapshot (any code edit re-extracts and re-asks every candidate); the extractor cache key is its crate version only. **Next:** M2 (#110) and the two spikes, K-stitch on Opengrep (#108) and the type-checker complement (#109).

**M2 spec (2026-12-10):** #110, from a grilling session with the owner. M2 is now "deterministic layer ready for M3": the facts requirements 3, 6, 9, 12 and 13 need, general architecture facts (services, datastores, external hosts, packages), function-level attribution, the structural index per snapshot, #118, the M1 limits on redaction, relative paths and the cache key, and one honest score on ecom at exit. The framework extractors the old M2 row listed already shipped in M1. An installed package is never a recipient; only an SDK call is evidence. K-stitch (#108) runs in parallel and never blocks M2's exit; #109 stays dormant. Open: the Prisma false-flow ticket needs the owner's scenario (`needs-info`). The spec goes through the critic gate (`docs/agents/critic.md`, added the same day) before `/to-tickets`.

**M2 extraction cache (#126):** The extraction cache key includes the extractor version, SDK package rules, path exclusions and snapshot revision. The CLI regression checks that changing an exclusion re-extracts the same snapshot and that repeating either configuration reuses extraction. Ticket #128 replaces the built-in SDK package rules with the catalogue package mappings as a fingerprint input.

**M2 packages and SDK calls (#128):** The npm manifest extractor records dependency purls and named package roots as services. The provider catalogue gates SDK call recognition and feeds the analysis fingerprint. The CLI fixtures check function attribution, package-only dependencies and evidence locator readback. E2 arm X condition 2 matched all reference scores on codu and sea-notes. Lockfiles and recipient mapping remain outside this ticket.

**M2 stored shape (#120):** Facts may carry an enclosing-function key, `FactKey` has the nine M2 fact classes, and `EntityKind` and `DatastoreType` name the kinds and datastore types M2 produces (`docs/architecture/cargo-workspace.md`). M1 cached extraction results still deserialise. A golden test pins the fixture export (`crates/appintel/tests/fixtures/m1-application-export.json`); tickets that change the export on purpose re-record it with `APPINTEL_BLESS=1`.

**M2 function attribution (#124):** Route handlers, server actions, ORM sites and outbound calls carry the implementation or enclosing function. Top-level sites stay on the file. Flow candidates start at a route handler or action, follow resolved function-to-function calls and use sink ordinals within each scope. The CLI fixtures assert separate delete claims and candidates, module attribution, Express handler resolution, wrapped SDK calls and locator readback. Unresolved handler implementations retain the registration scope. The exit check matched all E2 arm X scores and validated all 14,744 exported evidence locators on codu, with zero extractor locator drops. The second codu run reused all 134 candidate answers. Pinned Opengrep also confirmed that two handlers reaching the same sink receive separate answers based on their own source spans.

**M2 projection visibility (#118):** Projection visibility follows model §6 through per-snapshot basis inputs, extraction and flow claims record their input sets, and the projection shows each visible claim once by claim key (`docs/architecture/cargo-workspace.md`, "Projection visibility").

**M2 extractor interface (#121):** Decision 0010's `Extractor` trait (name, fingerprint, capability declaration, extraction) is in `appintel-model`; the TypeScript extractor and the `package-json` and `docker-compose` parsers implement it, and each run's coverage carries every extractor's support level per capability, with the gaps of each partial level (migration 005). Until held-out patterns are evaluated, no capability is declared supported (`docs/architecture/extractors-and-language-coverage.md` §1).

**M2 repository identity (#122):** A repository is keyed by its git remote's host and path, or `local:<folder>-<hash>` without one, so no absolute local path is stored as identity or exported (security test 5 checks the store and the export). A store written by M1, keyed by absolute paths, is refused with instructions to delete it rather than migrated.

**M2 structural index (#127):** Definitions, imports and calls are persisted per snapshot (migration 006) and queryable by symbol, by file, callers and callees through `KnowledgeStore`; the index has no standing and is never exported. Per-unit-version keying is deferred to the change-verification milestone (`docs/architecture/cargo-workspace.md`, "Structural index").

**M2 access control and sinks (#131):** Next.js middleware with its matchers, auth guards (next-auth v5 `auth()`, express-jwt, jsonwebtoken `verify`) and `console`, pino and OpenTelemetry log sinks are facts on their enclosing function; the patterns were settled from the tuning repositories only (`docs/architecture/extractors-and-language-coverage.md`, "Access control and sinks").

**M2 artifact and claim groundwork (#123):** Snapshot manifests hash the standard Compose filenames alongside the existing package manifests, Prisma schemas and Drizzle configuration. Store tests check that a Compose fact's evidence reads back, masked paths stay out of the manifest, and the materialiser records a service subject and a purl-keyed package target. Artifact parsing remains with the producer tickets.

**M2 ORM callback sink extent (#132):** Code in a function expression passed to an ORM call is excluded from the sink's extent, except operator operands: arguments of calls through the callback's own parameters (`(u, { eq }) => eq(u.email, x)`) or of `drizzle-orm` imports, including its `sql` tag. So a value compared in a Drizzle `where` callback is a flow, like Prisma's `where: { email }`, while a value reaching only other callback code (logging, a helper) is not. ORM sites record `call_excludes`; analysis passes them as `FlowCandidate::sink_excludes`. Three real-Opengrep tests cover both cases and a plain field. Extractor 0.1.11 (after merging the SDK usage levels). E2 arm X condition 2 equals the reference in every class; the 41 excluded ranges on 22 ORM sites of codu and sea-notes read back inside their calls; E1 tuning outcomes unchanged (22/22); M1 exit check passes (codu observed 7, as before #132). Open: operators reached through re-exports or local wrappers are not recognised; outbound calls keep their whole extent.

**M2 schema data fields (#130):** Prisma model fields and statically declared Drizzle columns produce data field entities and evidence locators. The CLI fixtures verify that every field locator reads back and each field has only its schema claim. E2 arm X tuning scores match the reference, and all 451 new locators read back across codu and sea-notes. Dynamic Drizzle declarations remain a coverage gap, and classification is deferred to M3.

**M2 architecture claims (#129):** Compose services, image-derived datastore types and ports, Prisma and Drizzle datastore bindings, outbound hosts and schemes, and HTTP and server-action endpoints are available in deterministic exports. Four CLI fixtures cover the architecture claims and evidence readback, including the combined Compose, Prisma and HTTP fixture. The extractor is 0.1.5. E2 arm X condition 2 matched every reference measure on codu and sea-notes, and all 50 architecture locators emitted there read back. Coverage gaps for dynamic configuration and implicit outbound destinations are listed in the workspace architecture notes.

**M2 review fixes (2026-12-10, branch `m2/review-fixes`):** The final review of the M2 integration branch found and fixed: same-snapshot staleness in the projection (the basis now holds the inputs computed for it last, #118); an M1 migration test that did not use a real M1 store (#121, #122); `new <AWS>Client()` counting as an SDK call while other catalogue constructions did not (one rule now: a catalogue client's construction is cited only when an SDK call on it is recognised, #128); nested package roots without a name were not services (#129); the artifact parsers ran inside the TypeScript extractor, so their names, fingerprints and coverage were unused (analysis now drives all three through the trait, #121, decision 0010); no size limit on artifact files (1 MiB, threat model §11); and the open-source record for saphyr and semver (`docs/research/open-source/compose-and-npm-manifest-parsers.md`). Extractor 0.1.8. E2 arm X condition 2 equals the reference in every class. Open: Oxc and resolver reads still have no per-file size or time limit (threat model §11); four AWS clients on the tuning corpus that are never called directly lose their SDK fact under the construction rule (listed in the workspace note). (Resolved by the SDK call levels amendment below.)

**M2 SDK call levels (owner amendment to #128, 2026-12-10, branch `m2/sdk-usage`):** SDK sites are recorded with a level, `construction` (`new` of a catalogue client, or nodemailer's `createTransport`), `direct` (a call on the client) or `indirect` (the client handed to other code), and a `data_transfer` mark, true only for a direct call with an argument that is not a static value. Both appear on the fact and in the outbound-call claim value; constructions and hand-offs are never flow sinks. M3 recipient evidence needs a direct SDK call with data transfer, never a construction or hand-off alone. Constructions are emitted again whether or not the client is used, superseding the review's construction rule: codu's SES, S3 and DynamoDB clients show their construction and an indirect hand-off (nodemailer, `getSignedUrl`, `DynamoDBDocumentClient.from`); sea-notes' S3 client shows its construction only (`this.client` is not resolved). Extractor 0.1.10. E2 arm X condition 2 equals the reference in every class. Rule: `docs/architecture/cargo-workspace.md`, glossary "SDK call level". Open: indirect hand-offs are not followed into the receiving library, and clients stored on `this` are not resolved.

**M2 exit check (2026-12-10, #135, macOS, release build): passes.** Report: `docs/planning/m2-exit-report.md`. Re-run: `scripts/m2-exit-check.sh`, which also runs the M1 exit check unchanged.
- **All five repositories:** codu, sea-notes, skateshop, ecom and chadnext complete init, analyze and export at their pinned commits. All 63,999 evidence locators read back. A second run reuses every extraction and Opengrep answer, with identical claims.
- **Timings (first analyze, then the second):** codu 46.5 s and 1.5 s; sea-notes 4.2 s and 0.6 s; skateshop 145 s and 4.1 s; ecom 1.2 s and 0.9 s (no candidate flows, so Opengrep did not run); chadnext 1.7 s and 0.15 s.
- **E2 arm X condition 2** equals the reference in every class.
- **ecom, scored once** against the frozen labels (#134):
  - E2 is exact on cross-file and external call edges, env keys, imports and Express route handlers (precision and recall 1.00).
  - ORM sites 0/5 and outbound calls 0/8 recall: RTK Query, `@stripe/stripe-js`, and a Prisma client from a local module emitted as `orm: unresolved`.
  - E1 O1 credits 0 of 13 positives, with 0 of 10 false confirmations.
- **Unresolved fields that change claims:** 20,994 in all, 653 in the classes M3 reads (ORM model or ORM, outbound package), above 0 on every repository. **#109 is triggered** under the report's rule.
- **K-stitch (#108)** was not run during M2. It did not join M2 and moves to the backlog. GitHub was not touched; the owner labels #108. *Run 2026-12-15, below.*
- **Known gaps:**
  - codu's CDK-defined RDS, DynamoDB and S3 resources;
  - skateshop's Drizzle models and data fields;
  - redaction is best-effort;
  - Oxc reads have no size or time limit;
  - sea-notes' `this.client` S3;
  - ORM operators through re-exports.

**M3 spec (2026-12-11):** #111, from a grilling session with the owner after M2's exit, revised after the spec critic round (Gemini, 14 findings, all applied). M3 is deterministic-only: no AI path; AI-only inputs leave items unknown with a question. Key decisions: a fideslang name match is a supported `personal_data_signal` (confidence capped at medium) that can make "holds personal data" true, never false; only manual technical verification establishes "not personal". The erasure trigger and subject identifier are declared (glossary). Recipients come from direct SDK calls with data transfer, catalogue-mapped static hosts and declarations; unmapped static hosts stay in the inventory as unknown. The provider catalogue separates provider facts from the application's static region configuration; trusted configuration may name M0's per-subject catalogue. No approve command (`context status` prints the line); answers reach a basis only through accept and approval. Security tests 7, 15 and 16 join M3. #109 runs in parallel. Exit: CLI fixtures per check, truth tables, the five-repository run and owner-reviewed admissible outputs on codu. **M3 tickets (2026-12-11):** 27 sub-issues of #111, #139–#165, with native blocking edges, after the breakdown critic round (Gemini, 18 findings, 17 fixed) and the owner's routing review (8 strong). Owner settings are a comment on #111: business-context files default to AppIntel's data folder; `provider_catalogue` and `catalogue_freshness_days` (default 365) in the data-folder config; the five applicability trees approved (in #144). #164 is the owner's review of codu's admissible outputs. Repository risk areas for routing: `docs/agents/ticket-routing.md`. **Next:** implement the frontier: #139, #140, #141.

**M3 stored shape (#140):** `FactKey` gains `cascade_relation`, `tls_verification_disabled`, `log_field_access`, `schedule`, `expiry_setting` and `client_region`. ORM sites may carry `where_fields`, and Express routes, middleware and guards may carry `registration` (router and order). Both attributes survive redaction and enter the claim value only when they are set. `EntityKind` adds `third_party` and `gdpr:processing_activity`. There is no migration, M2 caches and stores still read, and the golden export is unchanged. Producers: #151–#154 (`docs/architecture/cargo-workspace.md`, "M3 stored shape").

**M3 third parties and recipients (#151):** third party entities (`third_party:<normalised organisation>`) from direct SDK calls with data transfer and catalogue-mapped static hosts, declarations in a `recipients` group, three separate location claims, the location leaf and the recipient inventory in the report's architecture view (`docs/architecture/cargo-workspace.md`, "Third parties and the recipient inventory"). Extractor 0.1.15. Checks 13, 6 and 9 consume `appintel_pack::recipients` and `location`.

**M3 codu inputs (#163, draft):** `docs/planning/m3-exit/codu-declarations.yaml` and `codu-admissible.yaml` hold codu's declarations and, for every §4.2 row, its admissible automated outputs, written from codu's code before any check ran. Unreviewed: the owner reviews them once in #164, starting with the entries marked confidence low (`access_control_on_endpoints`, `transfers_stated_in_notice`). Declarations the schema cannot hold yet (erasure trigger, subject identifier, third parties) are listed in the file as `not_yet_expressible`.

**M3 final review fixes (2026-12-11, spec #111):** the basis names its scope (official or impact) and `evaluation_code`, and the pack version hashes the checks' code and embedded data, so kept results never outlive the code or the scope that computed them; `context accept` keeps the declarations file as YAML with its comments and refuses a layout it cannot extend; one location classifier for requirements 6 and 13; erasure reach reads its claims through `Reader`. **Open:** requirement 9's processor row still cannot be satisfied: no extracted fact ties an SDK call's arguments to the subject identifier, and no fact classifies an SDK operation as a deletion at its provider (`docs/architecture/cargo-workspace.md`, requirement 9).

**M3 exit check (2026-12-11, #165, macOS, release build): passes after the D1 to D3 fixes.** Report: `docs/planning/m3-exit-report.md`. Re-run: `scripts/m3-exit-check.sh` (last line `M3 exit check: PASS`), which runs the M2 and M1 exit checks unchanged (both pass; E2 arm X condition 2 equals the reference in every class).
- **All five repositories** analyze, evaluate, export and report within the corpus lock's scan scope (owner ruling 2026-12-11); all 40,448 locators read back; a second run reuses every result with identical evaluations. First analyze in the final run (`c9cb032`): codu 43.2 s, sea-notes 2.7 s, skateshop 56.2 s, ecom 1.2 s, chadnext 1.7 s; reports under 0.2 s.
- **Codu with its declarations approved** (version `359ad758…`): 29 of 29 scored rows admissible. The first run had 22: the fixes are D1, the `processes_personal_data` leaf (true by name signal or declared category, false only by an approved manual verification of the system); D2, requirement 9 asks for the subject identifier while the trigger is undeclared; D3, `analyze --exclude` is now a trusted analysis scope binding every extractor, recorded in a `scope` coverage entry and the report, and the exit check passes the lock's scope per repository. Fixtures unchanged.
- **Harness fix:** `exit_run` panicked on third parties' catalogue locators since #151; it now reads back every locator kind.
- **Final review rounds (owner instruction, 2026-12-11):** Gemini's outside review (3 fixed, 1 rejected), then three Codex rounds and targeted closure checks. All of them were fixed test-first.
  - Opengrep and the module resolver are bound to the scope, including hidden paths, symlinked configs and tsconfig discovery.
  - Each run records its own inputs atomically (migration 011), and there is one structural index per scope (012).
  - Same-origin marking needs no possible base URL. Blank declared and decision-record text is refused.
  - The new questions have CLI answers, and an identifier answer replaces the other candidates.
  - Link targets are keyed in-repository and never read outside it.

  The final Codex verdict on `c9cb032` is CLEAN. The full exit check passes on `c9cb032` (extractor 0.1.24, E2 arm X zero regressions). Report §6.
- **Open:**
  - D4: results carry no cited claims as data, and `personal_data_signal` claims are not exported.
  - #168: requirement 9's processor row.
  - #169: legacy runs and the migration 012 backfill. Resolved 2026-12-15: migration 016 drops the legacy index rows and the inputs of runs resting on them, such a run is refused until `analyze` runs again, and the guard is gone (`docs/architecture/cargo-workspace.md`).
  - The other limitations are listed in report §6.
- PR #167 merged on 2026-12-11.

**M1 exit check (2026-12-10, #107, macOS, release build): all four conditions pass.** Re-run: `scripts/m1-exit-check.sh` (needs the pinned Opengrep and the tuning corpus; details in its header).
- Security tests 1, 2, 3, 8, 10, 11, 12 and 13 pass by name; none is missing.
- The ported extractor equals the E2 arm X tuning scores in every class (precision and recall, 9 classes), against `results/e2-x-tuning.json`.
- On codu (init, analyze, export through the CLI seam, real Opengrep installed under its compiled pin hash from a local server): 4,878 claims, all supported, with 14,836 evidence records whose locators all read back.
- Second run on the unchanged repository: `extractor.reused` 1, `opengrep.reused` 101 of 101, `opengrep.asked` 0, claims and open questions identical.
- Timings: init 0.44 s, first analyze 47 s, export 0.08 s, second analyze 0.96 s.
- Coverage: 523 units, 468 scanned and parsed, 12 omitted from Opengrep's interfile graph, none dropped or failed; 14,684 facts; claims by type: import_resolution 2,192, call_edge 2,107, orm_site 287, env_key 144, outbound_call 115, data_reaches 16, route_handler 15, server_action 2.
- Candidates: 101 asked (13 triggers, 696 sinks); 16 observed by the engine, 85 unknown.

**M0 public spec (2026-12-11):** #170, from a grilling session with the owner (M0's implementation questions only; settled evaluation decisions not reopened), revised after the spec critic round (Gemini, 12 findings, all applied). M0 splits into public, dataset-free work (this repository) and private content work (planned only in the private evaluation repository, never in public issues or product sessions). Key decisions: isolation through separate repositories, credentials, access and sessions in every tool, completed before any private dataset work; the contamination guard lasts until final scoring, not only until the freeze; a public, versioned `appintel-eval/1` schema neutral across configurations (entities by a public natural-key form, flows by trigger, source and destination operation, per-item results with structured evidence and claim references, origin, standing and result values kept apart), produced by AppIntel as `export --format appintel-eval/1`; schema-invalid output gets no retry and is reported apart from semantic errors; $78 is a ceiling, not an authorisation. **M0 public tickets (2026-12-11):** #171–#182, sub-issues of #170 with native blocking edges, after the breakdown critic round (Gemini, 15 findings, all applied, one in part) and the owner's approval. #172 is the owner's isolation setup (`ready-for-human`); #173 closes only on the owner's approval of four deferred figures. **Next:** the frontier #171, #173, #174, #175, #176. *(Done 2026-12-11; see below.)*

**M0 sizing (#173, 2026-12-11, accepted):** `docs/evaluation/sizing-and-run-plan.md` holds the sizing rule. At E5's upper bound ($1.18 per investigation), the ~$78 ceiling less the reserve and tuning pays for 43 D investigations. The staged plan then allows about two to four investigations per application analysis, far below E5's own count table (15 for saas-starter); meaningful investigation depth is not to be sacrificed to fit this preliminary estimate. Owner approved all four deferred items on #173 (2026-12-11): $8 and $1 caps as provisional targets re-estimated after M4 (budget exhaustion reported as incomplete coverage, not successful analysis); sample up to 40 locators per run, or all if fewer exist; C's application-analysis latency on API not funded, so Route 2 keeps cost only; C_api as stage 5, cut first. No paid runs authorised yet.

**M0 public work built (#174–#182, 2026-12-11, branch `integ/m0`, PR #187):**
- **Records (#174):** decision 0016 records the grilling's outcomes and amends 0009, 0012, 0013 and 0015, with dated notes.
- **Schema (#175):** the schema, semantics and synthetic examples are in `docs/evaluation/appintel-eval-1/`. After the final review it is version 1.1.0: inventory entries and flows gained an optional, additive `not_examined`. Version 1.2.0 (2026-12-12, branch `m0/structured-coverage`) adds the optional coverage `gaps`: each reason something was not examined, from an enumerated list, with its entities.
- **Native export (#176):** `appintel-export/2` is written from its own projection and stays byte-identical on the golden fixtures.
- **Evaluation export (#177):** `appintel export --format appintel-eval/1` writes the evaluation document.
- **What the evaluation export now carries:**
  - derived claims stored per basis (#178, migration 014);
  - per-item values inside `all_of` (#179);
  - structured claim references on results (#180);
  - examined and not-examined coverage lists (#181), and, since `m0/structured-coverage`, why: every check, facet and applicability names its gaps by reason (files not parsed, datastores not linked, SDK units, private hosts, guard and log constructs, encryption configuration, stale catalogue entries, legacy index). Leaf checks list what they examined (external hosts reached, functions writing logs); applicability lists the data fields its personal-data leaf read;
  - flow source and sink roles (#182, migration 015).
- **Older stores:** results kept before migration 014 are evaluated again on first read. A store from before 014 keeps its context versions, declaration items and decision records, and its re-evaluated results apply the same approved version and decision records with the same approval state (`decisions_tests::a_store_from_before_migration_014_keeps_approved_context_and_human_decisions`).
- **Final review:** the standards, spec and correctness reviewers' findings were fixed on `m0/review-fixes`.
- **Known limits:**
  - Inventory placements (collected, stored, logged, sent) and flow data categories are reported as not examined, because no stored claim places a field.
  - Still prose only: an item's own reason (such as why a guard chain is unresolved; items carry no coverage in the schema), declared measures matching no datastore, and the guarded/unguarded counts (derivable from the items). Excluded paths (`--exclude`) are run coverage, which the evaluation document does not carry.
  - Claims without evidence are not exported or cited (semantics §8).
  - A flow's trigger uses the `endpoint:` form only when exactly one endpoint names its function.
  - The old-store tests simulate an older store in SQL rather than use a real M3 store file.
- **Isolation (#172, 2026-12-15):** decision 0017 replaced the GitHub-token wall with an offline, `age`-encrypted dataset: the private repository has no remote, the `age` key is the wall, and the owner keeps one normal GitHub login, so other projects are unaffected. User-level deny rules for the private folder are in Claude Code, Codex and Antigravity (Antigravity's home-directory trusted workspace removed); Claude Code's Bash sandbox is now on for all projects. Probe of 2026-12-12 (under the old P4–P5), P1–P3 and P6: Claude Code 2.1.332 pass, Codex 0.174.0 pass, Antigravity 1.5.29 pass; no `age` identity under the home directory. **Not yet complete:** the owner creates the dataset's `age` key outside the home directory, removes the private clone's remote, and runs the new P4–P5 (decryption fails, no remote) per tool once the first archive exists. Residual risks: checklist §5 and decision 0017's consequences.
- **Isolation complete by owner acceptance (#172, 2026-12-16).** The owner verified the harmless marker against the original passphrase-protected identity and its restored encrypted backup, and confirmed zero configured remotes on the local clone. Codex 0.178.0 passed P4 on the readable marker archive (identity required). The owner approved amended P6: a discoverable encrypted identity is acceptable when the product session has no usable plaintext identity and cannot unlock the marker with the encrypted identity without a passphrase. Owner-supplied product-session results below, in order P1–P6. Claude Code 2.1.345: pass, pass, pass, pass, unverified, pass. Antigravity CLI 1.5.32: unverified, unverified, unverified, pass, unverified, unverified. Codex CLI 0.178.0: unverified, unverified, unverified, pass, pass (with owner evidence), unverified. Codex and Antigravity did not issue the protected marker reads under the product instructions. Their reporting sessions could not run the encrypted-identity test. A separate Codex session established that the encrypted identity required a passphrase without a terminal. For P5 the owner confirmed both zero local remotes and that private evaluation plaintext was never pushed to the former GitHub repository. Combined with its completed metadata search, this closes P5 for Codex; Claude and Antigravity did not complete their GitHub checks. Claude's GitHub query failed TLS verification, Antigravity lacked access, and Codex's metadata search returned no matches. The owner confirmed the remaining checklist items and accepted the limitations for these tool versions: prior P1–P3 passes plus current policy refusals, shared P5 evidence, and P6 access denials plus separate passphrase checks. Unverified entries remain unverified. Private M0 was authorized in a separate non-Claude session; its freeze is recorded below.

**M0 complete: `dataset-v1` is frozen (owner, recorded 2026-12-17, #112).** The freeze is public by hash commitment (decision 0017 §5); the content is not:

| Commitment | SHA-256 |
|---|---|
| Encrypted archive | `0c949e734848b256a3861be2a748506893abaa59e5dc62ce315fc790f6d43e2f` |
| `MANIFEST` | `5715212835b9cec918868af9fa23d8e2fd0d7663a641e011216c883a919e5b48` |

- The owner supplied both hashes. No product session has computed or checked them, because the dataset is off-limits to product work.
- **The contamination guard still holds until final scoring** (decision 0016 §2). M4 implementation and prompt work never see the dataset.
- A correction is a new dataset version with its own hashes and a reason (`docs/evaluation/method.md` §4).

**Not authorised:** any paid API usage. Each paid stage needs the owner's approval.

**Experiments stopped (decision 0015 §6).** Results are used as measured, without the post-run independent review. E1/E2 never ran on held-out code; their held-out labels are preserved in `/Users/danielrispler/work/appintel-e12-gt` (not adjudicated or frozen). E3's `migrate-L` was stopped after its transfer (11.6 s) and table digests; the earlier interruption was macOS idle sleep (`pmset` log), and every earlier counted step ran awake. E5 stopped after 16 valid runs. The moved Anthropic profile was restored.

**Optional:** the targeted independent review of the amendments (decisions 0014 and 0015 and the documents they changed). The owner decides whether to run it; it blocks nothing.

**Remediation merged (2026-12-10):** "Verification semantics and knowledge-model corrections" (#82), on branch `docs/semantics-corrections`. It covers:
- coverage-qualified results, with coverage inside the result type;
- the standing-to-result rule;
- the condition type and order-independent `when`/`unless`;
- natural keys, claim scope and dependency sets, and execution groups;
- document evidence and approved context content.

Amendments are recorded in decisions 0001, 0002, 0004, 0005, 0006, 0007 and 0011. The ground-truth labelling rule for #83 is `docs/knowledge/verification.md` §3.8. It also fixes the standing diagram and the free-form description's origin, which #86 listed. The owner decided the open points on 2026-12-10: one doubt order everywhere, so `any_of` ranks unknown before needs review; exempt outranks not applicable under nesting; the conservative "never violated automatically" checks stand.

**Evaluation design corrections: merged** (#83), in `docs/evaluation/method.md` and `acceptance-criteria.md`, with amendments to 0009, 0012 and `gdpr-pack.md` §4.1:
- **Subjects and sets:** the private application is primary and saas-starter second; the E1/E2 corpus plus juice-shop is the development set and the M0 exclusion list; OTel is quarantined.
- **Inputs:** the private application's specification; the frozen per-subject provider catalogue; §3.8 labelling with a pinned Gemini model.
- **Rules:** ratio floors, C's own floors, τ = max(5 points, 2 items), ordered outcomes with a default row, facet semantics for every configuration, and a profile-approval step.
- **Configurations and probes:** the C_api attribution arm is defined; the memorisation probe is removed.
- **Waiting on #112 (was #84):** budget, run plan, C_api's place in the cut order, and the private application's size. *Amended 2026-12-11 (decision 0016): #84 is closed. The rule and figures are in `docs/evaluation/sizing-and-run-plan.md` (#173); the application's size is set in M0 (#112) and recorded privately.*

**Earlier phase:** planning was declared complete on 2026-12-09 (decision 0013). That declaration is superseded by the audit.

**K-stitch spike (#108, 2026-12-15): no-go.** On the 22 E1 tuning candidates, chaining Opengrep segments credited 4 of 12 positives with 1 false confirmation; O1 alone credits 2 with none. Asking about each flow's exact two ends without chaining credited 5, with the same false confirmation. No product change. Record: `docs/prototypes/kstitch-on-opengrep.md`.

**Exact-position spike (#190, 2026-12-15): no-go.** Follow-up to #108, on 94 development flows neither had used. Asking Opengrep about a flow's exact two ends credits 4 of 53 positives (O1: 1) and confirms 7 of 28 negatives, 4 of them hashed values. Handling external responses fixed #108's false confirmation and changed nothing on the fresh flows. The engine is unchanged; M0 and M4 are unaffected. On those 28 negatives no O1 finding starts at the source, so O1's 0 false confirmations there show silence, not discrimination. Record: `docs/prototypes/exact-position-rules-on-opengrep.md`.

**Major PoC risk: low dataflow recall (owner, 2026-12-15).** Opengrep credits 1 of 53 flows on ecom, chadnext and skateshop. Opengrep experiments stop for now, and the engine and the verification standards stay unchanged. M4 will measure whether evidence-backed investigations make up for it (#193, `docs/evaluation/m4-flow-recall-measurement.md`). **Answered by decision 0018 (path check, #220); as it stood then:** an Opengrep trace is the only non-AI check that raises a flow to supported, so flows an investigation finds would stay proposed and change no result. M0 does not wait for any of this.

## Where we are

The Wayfinder map is [issue #1](https://github.com/danielrispler/appintel/issues/1): destination, standing notes, one line per resolved ticket. Open tickets and blocking live there.

- **First research wave: done** (#2 to #13), drafts under `docs/research/`.
- **Storage: decided 2026-12-09** (#24, #41); **superseded 2026-12-10 by decision 0015 (SQLite + petgraph)**. PostgreSQL in every mode, an in-memory petgraph graph projection, versioning by unit versions and checkpoint+delta manifests, no graph database. Record: `docs/decisions/0001-storage-postgresql-with-in-memory-graph-projection.md`. Evidence: `docs/prototypes/storage-benchmark-results.md`. Vocabulary: `GLOSSARY.md`.
- **Working rule from the user (2026-12-09):** every experiment states the decision it resolves, a stopping condition and resource limits before it starts, and stops when the evidence suffices. Independent investigations run in parallel. Priority: the overall system architecture milestone (#16), with Mermaid diagrams.
- **Experiments done and merged:** Graphify versus direct tree-sitter (#42), Joern on representative repositories (#45), what runtime observation adds (#46).
- **Claim statuses: decided** (#14, decision 0002).
- **Static-analysis substrate: decided** (#15, decision 0003); **amended 2026-12-10 by decision 0015 (Oxc, Opengrep)**. Own tree-sitter extraction; Joern confirms specific flows on demand; SCIP and Graphify optional.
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
- **Security corrections from the review: merged** (#85, decision 0014; threat model, decision 0008's amendment). Human decision records count only by hash in trusted configuration; `verify` reads repository configuration from the base; the store stays outside every repository; engine identifiers must match their locators; injection limits stated as accepted risks; macOS DNS to be tested; seventeen security tests; gitleaks research note; fideslang licence choice. Engine-agnostic until E1 to E3 decide. Open for the owner: whether E4 (#81) runs depends on the chosen engines.

## Next

**Nothing until the owner lifts the hold.** What follows is the state at the pause; "ready now" means ready once it is lifted.

M0 (#112), M1 (#96), M2 (#110) and M3 (#111) are done. **M4 (#113) has no open blocker** (checked 2026-12-17):
- **#202**, the security gate below, is closed by PR #203 (`e91ff64`). Its extractor and end-to-end canary tests pass on that commit. The owner did not accept its remainder for egress (2026-12-17): M4's egress guard closes it (decision 0018).
- **M0 (#112)** is frozen.

**M4 grilling done (2026-12-17):** outcomes in decision 0018. The spec is #206. Its tickets are #207 to #233 plus #193, with routes and native blocking links.
- **Ready now:** #207 (engine tools and run recording), #208 (host marks and log calls), #209 (egress guard), #210 (trusted settings), #211 (investigation storage) and #219 (the sealed set for the path check). The session that builds #219 must not work on #220.
- **Waiting on the owner:** #229, the Claude model ID pinned in the private MANIFEST, needed before the prompt freeze (#230). Later #231, the decision on the paid stage.
- **Settled with the tickets (owner, 2026-12-17):** in requirement 12's log check, a flow supported only by an Opengrep trace gives needs review. A sealed set that falls short counts as a failed gate. The API client (#217) waits for the spending cap (#215). #209 lists the public hosts, and #220 the operations.
- The flow-recall measurement (#193) gives a preliminary result on the subscription.

Open and not blocking: #168 and #200.

**Type-checker spike (2026-12-15, #109):** [report](../research/technical/type-checker-complement-spike.md). Owner's decision, 2026-12-15: no type checker and no further research on it for now.
- TypeScript 6 and 7.1 each fill 569 of the 653 M3-class fields with equal answers, but the fills change results on one repository only (sea-notes, +1 correct recipient).
- Three Oxc rules resolve 532 and add missing facts.
- **#196 implemented.** Requirement 9's datastore row is `violated` only on complete extraction, and an unresolved ORM never satisfies it. The rule, what extractor 0.1.25 records and what it still misses: [cargo-workspace.md](../architecture/cargo-workspace.md), "Requirement 9 erasure". Nested Prisma deletes give needs review; reading them on their own model is deferred to #200. #197 covers SDK endpoints and typed class fields below.
- The sea-notes regression declares the trigger and identifier. A reachable delete on the cached client now satisfies the datastore row. The same delete on an unknown client needs review.
- Whole-repository `e2_emit` counts, 0.1.24 → 0.1.25:

| Repository | ORM sites | Sites with unresolved ORM | Sites with unresolved model | Data fields |
|---|---:|---:|---:|---:|
| codu | 472 → 494 | 0 → 22 | 50 → 71 | 424 → 424 |
| sea-notes | 10 → 36 | 10 → 5 | 0 → 1 | 27 → 27 |
| skateshop | 563 → 642 | 0 → 35 | 563 → 88 | 0 → 251 |
| ecom | 269 → 290 | 22 → 43 | 0 → 0 | 258 → 258 |
| chadnext | 4 → 25 | 4 → 2 | 0 → 0 | 32 → 32 |

- False positives among the new unresolved-ORM sites, from a sample read by hand: four in sea-notes, whose `db.subscription` is a service (`application/src/app/api/auth/signup/route.tsx:39` and `:49`, `application/src/app/api/verify-email/route.ts:33` and `:43`). None found in codu (`pg` and `postgres` queries), skateshop (`db.$client.query` in `apps/web/e2e`), ecom or chadnext (Prisma clients and transactions).

**#197 done (PR #201, 2026-12-15).** Extractor 0.1.26 checks the endpoint on direct SDK calls, including typed client fields. The analysis names a catalogue organisation only for a readable default or a matching public host. The report lists private and unreadable calls with their files. A stored direct transfer or region without endpoint status needs reanalysis. See [SDK evidence and recipient coverage](../architecture/cargo-workspace.md#third-parties-and-the-recipient-inventory-m3-151).

Whole-repository `e2_emit`, 0.1.25 to 0.1.26. Names below include unmapped public hosts. No labels were scored.

| Repository | Change in recipients | Source check |
|---|---|---|
| codu | AWS stays. Sentry drops. | `cdk/lambdas/avatarResize/index.js:8,21`. `app/(app)/error.tsx:42` captures through Sentry. Its DSN comes from environment variables in `instrumentation.ts:3,10,20` and `sentry.client.config.ts:7,12`. |
| sea-notes | Stripe stays. Resend and `inference.do-ai.run` appear. OpenAI drops. AWS is absent in both runs. | Under `application/`, see `scripts/generate-invoice.js:20,61`, `src/services/ai/digitalOceanInferenceService.ts:24,88`, `src/services/email/resendEmailService.ts:49,121` and `src/services/billing/stripeBillingService.ts:44,80`. The S3 endpoint is a variable in `src/services/storage/spacesStorageService.ts:66`. Line 104 sends through that client. |
| skateshop | Unchanged. Resend, Stripe, `fonts.googleapis.com`. | `apps/web/src/lib/email.ts:56,59`, `apps/web/e2e/discount-codes.spec.ts:217`, `apps/web/src/lib/og.tsx:213`. |
| ecom | Unchanged. Stripe. | `src/server/src/infra/payment/stripe.ts:3`, `src/server/src/modules/checkout/checkout.service.ts:52`. |
| chadnext | Unchanged. Resend, Stripe, `api.github.com`. | `src/lib/server/mail.ts:8,17`, `src/lib/server/payment.ts:6`, `src/app/api/stripe/route.ts:25`, `src/app/api/auth/login/github/callback/route.ts:25`. |

- **Limits accepted for the PoC (owner, 2026-12-15).** The cases listed in [cargo-workspace.md](../architecture/cargo-workspace.md) for #196 and #197 stay as they are: rare redirects that still name the package's provider, calls that are not listed, and deletions the extractor cannot see. Nested Prisma deletes are #200.

**#202, security gate (2026-12-16).** Extractor 0.1.27 stores no host for an ordinary outbound call when the host read may be a piece of credentials, as in `fetch('https://user#x:pw@host')`. The call is listed with its file instead. Runs from older extractors are refused until the repository is analysed again; an old store file keeps what it held until it is deleted. The rule, the dropped hosts and the remainder: [cargo-workspace.md](../architecture/cargo-workspace.md#architecture-claims-m2-129). Whole-repository `e2_emit` on codu, sea-notes, skateshop, ecom and chadnext, 0.1.26 to 0.1.27: output byte-identical, no external host lost or gained.
- **Accepted for the local store only, not for egress (owner, 2026-12-17, decision 0018):** dotted credentials with no `:` to give them away (`https://my.token/rest@host`) still read as a host, because `https://unpkg.com/react@latest` has the same shape. So do dotted ones before a host that is a template expression, a bare number or percent-encoded.

- #168 is deferred until after M0; deletion operations are classified in the provider catalogue (owner, 2026-12-15).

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
- **Professional legal review** of the GDPR slice before any legal-accuracy evaluation; engineering evaluation does not wait for it (#20, #18).
- **SQLite for a strictly local mode** was not adopted (decision 0001). It can be revisited through the storage interface.

## Unresolved inputs

- The NotebookLM synthesis mentioned in the brief has not been supplied.
