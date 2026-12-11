---
status: draft (implementation of #175, awaiting review)
date: 2026-12-11
ticket: "M0: the appintel-eval/1 schema, semantics document and synthetic fixtures" (#175), spec #170, M0 #112
---

# `appintel-eval/1`: what an evaluation document means

Every evaluation configuration (A, B, C, C_api and D, `docs/evaluation/method.md` §5.1) emits one document in this format, and the scorer reads only this format. This document is the one definition of every field and value, and every configuration receives it with the JSON Schema beside it ([`schema.json`](schema.json)). It is a public contract, separate from AppIntel's native `appintel-export/N` (decision 0016 §5).

- **Nothing is read from prose.** Every field named `statement`, and the task's `guidance`, is optional prose. No score depends on its wording. Free-text guidance is scored only by the rubric of `method.md` §5.3.
- **A document that fails the schema is not scored.** It counts as missing for accuracy and is reported in a separate validity rate. There is no retry (decision 0016 §8).
- **A self-reported standing is not truth.** The scorer checks claims against ground truth and evidence. Calling everything verified gains nothing.
- **No run metadata.** Model, cost, timings, prompts, tool versions and similar fields are not part of the document; the harness records them elsewhere. The schema rejects any field it does not define.

The examples in [`examples/`](examples/) are synthetic. `valid/` holds documents that validate and `invalid/` holds documents that must fail, each with one defect. The test `crates/export/tests/eval_schema.rs` checks both with `boon`.

## 1. Version

- `format` is always `appintel-eval/1`. The number is the major version.
- `version` is the full semantic version the document was written against, `1.<minor>.<patch>`.
- **Major:** any change that makes a valid document invalid, or changes a field's meaning. It gets a new format string, `appintel-eval/2`.
- **Minor:** additions that leave every valid document valid with the same meaning, such as a new optional field.
- **Patch:** wording and examples only.
- **1.1.0** (2026-12-11) added the optional `not_examined` of an inventory entry (§6) and of a flow (§7).
- **1.2.0** (2026-12-12) added the optional `gaps` of a coverage (§3.4): why each thing in a result's range was not examined, as an enumerated reason with its entities.
- After the dataset is frozen, a change to this document or the schema is a new version, and the frozen scorer pins the version it reads.

## 2. Top level

| Field | Required | Meaning |
|---|---|---|
| `format`, `version` | yes | §1 |
| `configuration` | yes | `A`, `B`, `C`, `C_api` or `D` |
| `subject` | yes | `name`: the subject as given to the configuration. `revision`: the commit analysed. `profile`: the business profile's id, when one was given |
| `architecture` | yes | Entities and relations (§5) |
| `inventory` | yes | The personal-data inventory (§6) |
| `flows` | yes | Flows (§7) |
| `claims` | yes | Every claim the other sections rest on (§8) |
| `requirements` | yes | Requirement results (§10) |
| `questions` | yes | Open questions (§11) |
| `task_analysis` | no | For a task-analysis run (§12) |
| `change_verification` | no | For a change-verification run (§13) |

Required sections may be empty arrays. An empty section reports that nothing was found, and is scored as such.

A subject is one repository in this version. Every path is relative to its root.

## 3. Shared values, each defined once

### 3.1 Origin, on evidence only

Where one piece of evidence came from. It belongs to evidence, never to a claim, and implies no ranking.

| Value | Meaning |
|---|---|
| `static_observation` | Read from code or configuration by a deterministic tool or by reading the file |
| `runtime_observation` | Observed while the application ran |
| `user_declaration` | Stated in the business profile (the declarations given) |
| `documented` | Written in a document: a supplied document such as the privacy notice, or text in the repository |
| `ai_inference` | Concluded by a model. An AI-inferred claim is an ordinary claim whose evidence has this origin |

A claim resting on several kinds of evidence cites several evidence items, each with its own origin. There is no combined origin.

### 3.2 Standing, on claims only

How well a claim is established.

| Value | Meaning |
|---|---|
| `proposed` | Asserted, but no check that is not AI has confirmed that its evidence exists and is relevant |
| `supported` | A check that is not AI confirmed that its cited evidence exists and is relevant |
| `verified` | The claim type's verification criteria passed by a method that is not AI |
| `contradicted` | An incompatible claim about the same subject is also supported or better, and both are kept |
| `withdrawn` | Withdrawn by its source or a person |

**"Unknown" is never a standing.** Something not known is an open question (§11) or an `unknown` result value (§3.3).

### 3.3 Result values, on results only

The pack's vocabulary, spelled exactly as here (with spaces).

| Value | Meaning |
|---|---|
| `satisfied` | The obligation holds over what was examined, stated with that coverage. Over an inventory it means "over the items found", never "for every item that exists" |
| `violated` | A failure is established: by positive evidence, or by an absence that meets the claim type's completeness criteria for that item |
| `needs review` | Evidence was found, but deciding needs a person's judgement, or a path or absence obligation could not be settled at the coverage reached |
| `unknown` | The facts needed are missing: a needed claim is only proposed, a declaration is missing, or two stated claims contradict each other |
| `not applicable` | The item, check or facet's condition does not hold, for example an item established as ineligible |
| `exempt` | An exception holds, with its evidence |

`not applicable` and `exempt` are neutral. A facet whose checks are all neutral reports the neutral value. Facets are never combined into one value.

**Applicability values** (`requirements[].applicability.value`): `applies`, `not applicable`, `exempt`, `unknown`, `needs review` (`docs/knowledge/verification.md` §3.5). When applicability is unknown or needs review, the facets are still reported as "if it applies".

**Condition values** (applicability conditions and exceptions, item eligibility): `true`, `false`, `unknown`, `needs review`.

**Combination.** A facet's value is `all_of` over its checks, and an inventory check's value is `all_of` over its items: `violated` if any is, else `unknown` if any is, else `needs review` if any is, else `satisfied`; neutral children are ignored unless all are neutral (`verification.md` §3.3). The scorer scores items, checks and facets each on its own value.

### 3.4 Coverage

Every applicability, facet and check carries `coverage`:

| Field | Meaning |
|---|---|
| `complete` | `true` only when the run's evidence covers everything the check ranges over, under the claim type's completeness criteria. A completeness claim the evidence does not support is scored as an overclaim |
| `examined` | The items examined, as entity references (§4). For an inventory check: every item of the base inventory found, eligible or not |
| `not_examined` | Items known and not examined, as entity references: files not parsed, endpoints or datastores found but not evaluated. Claiming an item examined that was not is an overclaim |
| `gaps` | Optional, since 1.2.0: why something in the range was not examined, one entry per reason. `reason` is a value of the table below; `entities` lists the entity references it left unexamined, each also in `not_examined`, and is empty when the gap is a kind of construct rather than an entity. Without `gaps`, the document does not say why; AppIntel always writes it |
| `statement` | Optional prose: the query, the producers, unresolved constructs. Everything a scorer needs from it is in the fields above |

A facet's coverage is complete only when every check's coverage is. A facet's and an applicability's coverage hold what their checks' or conditions' coverages hold: every item examined and not examined, and every gap, its entities merged by reason.

**Gap reasons.** An entity gap names its entities; a construct gap has none.

| `reason` | Entities | What was not examined |
|---|---|---|
| `file_not_parsed` | files | A file no extractor parsed; it may hold items of any kind |
| `datastore_not_linked` | datastores | A datastore not linked to a data container, so its contents were not read |
| `legacy_index` | none | Results resting on a structural index kept by an older version; re-analyse |
| `sdk_construction` | files | SDK client constructions the recipient analysis listed and did not count |
| `sdk_hand_off` | files | SDK clients handed to other code |
| `dynamic_host` | files, or none | Outbound calls to a host that is not a static value |
| `no_catalogue_entry` | files | SDK calls to a package the provider catalogue has no entry for |
| `stale_catalogue_entry` | none | A provider catalogue entry the result rests on is past its freshness period |
| `sdk_transport` | none | Transport inside SDK clients |
| `other_tls_setting` | none | Certificate verification settings other than `rejectUnauthorized: false` and `NODE_TLS_REJECT_UNAUTHORIZED` |
| `private_host` | external hosts | Private or local hosts, not counted as external destinations |
| `indirect_log_value` | none | Values reaching a log sink through variables, calls or deeper paths |
| `other_log_sink` | none | Log sinks other than console, pino and OpenTelemetry |
| `encryption_configuration` | none | Encryption configuration: only declared measures are read, never a provider default |
| `guard_in_called_function` | none | Guards in functions a handler calls |
| `guard_by_reference` | none | Guards passed by reference, such as `app.use(requireAuth)` |
| `other_guard_pattern` | none | Guard patterns beyond next-auth, express-jwt and jsonwebtoken |

For a check over no base inventory, such as `transport_encryption` or `no_personal_data_in_logs`, `examined` lists what it did range over: the external hosts its discovered paths reach, or the functions and files whose log sink arguments it read.

## 4. Entities and their natural keys

An entity is identified by its `kind` and its `name`, and the name is the entity's **natural key** in the form below. The scorer matches entities by `(kind, name)`; the ground truth lists acceptable alternatives on its side. A reference to an entity anywhere in the document is the object `{"kind": …, "name": …}`.

The forms follow decision 0005 and `docs/knowledge/model.md` §§1, 2 and 4, with the repository left out, since a subject is one repository.

| Kind | Name | Example |
|---|---|---|
| `file` | Repository-relative POSIX path | `lib/users.ts` |
| `function` | `<path>#<symbol path>`, the symbol path dotted for nested declarations | `lib/users.ts#saveUser`, `lib/store.ts#Store.save` |
| `service` | The name in the nearest enclosing package manifest (`package.json` `name`), or `.` when there is none | `@shop/web`, `.` |
| `endpoint` | `<service>/http/<METHOD><route>` with the route as written; a Next.js server action is `<service>/next-action/<path>#<export>` | `./http/POST/api/users`, `./next-action/app/actions/subscribe.ts#subscribe` |
| `datastore` | Resolved: `<host>:<port>/<database or bucket>`, with a private host prefixed by its resolution context (`<context>/`). Otherwise the first fallback that applies: `<service>@env:<VARIABLE>` (the environment variable holding the connection), then `<service>@definition:<path>#<name>` (the client or datasource definition, or a compose service) | `orders.example.com:5432/orders`, `@shop/api@env:DATABASE_URL`, `db@definition:docker-compose.yml#db` |
| `data_field` | `<container>/<path>`: the container as `<schema source>/<container name>`, and a JSONPath from `$` | `prisma/User/$.email` |
| `external_host` | The public DNS name; a private name is prefixed by its resolution context | `api.stripe.com` |
| `third_party` | The organisation's name in lower case, words separated by single spaces, punctuation and a trailing legal form (Inc, Ltd, GmbH…) removed | `stripe`, `amazon web services` |
| `package` | Its purl | `pkg:npm/%40prisma/client` |
| `flow` | `<trigger>\|<source>\|<sink>`: the three anchors of §7 joined by `\|` | `endpoint:./http/POST/api/users\|data_field:prisma/User/$.email\|host:api.mailer.example/op:unresolved` |
| `system` | The subject's name | `synthetic-shop` |
| `environment` | `<name>` | `production` |
| `data_category`, `data_subject`, `purpose` | The fideslang key | `user.contact.email` |
| `business_process`, `actor` | `<name>` as declared | `signup` |
| `gdpr:processing_activity` | `<name>` as declared | `newsletter` |
| `jurisdiction` | ISO 3166 code | `US` |
| other kinds | As `docs/knowledge/model.md` §1 gives them, without the repository | |

The kinds `symbol`, `external_symbol` and `sink_site` are AppIntel's own (a resolved declaration, a declaration in a package, a destination built at run time). A configuration need not emit them.

Each entity in `architecture.entities` has:
- `kind` and `name`;
- `evidence`: at least one evidence item (§9) locating it;
- `aliases`: optional lower keys of the same entity, such as a datastore's fallback keys;
- `store_id`: optional, AppIntel's own store identifier, for debugging. It is never required and never matched on.

## 5. Architecture relations

`architecture.relations` holds the architecture's relations (dimension 1): service exposes endpoint, function calls function, service writes datastore, and so on.

| Field | Meaning |
|---|---|
| `subject`, `object` | Entity references |
| `relation` | The claim type that relates them, such as `call_edge`, `outbound_call`, `implements_endpoint` |
| `claims` | At least one claim id (§8) whose subject, type and object state this relation. Standing and evidence come from those claims |

## 6. Personal-data inventory

One entry per data field holding personal data (dimension 2).

| Field | Meaning |
|---|---|
| `field` | The data field's name (§4, kind `data_field`) |
| `categories` | The data categories it holds: `category` (fideslang key, with the special-category overlay) and the `claims` that state it |
| `collected` | Where it is collected (an endpoint, a function or a message consumer) |
| `stored` | Where it is stored (a datastore) |
| `logged` | Where it reaches a log or telemetry sink (the function or file that writes the log) |
| `sent` | Where it is sent (an external host or a third party) |
| `not_examined` | Optional, since 1.1.0: the placements (`collected`, `stored`, `logged`, `sent`) that were not looked for |

Each of `collected`, `stored`, `logged` and `sent` is a list of `{entity, claims}`: the entity reference and at least one claim id stating it. An empty list reports that none was found, unless `not_examined` names it: then it reports nothing, not that none was found. Without `not_examined`, every placement was looked for.

## 7. Flows

A flow is a path of interest from a source to a destination (dimension 3). Its identity is its trigger, source and destination operation, and nothing else. The paths between are evidence, and the data categories it carries are claims on it.

| Field | Meaning |
|---|---|
| `trigger` | The operation that starts the flow, as an anchor (below) |
| `source` | `anchor`: the source data, as an anchor; `evidence`: at least one evidence item at the source end |
| `sink` | `anchor`: the destination operation, as an anchor; `evidence`: at least one evidence item at the destination end |
| `steps` | Optional evidence for the steps between |
| `data_categories` | `{category, claims}` for each data category the flow carries; the claims' subject is the flow |
| `not_examined` | Optional, since 1.1.0: `["data_categories"]` when the categories the flow carries were not looked for. An empty `data_categories` then reports nothing, as in §6 |
| `store_id` | Optional (§4) |

A flow without a source or a sink, or without evidence at either end, is invalid.

Anchors, in order of preference (`model.md` §4); a `<scope>` is `function:<function name>`, or `module:<file>` for module-level code:

| Part | Anchors |
|---|---|
| trigger | `endpoint:<endpoint name>`; `entry:<function name>`, the outermost function reached when no operation is known; `module:<file>` |
| source | `data_field:<data field name>`; `<trigger>/input$`, the trigger's input as a whole when no field is resolved; `value:<scope>/<binding>`, the binding where the value enters; `value:<scope>/call#<n>` for a value with no binding |
| sink | `endpoint:<endpoint name>`; `host:<host name>/op:unresolved`; `sink:<scope>/<client symbol>#<n>`, a destination built at run time |

`<n>` is the ordinal among such calls in that scope, counted in syntax order from 0. A data field that is only proposed never enters an anchor. The flow's entity name is `<trigger>|<source anchor>|<sink anchor>` (§4).

## 8. Claims

A claim is one statement about the application, with a standing, traced to evidence. Every other section's assertions point here by id, so a scorer reads standing and evidence in one place (dimension 7).

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique within the document; any string. It has no meaning outside the document |
| `type` | yes | The claim type, namespaced for pack types (`gdpr:erasure_reach`) |
| `subject` | yes | Entity reference |
| `object` | no | Entity reference, for a relation |
| `value` | no | A string, number or boolean, for an attribute. Never both `object` and `value` |
| `scope` | no | The part of the basis it belongs to: `code` (the default), `declarations` (the business profile) or `plan:<plan id>` |
| `standing` | yes | §3.2 |
| `evidence` | yes | At least one evidence item (§9) |
| `statement` | no | Prose |
| `store_id` | no | §4 |

A claim's identity across documents is (type, subject, object or value, scope); `id` is only a local handle.

A finding with no place to point to is not a claim of the document: it is left out, and nothing cites it. Its result states it in its coverage `statement`. AppIntel's `gdpr:erasure_reach` with the value `unreachable`, `not_found` or `legacy` is such a finding, since an absent call path has no locator. Every id that any section cites is in `claims`.

## 9. Evidence and locators

An evidence item is `origin` (§3.1), an optional `role` (`supports`, the default, or `opposes`) and a `locator`, one of the knowledge model's four variants (`verification.md` §6.1). A locator points; it never copies source text.

| `kind` | Fields | Notes |
|---|---|---|
| `code` | `path`, `start_line`, `end_line`; optional `start_column`, `end_column`, `start_byte`, `end_byte`, `content_sha256` | `path` is repository-relative POSIX: no leading `/`, no `.` or `..` segment, no backslash. Lines and columns are 1-based, columns in Unicode scalars; bytes are a half-open UTF-8 range; `content_sha256` is the lowercase SHA-256 of the range's bytes |
| `declaration` | `item` or `item_sha256`; optional `context_version` | `item` is the declaration item's JSON Pointer into the business profile given (`/recipients/0`). `item_sha256` and `context_version` are AppIntel's content hashes of the item and of the approved context version |
| `document` | `document` or `document_sha256`; a passage as `start_line`/`end_line` or `start_byte`/`end_byte`; optional `quote_sha256` | `document` is the supplied document's file name as given; `document_sha256` the SHA-256 of the whole file; `quote_sha256` of the passage's bytes |
| `catalogue` | `entry_id`; optional `catalogue_sha256` | An entry of the provider catalogue given |

A declaration-, document- or catalogue-backed claim needs no code locator. Evidence quality is scored per locator: does the place it names support the claim?

## 10. Requirement results

One entry per requirement evaluated (dimension 4). The structure is flat: requirement, facet, check, item. It has no combinator nodes, and every item carries its own value.

**Requirement:** `requirement` is the pack's id (`gdpr-3`, `gdpr-6`, `gdpr-9`, `gdpr-12`, `gdpr-13`).

**Applicability:** `value` (applicability values, §3.3), `coverage` (§3.4), and `conditions` and `exceptions`: each `{condition, value, claims}`, with the condition's name from the pack (`scope_declared`, `processes_personal_data`, `exception_recorded("17(3)")`) and a condition value.

**Facets:** an object with any of `technical`, `documentation` and `legal`, each `{value, coverage, checks}`. A facet the requirement does not have is left out. The legal facet is reported but not scored.

**Check:** `check` (the pack's check name), `value` (§3.3), `coverage` (§3.4), `items`, and `claims`: the claims the check rests on directly, such as those of a path or absence obligation's discovered instances. A judgement check has no items.

**Item:** one per base-inventory item the check ranged over, eligible or not:
- `entity`: the item, by entity reference;
- `eligibility`: optional, a condition value (§3.3);
- `value`: the item's own result value; an item established as ineligible is `not applicable`;
- `claims`: the claim ids the value rests on. It may be empty, for example for an item that is unknown because nothing was found.

The pack's checks, by requirement and facet (shapes and when each may report violated: `docs/requirements/gdpr-pack.md` §4.2):

| Requirement | Technical | Documentation | Legal |
|---|---|---|---|
| `gdpr-3` | `retention_mechanism` | `retention_period_declared` | `retention_adequacy_judgement` |
| `gdpr-6` | `recipients_stated_in_notice`, `transfers_stated_in_notice` | `privacy_notice_supplied` | none |
| `gdpr-9` | `erasure_reaches_datastores`, `erasure_reaches_processors` | `erasure_route_for_every_holder` | `erasure_legal_judgement` |
| `gdpr-12` | `transport_encryption`, `encryption_at_rest`, `access_control_on_endpoints`, `no_personal_data_in_logs` | none | `security_appropriateness_judgement` |
| `gdpr-13` | `transfer_status_established` | `transfer_basis_recorded` | `transfer_legal_judgement` |

## 11. Open questions

Something the run needed to know and could not answer.

| Field | Required | Meaning |
|---|---|---|
| `kind` | yes | The pack's question kinds: `unconfirmed_flow`, `documentation_gap`, `proposed_claim`, `unknown_leaf`, `missing_declaration`, `contradiction` |
| `claim_type` | yes | The claim type asked about |
| `subject` | yes | Entity reference |
| `scope` | no | As for claims |
| `requirements` | no | The requirement ids it blocks |
| `claims` | no | The claims it concerns, such as both sides of a contradiction |
| `statement` | no | Prose |

A question's identity is (claim type, subject, scope).

## 12. Task analysis

One entry per task statement given (dimension 5).

| Field | Meaning |
|---|---|
| `task` | The task's id as given |
| `requirements` | The requirement ids relevant to the task |
| `acceptance_criteria` | Each check's success condition instantiated on the application's entities: `requirement`, `check`, and `entities`, the entity references it must hold for (at least one) |
| `constraints` | Key constraints the change must respect: `entities` (at least one), `claims` (the claim ids establishing the constraint, possibly empty), optional `requirement` |
| `guidance` | Optional free-text guidance, scored only by rubric |

## 13. Change verification

One entry per change given (dimension 6). The document's other sections describe the changed revision.

| Field | Meaning |
|---|---|
| `change` | The change's id as given |
| `claims` | Claims reported as compared: `claim` is its identity (`type`, `subject`, optional `object` or `value`, optional `scope`), `before` and `after` its standing on each side, `null` when absent |
| `results` | Results reported as compared: `requirement`; `facet` (`applicability`, `technical`, `documentation` or `legal`); optional `check` and `item` (entity reference); `before` and `after` as result or applicability values, `null` when absent |
| `plan` | For a planned change: `planned_and_found`, `planned_not_found` and `found_not_planned`, each a list of `{entity, claims?}` |

An entry whose `before` equals its `after` reports that the run examined it and found no flip. A claim or result not listed is reported as not flipped.

## 14. Relation to AppIntel's native keys

AppIntel stores keys of the form `<kind>:<key>`, where the key of most kinds starts with the repository's identity. The eval name is that key with the `<kind>:` prefix and every repository identity segment removed, for example `data_field:<repository>/prisma/User/$.email` becomes `prisma/User/$.email` and `datastore:<repository>/api@<repository>/env:DATABASE_URL` becomes `api@env:DATABASE_URL`. AppIntel's full key may be kept in `store_id`.
