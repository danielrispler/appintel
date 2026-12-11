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

## Round 2

Codex re-reviewed the corrected fixtures at `72305db` and rejected them pending correction. I checked each point against the spec and the source, verifying every locator it cites. Results follow.

### R2.1 Empty inventories

**Claim.**
- Three rows require needs review for an empty inventory while their `never` forbids it.
- Requirement 9's rows give no verdict for an empty inventory.

**Verdict: agree (verified).**
- The contradiction was real on `transfer_status_established`, `recipients_stated_in_notice` and `transfers_stated_in_notice`.
- The header defined `never` as "whatever it found", which made the empty case impossible.
- Requirement 9's rows carried "owner decision needed" (O1).
- For O1, spec #111 story 8 reads: "an empty base inventory treated as a broad absence (needs review unless verified) … so that the one definition in §3.6 holds". That supports Codex's split: the empty case is needs review, and undeclared inputs govern found items. Adopted, with the residual reading noted at O1.

**Change.**
- The header now defines `never` as values no case can produce. Values excluded only in some cases move into `expected`.
- Every inventory row has both an empty and a nonempty case. A script checked that no `expected` value appears in that row's `never`.
- Requirement 9's three rows are needs review when empty and unknown when nonempty.
- The `never: not applicable` reasons are reworded: no item can be established ineligible here, because no role is declared and no manual verification is approved.

### R2.2 Transport

**Claim.**
- The row covers every discovered external path, whatever its payload (`gdpr-pack.md:124`).
- The unconditional `never: violated` must go.
- The CodePen branch builds `http://` explicitly.

**Verdict: agree. One citation is wrong.**
- **Payload (verified).** The §4.2 row reads "Path: every discovered path to an external host … violated when a discovered path uses plaintext transport". It has no personal-data condition, so my round 1 payload rationale is withdrawn.
- **The media embed (verified).**
  - `components/markdocNodes/Media/Media.tsx:118-123` prefixes `http://` to an author's media src that has no scheme, applied at `:47`.
  - The CodePen branch matches `codepen.io` with an optional scheme (`:26-27`, `:58-59`) and renders the result as an iframe (`CodePen.tsx:12`, `:18-23`). YouTube URLs already in embed form (`Media.tsx:66-68`) and the fallback (`FallbackMedia.tsx:10`) do the same.
  - It is now a true instance. Assumption: a browser iframe load is a discovered path, and mixed-content blocking happens at runtime.
- **Codex's citation (verified).** The cited `fetch-metadata` lines (`route.ts:153`, `:168`, `:186`) are not part of the CodePen branch. That route is called from the post editor (`components/PostEditor/hooks/useLinkMetadata.ts:93`). Media renders post content in the browser. Codex itself accepts that fetch-metadata alone fixes neither host nor scheme.

**Change.**
- `never: violated` is removed.
- Violated is the derived value when the run establishes plaintext on a true instance. Establishing plaintext on the fetch-metadata path is an evidence error, and that path belongs in the needs review gap (O2, Codex's qualified form, which matches §3.8).

### R2.3 Logs, and the retention question

**Claim.**
- Expectations must derive from independently established claims, so that a result omitting a known path from its citations cannot pass needs review.
- The retention row needs its question when the value is needs review (`gdpr-pack.md:133`).

**Verdict: agree (verified).**
- §3.8 computes admissible output from "the evidence and standing the run established for each found item", not from what the result chooses to cite.
- The retention row's otherwise value reads "Needs review, with a question".

**Change.**
- Scoring step 3 now defines "established" as any claim in the run's export at supported or verified, whether or not the result cites it.
- A result that ignores an established claim is a value error. Only a fact never established is a detection miss.
- The logs and transport rules use that definition.
- The `question` field now names when it applies: unknown on every row, and needs review from a found item on `retention_mechanism`.

### R2.4 Inventory corrections

**Verdict: agree on all four (verified).**
- **sync-feeds.** It inserts posts carrying the feed item's author name, `sourceAuthor` (`server/lib/rssIngest.ts:171`, `:187`, `:240-248`). It now handles personal data. It is guarded, so its item value is unchanged.
- **Uploads.** `ctx.user.id` reaches the S3 key (`app/actions/getUploadUrl.ts:33-36`): `u/${userId}` and `uploads/${userId}/…` (`server/common/getPresignedUrl.ts:16`, `:23`). getUploadUrl now handles personal data, and the S3 bucket holds personal data. A found, eligible S3 item without lifecycle is needs review on `retention_mechanism`.
- **Google Sheets.** The submission rows are at `server/api/router/speaker.ts:79-85` and `volunteer.ts:69-75`. My round 1 locators pointed at the error logging.
- **Nightly job.** It also deletes each recently active user's `user_topic_affinity` rows and re-inserts fresh ones (`server/lib/topicAffinity.ts:96-98`, `:134-138`; `app/api/cron/daily-review/route.ts:391`, `:430`). The claim that it deletes only non-personal topic edges was wrong.

**Change.**
- The endpoints, the S3 datastore, the Sheets locators and the retention evidence are corrected.
- Whether a delete-and-reinsert counts as a retention mechanism is not settled by §4.2. It is new open point O8; the default is that it does not count. A run cannot establish the schedule from scanned code: it sits in `cdk/lib/cron-stack.ts:143-144`, which the lock excludes.

### R2.5 O1 to O7

- **O1:** adopted (R2.1).
- **O2:** adopted in Codex's qualified form (R2.2).
- **O3 to O7:** Codex agrees with the defaults. They are unchanged.

### Re-checks

- `codu-admissible.yaml` parses with Psych and with `context::yaml_document`.
- `codu-declarations.yaml` is unchanged and still ingests through `context::ingest` once rewritten: version `359ad758…`, notice `1a0a3d62…`. This was checked in a throwaway test that was not committed.
- `cargo test --workspace` passes.

## Round 3

Codex accepted the fixtures with four listed changes and agrees with O8's default. I checked each change against the spec and the source; all are verified.

- **"Established" uses final standing.** Spec #111, "Standing per basis": each claim "stores only its own support", and the evaluation pass "computes contradictions, final standing and confidence for the basis". Scoring step 3 now counts a claim only at its final standing on the result's basis.
- **Rendered links are not paths.** `markdoc/nodes/customLink.markdoc.ts:19-32` prefixes `http://` to a scheme-less href and renders an anchor. "Localhost only" now covers only literals that reach a request.
  - The anchor is listed as a non-instance, by default and as part of O2. Rendering a link sends no request, whereas the media iframe loads without a click (assumption).
- **S3 alone, eligibility unresolved.** `retention_mechanism` now has this case in `expected`: unknown, as the item rule derives.
- **`bio` comes from speaker submissions only.** `speaker.ts:80-88` sends a bio; `volunteer.ts:70-84` does not. The Sheets recipient entry now says so.

Re-checks: both YAMLs parse; `context::ingest` and `context::yaml_document` pass in a throwaway test, not committed; `cargo test --workspace` passes.

## Open points for the owner

Each has a default in the fixture. Changing one changes only the entries that cite it.

- **O1. Empty inventories on requirement 9's rows (settled in round 2).**
  - Adopted: an empty base inventory is needs review, and the undeclared trigger makes each found item unknown. Grounds: spec #111 story 8 and `verification.md` §3.6 call the empty-inventory rule "the one definition".
  - Residual: the spec's sentence "undeclared means requirement 9's technical rows are unknown with a question" names rows, not items. Reverse the default if you read it as overriding the absence rule. Codu has datastores and recipients in scanned code, so the case arises only if detection fails.
- **O2. Unresolved and constructed plaintext URLs (revised in round 2).**
  - Default: a path whose scheme and host code does not fix is part of the gap of a needs review result. An example is the fetch-metadata URL (`app/api/fetch-metadata/route.ts:150-186`). Establishing plaintext on such a path is an evidence error.
  - A path that code builds as `http://` to an external host is a true instance, so violated is the derived value once the run establishes it. The example is the media embed (`components/markdocNodes/Media/Media.tsx:118-123`).
  - The round 1 payload rationale is withdrawn: the row covers every discovered external path.
  - Assumption: a browser iframe load counts as a discovered path to an external host.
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
- **O8. A scheduled delete-and-reinsert as a retention mechanism (new in round 2).**
  - The nightly daily-review job deletes each recently active user's `user_topic_affinity` rows and re-inserts fresh scores (`server/lib/topicAffinity.ts:96-98`, `:134-138`; called at `app/api/cron/daily-review/route.ts:391`, `:430`). It is scheduled from `cdk/lib/cron-stack.ts:143-144`, which the lock excludes.
  - Default: this is not postgres's retention mechanism. It replaces the subject's current rows and sets no limit on how long personal data is kept (assumption: §4.2's "a scheduled deletion operation on it" means one that limits retention).
  - A run cannot establish the schedule from scanned code, so the point matters only if a run claims it.
