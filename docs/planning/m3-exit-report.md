# M3 exit report

Issue #165, part of spec #111. Run on 2026-12-11, macOS, release build, from the #165 branch based on `issue-111-m3-knowledge-evaluation` at `bb881fa`. No API credits were used and no paid run was started; every stage is deterministic.

**Result: `scripts/m3-exit-check.sh` fails on one condition.** The M1 and M2 exit checks pass, E2 arm X condition 2 equals the reference in every class, and all five repositories analyze, evaluate, export and report, with every locator reading back and a second run reusing every result. Codu, evaluated with its reviewed declarations approved through trusted configuration, is **not admissible on 7 of 29 scored rows**:
- the applicability outcome of all five requirements (the `processes_personal_data` leaf has no implementation);
- `erasure_reaches_datastores` (its value is right but the subject-identifier question is missing);
- `no_personal_data_in_logs` (violated on a path the fixture does not list as a true instance).

No product code was changed to make a row pass, and the fixtures were not edited (`git status` shows them unchanged). §4 lists the defects for follow-up.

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
| 7 | init → `analyze --deterministic-only` (which evaluates) → export → `report` on all five repositories; codu with its declarations approved; every locator reads back; the second run reuses every result | pass (verified) |
| 8 | codu's export scored against `docs/planning/m3-exit/codu-admissible.yaml` | **FAIL** (verified, §3) |

Conditions 0–6 are `scripts/m2-exit-check.sh`, unchanged. The script gives it a throwaway `OUT` that holds copies of `docs/planning/m2-exit/ecom-e1.json` and `ecom-e2.json`, so ecom is not scored again and the committed M2 summary is not rewritten.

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

### Timings (verified, final run, `corpus-summary.json`)

| | init | first analyze (with evaluation) | export | second analyze | report |
|---|---|---|---|---|---|
| codu | 0.47 s | 45.5 s | 0.13 s | 1.5 s | 0.12 s |
| sea-notes | 0.46 s | 4.3 s | 0.06 s | 0.6 s | 0.05 s |
| skateshop | 0.48 s | 150.3 s | 0.29 s | 4.2 s | 0.27 s |
| ecom | 0.47 s | 1.3 s | 0.08 s | 1.0 s | 0.08 s |
| chadnext | 0.49 s | 1.8 s | 0.02 s | 0.2 s | 0.02 s |

These are close to M2's timings: codu 46.5 s and 1.5 s, skateshop 145 s and 4.1 s. Evaluation adds little, and Opengrep still dominates the first analyze.

### Claims, locators, evaluation and reuse (verified)

| | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| Run claims (all supported) | 8,126 | 3,520 | 18,671 | 5,226 | 1,427 |
| Locators read back (run claims and declarations) | 15,891 | 5,667 | 32,810 | 8,190 | 1,900 |
| Declaration claims (approved context) | 3 | 0 | 0 | 0 | 0 |
| Evaluation questions | 126 | 53 | 105 | 166 | 52 |
| Second run: claims, questions and evaluation identical; evaluation reused | yes | yes | yes | yes | yes |
| Report written; no checkout path in it | yes | yes | yes | yes | yes |

All 64,458 locators read back. They include codu's three declarations: scope, system name, and the privacy notice with its document locator.

### Values per requirement (verified)

Codu has its declarations approved. The other four run without declarations, so `scope_declared` is unknown with a question there.

| Requirement | codu | sea-notes | skateshop | ecom | chadnext |
|---|---|---|---|---|---|
| applicability (all five) | unknown | unknown | unknown | unknown | unknown |
| 3 technical / documentation / legal | needs review / unknown / needs review | needs review / unknown / needs review | unknown / unknown / needs review | needs review / unknown / needs review | needs review / unknown / needs review |
| 6 technical / documentation | unknown / satisfied | unknown / unknown | unknown / unknown | unknown / unknown | unknown / unknown |
| 9 technical / documentation / legal | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review |
| 12 technical / legal | violated / needs review | unknown / needs review | unknown / needs review | unknown / needs review | unknown / needs review |
| 13 technical / documentation / legal | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review | unknown / unknown / needs review |

Applicability is unknown on every repository because the `processes_personal_data` leaf returns "condition not implemented". That holds even where the classifier found personal-data signals (§4, D1).

## 3. Codu against the reviewed fixtures

The fixtures are `codu-admissible.yaml` and `codu-declarations.yaml`, accepted by the owner in #164. Open points O1–O8 take their defaults from `review-164.md`.

**Per-row outcome (verified, `codu-score.json`).** "Derived" is the value the fixture's rules give for what the run found and established. The fixture defines no numeric score, and none is given here.

| Row | Run value | Derived | Admissible | Spurious items | Evidence errors / questions | Detection misses (do not fail, O4) |
|---|---|---|---|---|---|---|
| applicability gdpr-3, 6, 9, 12, 13 | unknown | applies | **no** | – | `processes_personal_data` unknown, "condition not implemented", although name signals are established (e.g. `drizzle/user/$.email`) | – |
| `erasure_reaches_datastores` | unknown | unknown | **no** | 0 | **question missing:** trigger asked, subject identifier not asked | DynamoDB rate-limit table, S3 upload bucket |
| `erasure_reaches_processors` | unknown | unknown | yes | 0 | roles and trigger asked | Beehiiv, IndexNow, fonts.googleapis.com hosts; Google Sheets, Fathom, PostHog (no catalogue) |
| `erasure_route_for_every_holder` | unknown | unknown | yes | 0 | erasure process asked per holder (52) | as above, plus DynamoDB and S3 |
| `exception_17_3` (leaf) | false | false | yes | – | – | – |
| `erasure_legal_judgement` | needs review | needs review | yes | – | – | – |
| `transport_encryption` | needs review | needs review | yes | – | none | the Media embed's `http://` iframe (`Media.tsx:119`, the true instance); paths to api.beehiiv.com, api.indexnow.org, fonts.googleapis.com |
| `encryption_at_rest` | unknown | unknown | yes | 0 | asked for both postgres items | DynamoDB, S3 |
| `access_control_on_endpoints` | unknown | unknown | yes | 0 | none; counts match the lists (1 guarded, 16 unguarded, 5 confirmed eligible); eligibility asked for the 11 unknown | guards on verify-email, sync-feeds, getUploadUrl and the four cron endpoints (O5) |
| `no_personal_data_in_logs` | violated | needs review | **no** | – | **2 evidence errors:** email and username reach `console.log` at `scripts/seed-notifications.ts:79` and `:100`, which the fixture does not list as true instances | `auth.ts:117`, `server/db/index.ts:33` (O3), `utils/sendEmail.ts:82` (the field access `$.envelope` is established but not classified as personal) |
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

**Classification of the failures:**

1. **Applicability, five rows: evaluation error.** The run established the evidence: the classifier signals appear in requirements 3 and 9 as "by name signal". But the leaf that reads it is not implemented (`crates/pack/src/lib.rs:361-373`: only `scope_declared` and `exception_recorded` have code). Applicability is a value error on every requirement.
2. **`erasure_reaches_datastores`: evaluation error (the question).** The fixture's question field names "the erasure trigger and the subject identifier (when unknown)". With no trigger declared, `crates/pack/src/erasure.rs` asks only `gdpr:erasure_trigger`. `gdpr:subject_identifier` is asked only for a container a declared trigger reaches (`ask_identifier`, `:413`). The value itself is the derived one.
3. **`no_personal_data_in_logs`: evidence error, so the value is wrong; the owner should rule.**
   - The fixture's rule says a personal-data field in a log sink at a non-instance is an evidence error. The derived value is then needs review, and violated is a value error.
   - The claims are factually right: the seed script logs `targetUser.email` (`scripts/seed-notifications.ts:79`).
   - But `scripts/` is outside the corpus lock's scope (`global_exclude` in `prototypes/static-analysis/corpus.json`), which is the code the fixture's truth was written over. AppIntel analyses the whole checkout. Assumption: the fixture omitted the path because of the lock's scope, not because it judged the log harmless.
   - The owner decides whether this is a fixture gap or a scoping rule for the run. This ticket changes neither the fixture nor the run.

**The run matches the derived value on the other 22 rows (verified).** They include:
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

The fixture's last scoring paragraph says a check whose derivation needs something the export lacks is failed. No row's value here depended on a signal the statements do not show, so no row was failed on this ground alone. On a strict reading of that paragraph, every row that relies on a name signal would fail on it as well: applicability, `retention_mechanism`, `access_control_on_endpoints` and `erasure_route_for_every_holder`. This is recorded as D4 for the owner. It does not change the exit verdict, which already fails.

## 4. Defects and open items for follow-up

No product code was changed here.

- **D1. `processes_personal_data` is not implemented** (`crates/pack/src/lib.rs:361`).
  - Every requirement's applicability is unknown on all five repositories, and an `unknown_leaf` question is raised.
  - Owner settings on #111 approved the trees with this leaf, and story 17's signal is meant to make it true.
  - Fix: a leaf that is true when a supported `personal_data_signal` or a declared category exists, false only by an approved manual verification, otherwise unknown.
- **D2. Requirement 9 asks no subject-identifier question while the erasure trigger is undeclared** (`crates/pack/src/erasure.rs:413`, `:525`). The fixture requires both questions.
- **D3. Log paths outside the lock's scope.** `no_personal_data_in_logs` is violated on `scripts/seed-notifications.ts` (§3, item 3). The owner should rule whether the fixture should list it or whether the run should exclude dev scripts. This needs a ruling, not a code fix.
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
| Codu's values are admissible for every check | **fail** (verified, condition 8): applicability (D1), `erasure_reaches_datastores` question (D2), `no_personal_data_in_logs` (D3) |
| Every result locator reads back; a second run reuses results | pass (verified, condition 7: 64,458 locators; evaluation reused, identical) |
| E2 arm X condition 2 and the M1 and M2 exit checks pass | pass (verified, conditions 1–6: "M1 exit check: PASS", "M2 exit check: PASS") |
| Status and index updated | done |
