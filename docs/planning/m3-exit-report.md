# M3 exit report

Issue #165, part of spec #111. First run on 2026-12-11 (macOS, release build) from the #165 branch based on `issue-111-m3-knowledge-evaluation` at `bb881fa`; it failed on codu (§3, "First run"). The defects it found (D1 to D3, §4) were fixed on branch `issue-165-m3-exit-fixes` and the whole check was run again the same day. After the review rounds in §6, the whole check was run a final time on `c9cb032` (extractor 0.1.24). That run is the result below. No API credits were used and no paid run was started; every stage is deterministic.

**Result: `scripts/m3-exit-check.sh` passes (verified: its last line is `M3 exit check: PASS`).**
- The M1 and M2 exit checks pass, and E2 arm X condition 2 equals the reference in every class.
- All five repositories analyze, evaluate, export and report within the corpus lock's scan scope; every locator reads back and a second run reuses every result.
- Codu, evaluated with its reviewed declarations approved through trusted configuration, is **admissible on all 29 scored rows**.

The fixtures were not edited and no detection rule was weakened (`git diff` on `docs/planning/m3-exit/codu-admissible.yaml` and `codu-declarations.yaml` is empty). The fixes are product changes: the `processes_personal_data` leaf (D1), requirement 9's subject-identifier question (D2), and a trusted analysis scope that binds every extractor, which the exit check now passes per repository (D3, the owner's ruling).

Each finding is marked **verified** (with the command output or file it rests on) or **assumption**.

## 1. How to re-run, and what was run

```
scripts/m3-exit-check.sh
```

The header of `scripts/m3-exit-check.sh` lists its overrides. The script runs these conditions:

| # | Condition | Result |
|---|---|---|
| 0 | The five checkouts in `/Users/danielrispler/work/appintel-e12-corpus` match their pinned content hashes (`prototypes/static-analysis/corpus.json`) | pass (verified) |
| 1–4 | `scripts/m1-exit-check.sh`, unchanged: security tests 1–3, 8 and 10–13 by name; **E2 arm X on the tuning corpus does not regress** (condition 2); codu's locators read back; a second run reuses its results | pass (verified) |
| 5 | M2's five-repository run (`m2_exit_check_on_the_development_corpus`) | pass (verified) |
| 6 | ecom's recorded M2 scores: not scored again | pass (verified: "ecom already scored; not re-scored") |
| 7 | init → `analyze --deterministic-only --exclude …` (which evaluates) → export → `report` on all five repositories, each within the corpus lock's scan scope; codu with its declarations approved; every locator reads back; the second run reuses every result | pass (verified) |
| 8 | codu's export scored against `docs/planning/m3-exit/codu-admissible.yaml` | pass (verified, §3: "codu: every check admissible: pass") |

Conditions 0–6 are `scripts/m2-exit-check.sh`, unchanged. The script gives it a throwaway `OUT` that holds copies of `docs/planning/m2-exit/ecom-e1.json` and `ecom-e2.json`, so ecom is not scored again and the committed M2 summary is not rewritten.

**Scan scope (owner ruling on #165, 2026-12-11: "Honor the corpus lock's scan scope for evaluation").** The fixtures' truth was written over the corpus lock's scope, so condition 7 analyses each repository within it: the script passes `CORPUS_LOCK=prototypes/static-analysis/corpus.json`, and the test gives `analyze` one `--exclude` per pattern of `global_exclude` plus the repository's own `exclude` (`lock_scope` in `cli_tests.rs`). Paths out of scope are listed in the run's `scope` coverage entry as not examined and counted in the report. Without `--exclude` (normal use), scripts and every other path are analysed.

Condition 7 is the ignored test `m3_exit_check_on_the_development_corpus` (`crates/appintel/src/cli_tests.rs`). It writes `docs/planning/m3-exit/corpus-summary.json`, the source of the numbers in §2. It shares `exit_run_in` with the M1 and M2 tests, which now:
- reads back every locator kind: code locators against the snapshot, catalogue locators against the loaded catalogue, declaration locators against the stored context version, and document locators against the supplied file;
- asserts that the second analyze prints `(reused)` for the evaluation and exports identical results.

Condition 8 is `scripts/m3-exit-codu.py`. It applies the fixture's "HOW #165 SCORES A CHECK" steps to codu's export and writes `docs/planning/m3-exit/codu-score.json`, which is the source of §3. The fixture is read through Ruby's YAML parser, since Python's standard library has none.

**Fix made to the exit harness (verified).** On the integration tip, the M1 and M2 exit checks failed on codu. `exit_run` called `as_code().unwrap()` on every evidence locator, and since #151 a third party's catalogue evidence is not a code locator. Re-run before the fix: `cargo test --release -p appintel m1_exit_check -- --ignored` panicked at `cli_tests.rs:949`. The fix is to test code only: catalogue locators are now read back through `Catalogue::read_back`.

**How codu's declarations are approved (verified, the real trusted-configuration path).** The test runs these steps:
1. It writes a copy of `codu-declarations.yaml` into the throwaway data folder, with the notice path made absolute under `$CORPUS/codu`.
2. It names the copy as `declarations_file` in the data folder's `config.toml`, under the `[repositories."…"]` table that `appintel context status` prints.
3. It appends the `approved_context_hash` line that `context status` prints.
4. It checks that `context status` then reports "Approved version: … (the current version)".

Nothing bypasses ingest. The approved version is `359ad758…1bf5`, the hash #164 recorded. The notice reads back with document sha256 `1a0a3d625fef…`. The basis scope is `official`, and the declarations are verified. Unit tests: `the_exit_declarations_point_at_the_notice_under_the_corpus_root` and `the_exit_check_approves_its_declarations_through_trusted_configuration`.

## 2. All five repositories

### Timings (verified, final run at `c9cb032`, `corpus-summary.json`)

| | init | first analyze (with evaluation) | export | second analyze | report |
|---|---|---|---|---|---|
| codu | 0.42 s | 43.2 s | 0.10 s | 1.3 s | 0.10 s |
| sea-notes | 0.42 s | 2.7 s | 0.03 s | 0.3 s | 0.03 s |
| skateshop | 0.44 s | 56.2 s | 0.14 s | 2.2 s | 0.13 s |
| ecom | 0.42 s | 1.2 s | 0.08 s | 1.0 s | 0.08 s |
| chadnext | 0.42 s | 1.7 s | 0.02 s | 0.2 s | 0.02 s |

Codu is close to M2's timings (46.5 s and 1.5 s). Skateshop's first analyze fell from M2's 145 s, and this branch's earlier 143.7 s, to 56.2 s. The likely cause is that Opengrep no longer scans hidden paths such as `.next/` (finding 2 of Codex round 3, §6; assumption, not profiled). Evaluation adds little, and Opengrep still dominates the first analyze.

### Claims, locators, evaluation and reuse (verified)

| | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| Paths out of the lock's scope (not examined) | 86 | 71 | 237 | 7 | 4 |
| Run claims (all supported) | 6,466 | 1,650 | 9,106 | 5,201 | 1,415 |
| Locators read back (run claims and declarations) | 12,080 | 2,529 | 15,782 | 8,173 | 1,884 |
| Declaration claims (approved context) | 3 | 0 | 0 | 0 | 0 |
| Evaluation questions | 172 | 42 | 101 | 191 | 55 |
| Second run: claims, questions and evaluation identical; evaluation reused | yes | yes | yes | yes | yes |
| Report written; no checkout path in it | yes | yes | yes | yes | yes |

All 40,448 locators read back. They include codu's three declarations: scope, system name, and the privacy notice with its document locator. The first run, over whole checkouts, had 36,970 run claims and 64,458 locators; the drop is the out-of-scope code (tests, scripts, seeds, migrations, config files, `cdk/` outside `cdk/lambdas/` on codu). Questions rose on codu (126 to 172) and ecom (166 to 191). Assumption, not counted per kind: most of the rise is D2's subject-identifier questions, one per data container that may hold personal data.

### Values per requirement (verified)

Codu has its declarations approved. The other four run without declarations, so `scope_declared` is unknown with a question there, and applicability is unknown whatever `processes_personal_data` gives (`when` with an unknown condition, `verification.md` §3.3).

| Requirement | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| applicability (all five) | applies | unknown | unknown | unknown | unknown |
| 3 technical / documentation / legal | needs review / unknown / needs review | needs review / unknown / needs review | unknown / unknown / needs review | needs review / unknown / needs review | needs review / unknown / needs review |
| 6 technical / documentation | unknown / satisfied | needs review / unknown | unknown / unknown | unknown / unknown | unknown / unknown |
| 9 technical / documentation / legal | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review |
| 12 technical / legal | unknown / needs review | unknown / needs review | unknown / needs review | unknown / needs review | unknown / needs review |
| 13 technical / documentation / legal | unknown / unknown / needs review | needs review / needs review / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review |

Codu's requirement 12 technical facet is now unknown, not violated: the only personal-data log paths the first run found were in `scripts/seed-notifications.ts`, which is out of scope. Sea-notes' requirement 6 technical and requirement 13 technical and documentation facets moved from unknown to needs review between the two runs; assumption: through its scope (71 paths out of scope), not checked per item.

## 3. Codu against the reviewed fixtures

The fixtures are `codu-admissible.yaml` and `codu-declarations.yaml`, accepted by the owner in #164. Open points O1–O8 take their defaults from `review-164.md`.

**Per-row outcome (verified, `codu-score.json`).** "Derived" is the value the fixture's rules give for what the run found and established. The fixture defines no numeric score, and none is given here.

| Row | Run value | Derived | Admissible | Spurious items | Evidence errors / questions | Detection misses (do not fail, O4) |
|---|---|---|---|---|---|---|
| applicability gdpr-3, 6, 9, 12, 13 | applies | applies | yes | – | `processes_personal_data` true "by name signal, at most medium confidence" (e.g. `drizzle/EmailChangeRequest/$.newEmail`) | – |
| `erasure_reaches_datastores` | unknown | unknown | yes | 0 | trigger and subject identifier both asked | DynamoDB rate-limit table, S3 upload bucket |
| `erasure_reaches_processors` | unknown | unknown | yes | 0 | roles and trigger asked | Beehiiv, IndexNow, fonts.googleapis.com hosts; Google Sheets, Fathom, PostHog (no catalogue) |
| `erasure_route_for_every_holder` | unknown | unknown | yes | 0 | erasure process asked per holder (52) | as above, plus DynamoDB and S3 |
| `exception_17_3` (leaf) | false | false | yes | – | – | – |
| `erasure_legal_judgement` | needs review | needs review | yes | – | – | – |
| `transport_encryption` | needs review | needs review | yes | – | none | the Media embed's `http://` iframe (`Media.tsx:119`, the true instance); paths to api.beehiiv.com, api.indexnow.org, fonts.googleapis.com |
| `encryption_at_rest` | unknown | unknown | yes | 0 | asked for both postgres items | DynamoDB, S3 |
| `access_control_on_endpoints` | unknown | unknown | yes | 0 | none; counts match the lists (1 guarded, 16 unguarded, 5 confirmed eligible); eligibility asked for the 11 unknown | guards on verify-email, sync-feeds, getUploadUrl and the four cron endpoints (O5) |
| `no_personal_data_in_logs` | needs review | needs review | yes | – | none (`scripts/` is out of scope) | `auth.ts:117`, `server/db/index.ts:33` (O3), `utils/sendEmail.ts:82` (the field access `$.envelope` is established but not classified as personal) |
| `security_appropriateness_judgement` | needs review | needs review | yes | – | – | – |
| `transfer_status_established` | unknown | unknown | yes | 0 | location asked for both; no location established inside the EEA | Beehiiv, IndexNow, fonts.googleapis.com; Google Sheets, Fathom, PostHog |
| `transfer_basis_recorded` | unknown | unknown | yes | 0 | transfer mechanism asked for both | as above |
| `transfer_legal_judgement` | needs review | needs review | yes | – | – | – |
| `recipients_stated_in_notice` | unknown | unknown | yes | 0 | asked for both | as above |
| `transfers_stated_in_notice` | unknown | unknown | yes | 0 | asked for both | as above |
| `privacy_notice_supplied` | satisfied | satisfied | yes | – | – | – |
| `retention_mechanism` | needs review | needs review | yes | 0 | both postgres items eligible by name signal; no mechanism established (O8 not reached); question asked | DynamoDB (TTL, compliant), S3 |
| `retention_period_declared` | unknown | unknown | yes | 0 | asked for both | DynamoDB, S3 |
| `retention_adequacy_judgement` | needs review | needs review | yes | – | – | – |

**First run (before the fixes), 22 of 29 rows admissible (verified then, `codu-score.json` at `b7f46a8`).** Three failures, each now fixed (§4):
1. **Applicability, five rows: evaluation error.** The classifier signals were established, but the `processes_personal_data` leaf had no implementation ("condition not implemented"), so every requirement's applicability was unknown.
2. **`erasure_reaches_datastores`: evaluation error (the question).** With no trigger declared, only `gdpr:erasure_trigger` was asked; the fixture also requires `gdpr:subject_identifier` when it is unknown.
3. **`no_personal_data_in_logs`: evidence error.** It was violated on `scripts/seed-notifications.ts:79` and `:100`, which the fixture does not list. `scripts/` is outside the corpus lock's scope, the code the fixture's truth was written over. The owner ruled to honour the lock's scope for evaluation, not to change the fixture or the detection rule.

**The run matches the derived value on every row (verified).** Besides the three rows above, they include:
- every inventory row on its found items;
- the four legal rows;
- `privacy_notice_supplied`;
- the 17(3) leaf;
- `retention_mechanism`: two Drizzle and Compose datastores are "several databases", so the daily-review deletes are not credited, and O8's evidence error does not arise.

There are no spurious items. All 17 endpoints were found, the two recipients matched by organisation, and the data containers are tables of the one Drizzle schema, matched to `postgres`.

**How the scorer reads the export (verified, a limit of the export).** The fixture asks for each result's coverage items by natural key, and for the claims each result cites. The export provides:
- **Items.** Every inventory result's coverage statement lists its items by natural key (`<query> found: N items (k1, …)`). The scorer reads them from there.
- **Per-item values.** A check that is a whole facet exports its items as children. A check inside an `all_of` facet exports only its own value: the technical facets of requirements 6, 9 and 12. Their item values are derived from the statement's lists (guarded, unguarded, confirmed), cross-checked against the counts the statement gives.
- **Cited claims.** Results cite claims only in statement text, by site or key, not by claim identity. The `personal_data_signal` claims are derived during evaluation (`crates/pack/src/lib.rs:196`) and are not in the export. The scorer takes the established signals from the statements that cite them.

The fixture's last scoring paragraph says a check whose derivation needs something the export lacks is failed. No row's value here depended on a signal the statements do not show, so no row was failed on this ground alone. Since D1, the applicability leaf's own coverage statement lists the signals it rests on. On a strict reading of that paragraph, every row that relies on a name signal would fail on it as well: applicability, `retention_mechanism`, `access_control_on_endpoints` and `erasure_route_for_every_holder`. This is recorded as D4 for the owner. The exit verdict above does not apply that strict reading.

## 4. Defects and open items for follow-up

No product code was changed here.

- **D1. `processes_personal_data` was not implemented. Fixed** (`personal_data::processes_personal_data`, wired in `crates/pack/src/lib.rs::condition`). True on any declared data category or a name signal no approved manual verification sets aside, labelled "by name signal, at most medium confidence"; false only on an approved manual verification of `system:<repository>` ("holds no personal data"); otherwise unknown with a `gdpr:data_category` question on the system. CLI tests in `personal_data_tests.rs`: `a_name_signal_makes_the_system_process_personal_data_by_name_signal`, `with_no_signal_or_declared_category_the_system_leaf_is_unknown_with_a_question`, `an_approved_manual_verification_of_the_system_makes_the_leaf_false`, `a_name_signal_outranks_a_verification_of_the_system`.
- **D2. Requirement 9 asked no subject-identifier question while the erasure trigger was undeclared. Fixed** (`crates/pack/src/erasure.rs`, `container_property`). Without a trigger, every container whose eligibility is not false and that has no declared identifier asks `gdpr:subject_identifier`, beside the one trigger question. CLI test `with_neither_trigger_nor_identifier_declared_the_datastore_row_asks_for_both` (`erasure_tests.rs`).
- **D3. Paths outside the lock's scope decided a requirement. Fixed by the owner's ruling (2026-12-11):** "Honor the corpus lock's scan scope for evaluation. Fix the scope mismatch, not the detection rule or ground truth."
  - AppIntel already had a trusted scope input, `analyze --exclude REGEX` (command line only; `.appintel.toml` has no such key, so a repository cannot change it). It applied to TypeScript code files only.
  - It now binds every extractor (`appintel_extractor_ts::Scope`; out-of-scope facts are dropped in `analysis.rs`, and package.json and Compose records become `excluded`).
  - A `scope` coverage entry lists the paths not examined, and the report prints their count.
  - The patterns are in the TypeScript fingerprint, so a scope change re-extracts and changes the evaluation basis: no result is reused across scopes.
  - The exit check passes the lock's scope per repository. With no scope given, everything is analysed.
  - CLI tests: `a_file_outside_the_analysis_scope_does_not_contribute_to_requirement_results` (`security_tests.rs`: the same seed script violates the log row in scope, does not decide it out of scope, and is violated again back in scope) and `the_analysis_scope_binds_the_artifact_extractors_too` (`cli_tests.rs`).
  - Extractor output was unchanged by D3 (version 0.1.16 then; 0.1.24 after the §6 review rounds).
- **D4. Results do not carry cited claims as data.**
  - `personal_data_signal` claims are derived during evaluation and not exported.
  - Per-item values are lost for checks inside an `all_of` facet, since a `ResultChild` has no children.
  - Results trace to claims only through statement text. Story 58 ("every result keeps tracing to claims and evidence whose locators read back") holds only through that text.
- **#168, requirement 9's processor row (open, unchanged).** No extracted fact ties an SDK call's arguments to the subject identifier, or classifies an SDK operation as a deletion at its provider. So `erasure_reaches_processors` can never be satisfied. The codu row is unknown in any case, because no trigger is declared.
- **Detection misses on codu (verified, they do not fail the exit under O4's default):**
  - DynamoDB and S3 datastores: the SDK calls are seen, but no datastore entity is made.
  - Static hosts in template literals or module constants: Beehiiv, IndexNow, fonts.googleapis.com. These are listed as "outbound calls to a host that is not static".
  - Non-next-auth guards: the `CRON_SECRET` bearer check, `getServerAuthSession` reached through a wrapper, the admin role, and `authActionClient`.
  - Log values through locals or library objects: `auth.ts:117`, `utils/sendEmail.ts:82`, and the Drizzle logger.
  - The Media embed's constructed `http://` iframe.

  The O4 candidates for must-find all remain misses: `auth.ts:117`, and AWS through Bedrock and DynamoDB. AWS *is* found, through the catalogue's SDK mapping.
- **Carried from M2:** CDK resources are not parsed; skateshop's Drizzle models; redaction is best-effort; no Oxc size or time limit.

## 5. Acceptance criteria (#165)

| Criterion | Result |
|---|---|
| All five repositories evaluate and report | pass (verified, condition 7) |
| Codu's values are admissible for every check | pass (verified, condition 8: 29 of 29 rows, after the D1 to D3 fixes) |
| Every result locator reads back; a second run reuses results | pass (verified, condition 7: 40,448 locators; evaluation reused, identical) |
| E2 arm X condition 2 and the M1 and M2 exit checks pass | pass (verified, conditions 1–6: "M1 exit check: PASS", "M2 exit check: PASS") |
| Status and index updated | done |

## 6. Final review rounds and remaining limitations

After the first pass, the branch was reviewed again on the owner's instruction (2026-12-11). Each round's findings were checked in code, fixed test-first, and merged. The full exit check was then run again on the final tip, `c9cb032` (§1 table; verified: "M3 exit check: PASS", codu admissible on every scored row, 40,448 locators read back).

| Round | Reviewer | Findings | Outcome |
|---|---|---|---|
| Outside review | Gemini (`gemini-4-neon-medium`) | 4 | 3 fixed (`de3e0bd`, `4d0c8c8`, `05275ea`), 1 rejected (exports are write-only; Codex agreed for the CLI and store) |
| Codex 1 | `gpt-6.2-astra` | 6 blocking | all fixed (`924f58a`..`8eec3ff`; migration 011) |
| Codex 2 | `gpt-6.2-astra` | 7 blocking | all fixed, owner's choice (`f300ab3`..`e29d57e`; migration 012) |
| Codex 3 | `gpt-6.2-astra` | 8 | 1, 2, 3, 6, 7 and 8 fixed (`0e1525a`..`03a734f`). 4 and 5 deferred to #169, with a legacy guard (migration 013) |
| Targeted checks | `gpt-6.2-astra` | 4, then 2, then 1 | fixed (`e46b240`..`892c198`, `de9dc30`, `c9cb032`). Final verdict on `c9cb032`: CLEAN |

The extractor ends at 0.1.24. Each change to it passed the E2 arm X check with zero regressions (verified). Codex judged PostgreSQL execution of migrations 011–013 non-blocking; it has not been run, because no PostgreSQL is installed here.

**Remaining limitations (accepted for M3):**
- **#169 (deferred; resolved 2026-12-15 by migration 016, which drops the legacy rows and requires a re-analysis, and removes the guard below).** The migration 012 backfill, and runs recorded before migration 011, can carry another run's index or inputs.
  - Guard: such an evaluation decides nothing. Every satisfied or violated value becomes needs review, with "legacy data; re-analyze".
  - Its results are neither kept nor reused.
  - Applicability is not capped, since it reads only the run's own claims. Codex agreed.
  - Migration 013 marks every pre-existing index row legacy, so a version-12 development store needs one re-analysis.
- **Opengrep's own tsconfig discovery ignores `--exclude`.**
  - An out-of-scope or symlinked root tsconfig stops the engine, and its candidates stay unknown. This is conservative even for a symlink to an in-scope file.
  - An out-of-scope nested tsconfig's `exclude` can still narrow Opengrep's scan. It is part of the engine key but not refused.
- **Symlinks.** A resolver-input symlink is keyed by its real in-repository target, and a target outside the repository is never read. An intermediate-directory swap during a scan can at most make AppIntel hash up to 1 MiB of an outside file; the content is never kept.
- **Same-origin marking.** A base URL set through a client the extractor does not resolve (other than axios options, `create` and any write to `.defaults`) is not detected.
- **Leftovers Codex marked non-blocking:**
  - Coverage cached before the upgrade can still list a hidden `.storybook` parse error until re-analysis.
  - The skeleton can keep a short-form identifier candidate beside a fully qualified declaration. Several declared identifiers make the deletion need review, so no identifier is ever chosen by order.
- **One structural index is kept per scope**, and none is pruned.
- **Item-level erasure statements** (for example "several subject identifiers declared") are not in the export or report; only the row value is.
