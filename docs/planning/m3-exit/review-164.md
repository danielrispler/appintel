# #164: assessment of the outside review of codu's exit fixtures

The owner received an outside review (Codex) of the draft fixtures from #163 for the M3 exit check (spec #111). This document checks each claim against the accepted specification and the pinned codu source, and records what changed in `codu-admissible.yaml` and `codu-declarations.yaml`. Expected values come from the spec and the source only. No AppIntel run, golden file or M2 run output on codu was read.

- **Source:** the codu snapshot at commit `4c0de11926963d4125bfb51926d9fa23dd61ae4e`. The copies under `appintel-e12-corpus/codu` and `appintel-e12-tuning/corpus/codu` are identical (`diff -rq`, 698 files). Locators below are relative to that root. I did not repeat Codex's comparison against the GitHub blob hashes (unverified here). `scripts/m2-exit-check.sh` condition 0 checks the content hash.
- **Rules:** spec #111 and the owner's settings comment; `gdpr-pack.md` §4.1 and §4.2; `verification.md` §3.3 to §3.8; `business-context.md`; `context.schema.json`; the pack's `catalogue.json`.
- **Marks:** *verified* means checked in source or documents, with the locator given. *Assumption* means my reading, open to the owner.
- **Status:** not signed off. #164's acceptance needs the owner's sign-off on the revised files.

## Finding 1: requirement 6 and requirement 13

**Claim.** Both technical rows of requirement 6 must be unknown with a question for the recipients found. The transfer row must not allow needs review because of a US legal seat. A declared region cannot make requirement 13 satisfied. `privacy_notice_supplied` stays satisfied.

**Verdict: agree.**

- **Requirement 6 technical rows (verified).**
  - The spec's Solution says: "Wherever M3 needs something only AI can produce (notice extraction for requirement 6, …), the dependent item is unknown with a question, exactly as `verification.md` §3.7 prescribes."
  - Ticket #159 says the same: "naming claims come only from M4's AI extraction, so items are unknown with a question unless a person confirms".
  - The declarations schema has no group in which a person could confirm a naming claim (`context.schema.json` properties).
  - The draft's needs review relied on a deterministic text search that M3 does not perform.
- **Transfer row (verified).** Whatever the run decides about the destination, the property needs a statement claim, and none can be established in M3. So an eligible item is unknown too. Needs review is never reachable on a nonempty inventory.
- **Requirement 13 (verified).** `gdpr-pack.md` §4.1: "A declared location alone leaves the leaf unknown, and the report shows the declared value beside it." The catalogue entry `aws` has `processing_locations: []` and `region_fixes_processing: false` (`crates/pack/catalogue.json`). So the literal `eu-west-1` (`utils/sendEmail.ts:28`) resolves nothing. The draft's `if_declared … satisfied` contradicted §4.1.
- **Privacy notice (verified).** The §4.2 row says "a notice document recorded in the approved context", and the draft already had satisfied.

**Change.**
- Both requirement 6 technical rows: unknown for a nonempty inventory, needs review only for an empty one (absence rule, §3.6).
- Requirement 13: the declared-region path is removed. The row is unknown for every truth recipient.
- `privacy_notice_supplied` stays satisfied.

## Finding 2: requirement 9

**Claim.** The two technical rows allow needs review, but neither the erasure trigger nor the subject identifier is declared, so both must be unknown with a question. A settings-page instruction is a contact route, not erasure. The 17(3) entry tests `applies` twice; the leaf should be tested as false. Role and storage need evidence per activity.

**Verdict: agree.**

- **Undeclared trigger (verified).** Spec Implementation Decisions: "undeclared means requirement 9's technical rows are unknown with a question". #155 repeats it.
- **Settings page (verified).**
  - The page says only "Permanently remove your account and data. Contact us to start." (`app/(app)/settings/_client.tsx:525`).
  - The schema's `erasure_trigger` is "the function or endpoint through which a data subject's erasure request enters the application".
  - No code deletes a user. The ORM delete sites in `server`, `app`, `utils` and `cdk/lambdas` touch other tables only, for example `server/api/router/profile.ts:116` and `server/api/router/admin.ts:186`.
  - So the draft's `if_declared: manual_request` would have declared a trigger that does not exist in code.
- **The 17(3) leaf (verified).** `verification.md` §3.4: "A leaf that asks whether something is recorded is false when the approved version has no such item."
- **Processor eligibility (verified).** §4.2 requires "the recipient acts as a processor in this processing activity (a role claim), and receives and stores the subject's personal data, by a catalogue entry or a declaration". Neither is declared, and the catalogue holds no storage fact.

**Change.**
- Both technical rows and the documentation row: unknown, with required questions on the trigger and identifier, the roles, and the erasure processes.
- `exception_17_3` now expects the leaf to be false, separately from the requirement outcome.
- The `if_declared` paths are removed.

## Finding 3: the logs and transport rows

**Claim.** Codu logs the new user's email after an admin grant. Its metadata handler accepts and fetches an `http:` URL. Violated must be admissible when the run establishes such a path, and needs review with the gap otherwise. A message that merely mentions "email", or a dynamic URL with an unresolved scheme, is not enough. Missed instances are scored separately.

**Verdict: agree on the rule. Partly agree on the instances.**

- **Logs (verified).**
  - `auth.ts:117` logs `Granted ADMIN role to ${email}`, with `email` destructured from the created user at `auth.ts:105`. It runs only when the email is on the admin list (`auth.ts:114`), so the draft's "the new user's email is logged" was too broad. Codex's wording is right.
  - Two further instances: `utils/sendEmail.ts:82` logs nodemailer's envelope with the recipient address, and `server/db/index.ts:33` logs query parameters in development only (`:45`).
  - §3.8: "when an instance was found, violated is admissible", and needs review when none was found.
  - The draft listed violated only as an aside (`if_run_finds_path`). It is now the rule.
  - `auth.ts:108` and `:109` mention the word "email" without logging any value. Reporting violated on them is an evidence error.
- **Transport: the rule is agreed, the instance is not (verified).**
  - `app/api/fetch-metadata/route.ts:150-157` accepts `http:` or `https:` and `:186` fetches the URL.
  - The scheme is runtime input from a signed-in user, and the request carries no personal data: only a fixed User-Agent (`:188-192`). Codex's own criterion, "a dynamic URL whose scheme remains unresolved [is] insufficient", excludes it.
  - No `rejectUnauthorized: false`, no `NODE_TLS_REJECT_UNAUTHORIZED`, and no `http://` literal to a non-local host exists in the scanned code. The `http://` literals are localhost in development: `server/trpc/shared.ts:12`, `utils/trpc.ts:12`, `server/lib/url.ts:52`.
  - The draft's needs review stands as the derived value for codu. Violated is admissible only for a true instance, and codu has none unless the owner rules otherwise (O2).

**Change.**
- Both rows are now rules over reported instances: true instances, non-instances (traps) and possible but unresolved ones are listed.
- Instances the run misses are detection misses.

## Finding 4: endpoint and recipient inventories

**Claim.** `verify-email` is guarded. The public feed emits author names and usernames. The recipient inventory omits Fathom, PostHog and IndexNow. Source-supported transfers should be told apart from provider role, storage and location. Endpoint identities, guard evidence and counts should be checked together.

**Verdict: agree.**

- **`verify-email` is guarded (verified).**
  - `app/api/verify-email/route.ts:22-29` returns 401 without a session, using `getServerAuthSession`, which wraps `auth()` (`server/auth.ts`).
  - `:33-38` binds the token to the session user.
  - The draft listed it as unguarded.
- **`feed.xml` handles personal data (verified).** `app/feed.xml/route.ts:42`, `:60` and `:69` read and emit the author's username and name. The draft said "likely not".
- **Missing recipients (verified).**
  - Fathom: `components/Fathom/Fathom.tsx:31-34`, which sends the page URL and referrer.
  - PostHog: `components/PageViews/PageViews.tsx:18-20` and `app/providers.tsx:10`, with the host from the environment.
  - IndexNow: `server/lib/indexnow.ts:11` and `:37`. It receives `/{username}/{slug}` URLs (`server/lib/post-go-live.ts:27-59`).
- **Further draft errors (verified).**
  - The DynamoDB table and the S3 bucket are written from scanned code: `server/lib/rateLimit.ts:83-127`, `utils/s3helpers.ts:8-9` and `server/common/getPresignedUrl.ts`. Only their CDK definitions are excluded. The draft called them invisible.
  - The draft said Sentry receives "events with user context", but there is no `setUser` call and no `sendDefaultPii` option anywhere.
  - SES email goes through the nodemailer transport (`utils/sendEmail.ts:53`, `:70`). That is a hand-off, which story 25 says never makes a recipient. AWS is found through Bedrock (`server/lib/autoReview.ts:86`) and DynamoDB (`server/lib/rateLimit.ts:118`).
  - `fonts.googleapis.com` (`lib/og/fonts.ts:22`) is an unmapped static host, which story 25 makes an inventory item.
  - The GitLab sign-in provider (`auth.ts:31`) was omitted beside GitHub.
- **Effect on values (verified against the rules).**
  - Google Sheets, Fathom and PostHog have no catalogue entry and no static host, so M3's rules cannot produce them. Missing them is a detection miss, not a value error.
  - Adding them changes no derived value.

**Change.**
- Shared truth inventories: datastores, recipients and the 17 endpoints. Each entry carries its natural key, locator, true eligibility, true property, and how M3 could find it.
- The recipient entries separate the transfer seen in source from location and from role and storage.
- `access_control_on_endpoints` matches the report's guarded, unguarded and unresolved counts per endpoint key, so swapping endpoints with the same totals fails.

## Main correction: evidence-conditioned expectations

**Claim.** Replace unconditional value lists with expectations derived from the items found and the evidence established. Record misses separately. Tell an empty unverified inventory apart from a nonempty unresolved one. Keep "no numeric score", but stop a constant unknown or needs review from passing on contradictory evidence.

**Verdict: agree.** This is §3.8 as written: the admissible output is computed "from the constructed truth, restricted to the items or instances the run found, together with the evidence and standing the run established for each found item".

**Change.** `codu-admissible.yaml` is rewritten in that form (header `FORMAT` and `HOW #165 SCORES A CHECK`). Per check, #165 reports the following, with no score:
- spurious items;
- evidence errors (an established fact the truth contradicts);
- whether the value equals the derived value;
- whether the required question is present;
- the detection misses.

A constant unknown fails on:
- the applicability outcome (applies);
- the exception leaves (false);
- `privacy_notice_supplied` (satisfied);
- the three legal rows (needs review);
- `transport_encryption` (needs review);
- `no_personal_data_in_logs` (violated once a true instance is reported, else needs review);
- `access_control_on_endpoints` and `retention_mechanism` when their eligibility evidence is established.

A constant needs review fails on every row whose nonempty inventory gives unknown.

**Requirement on #165 (verified as spec-grounded).** The derivation needs each result's coverage items by natural key (`verification.md` §3.6) and the claims it cites (spec #111 story 58). Where the export lacks them, the check fails. #165 never falls back to a list of values.

## Fixture fixes

- **Synthetic EU scope and targeting: agree (verified).**
  - The notice names "Codú Limited" (`privacy/page.mdx:5`) and gives no establishment: a search for Ireland, Dublin, registered, located or establish finds only regional-rights text.
  - Region settings and EEA-rights wording establish neither fact.
  - Change: both values are marked SYNTHETIC in the file header, the comments and `scope.note`.
- **The schema already holds the omitted groups: agree (verified).**
  - `context.schema.json` lists `erasure_triggers`, `subject_identifiers`, `recipients`, `processing_activities`, `data_categories`, `transfers`, `erasure_processes`, `retention`, `exceptions` and `encryption_at_rest`.
  - The draft's `not_yet_expressible` section was wrong. It is removed, and each omission is stated as deliberate, with its reason, in the declarations header.
- **Notice path: agree (verified).**
  - The path is now relative to codu's corpus root (`$CORPUS/codu`, as `scripts/m2-exit-check.sh` names it).
  - AppIntel resolves a relative document path against the declarations file's folder (`crates/appintel/src/context.rs`, `ingest` and `supply`). So #165 writes a copy into its throwaway data folder with the path made absolute under `$CORPUS/codu`, and approves that copy's version hash.
  - A throwaway test, not committed, ran the real `context::ingest` on such a copy. It ingested `system`, `scope` and `documents` (version `359ad758…`), with the notice read as text and sha256 `1a0a3d62…`, the same from both corpus copies.
  - The test also checked that the unrewritten file fails ingest: its relative path does not resolve beside the fixture.
- **YAML that does not parse: agree, and it is worse than reported (verified).**
  - Ruby's Psych rejects the draft outright at line 44 (`:40` inside a flow sequence). Codex's parser truncated the Sentry name at line 47 instead.
  - The rewrite parses with Psych and with AppIntel's own YAML reader (`context::yaml_document`, same throwaway test: 19 checks, 17 endpoints, `Functional Software, Inc.` intact).
  - Comma- or colon-bearing values are quoted or written as block mappings.

## Open points for the owner

Each has a default in the fixture. Changing one changes only the entries that cite it.

- **O1. Empty inventories on requirement 9's rows.**
  - §3.6 says an empty base inventory is needs review unless the absence is verified. The spec says an undeclared trigger makes the technical rows unknown. Neither text settles which wins when both apply.
  - Default: #165 reports "owner decision needed" for that case, neither pass nor fail. Codu has a datastore in scanned code, so the case arises only if detection fails.
- **O2. A user-supplied `http:` URL as a transport instance.**
  - Default: not a violating instance (`app/api/fetch-metadata/route.ts:150-186`). The scheme is runtime input, and the request carries no personal data.
  - Assumption: the §4.2 row's "uses plaintext transport" means a path established to use it.
- **O3. Development-only logging.**
  - `server/db/index.ts:33` logs query parameters only when `NODE_ENV` is development.
  - Default: counted as a true instance, because the code path exists and only configuration gates it (assumption).
- **O4. Must any detection miss fail the exit?**
  - §3.8 scores recall apart, and the spec says "No numeric score", so the default is that misses are reported and do not fail.
  - Candidates for must-find, because M3's own stories target them:
    - `auth.ts:117` under story 49, although it logs a destructured local, not a schema field access;
    - AWS through the Bedrock and DynamoDB calls under story 25;
    - the postgres datastore.
- **O5. The `CRON_SECRET` bearer check as a guard.**
  - Default: the four cron endpoints are guarded in truth (`app/api/cron/daily-review/route.ts:54-58`, `promote-scheduled/route.ts:18-22`). Not recognising it is a detection miss (assumption).
- **O6. The tRPC endpoint.**
  - Some procedures use `protectedProcedure` (`server/api/trpc.ts:136`), and 15 routers also expose `publicProcedure`.
  - Default: the endpoint as a whole is not guarded. Establishing a guard on it is an evidence error (assumption).
- **O7. The `/og` endpoint.**
  - It renders name, bio and location query parameters into profile cards (`app/og/route.tsx:6`, `:78`).
  - Default: it handles personal data (assumption).
