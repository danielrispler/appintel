---
status: accepted
date: 2026-12-09
ticket: "Knowledge model: entities, relations, identity and versioning" (#19)
decision: 0005
---

# The Application Knowledge Model

The model is a general-purpose description of an application: its architecture, business processes, data and behaviour, with claims traced to evidence. GDPR is its first consumer and does not dictate its structure. Regulatory concepts live in their packs, and the core holds general data-governance concepts.

It builds on:
- decision 0001: storage, unit versions and manifests;
- decision 0002: claims, origin, standing;
- decision 0003: structural index and engines;
- decision 0004: investigations;
- the accepted architecture, `docs/architecture/overview.md`.

Everything here was settled with the user in rounds 1 to 3 of #19. The short form is decision 0005. **[Agreed]** marks the points settled in rounds 1 and 2.

## 1. Entity kinds

A kind is a row type: entities are generic (kind, key, attributes), so reserving a kind costs almost nothing. The cost is in the extractor that produces it. **Reserve generously; build producers only for what the PoC needs.** [Agreed]

| Layer | Kind | Natural key (section 2) | PoC producer |
|---|---|---|---|
| Architecture | system | `system:<name>` (declared, or the repository set) | declaration, investigation |
| | repository | host and path of the remote, or the local root | repository reader |
| | service | `service:<system>/<name>` | artifact parsers |
| | API, endpoint (operation) | service + protocol + method + route, or RPC service + method | extractor, proto and OpenAPI parsers |
| | datastore, with a type: relational, document, key-value, object store, file volume, search index | resolution context + host + port + database or bucket | artifact parsers, schema parser |
| | message topic | broker context + topic name | artifact parsers, extractor |
| | external host | public DNS name (global) | extractor, artifact parsers, runtime |
| | infrastructure resource | provider + resource type + name within its context | what artifact parsers find |
| | environment | `environment:<system>/<name>` | declaration, artifact parsers |
| | deployed instance | logical entity + environment | artifact parsers, runtime |
| | package | purl | lockfile and manifest parsers |
| Code (only when a claim cites it) | file | repository + path | extractor |
| | function, type | repository + path + symbol path | extractor |
| Data | data field | container key + path, for example `$.customer.address.zip`. The container is a table, an API request or response schema, a message, a telemetry attribute set or a log record | schema parser, extractor; inferred fields from untyped code enter only as proposed |
| | data category, data subject, purpose | fideslang key, mapped to DPV, plus our special-category overlay | classifier, investigation, declaration |
| Business | business process, actor | `process:<system>/<name>` | declaration, investigation |
| | third party (processor or recipient) | normalised organisation name, linked to its hosts and packages | catalogue, declaration, investigation |
| | jurisdiction | ISO code | declaration |
| Flow | flow | section 4 | candidate generator, investigation |

Further decisions on kinds:
- "Storage resource" is not a separate kind; it is a datastore with a type. Infrastructure resource covers what is not storage. [Agreed]
- Data field replaces "column". [Agreed]
- Pack-owned kinds are namespaced, for example `gdpr:processing_activity`. [Agreed]
- **fideslang licence choice** (added 2026-12-10, decision 0014, #85). fideslang's licence statements conflict: its `LICENSE` file and GitHub's licence detection say CC BY 4.0, while `pyproject.toml` says `Apache-2.0` (`docs/research/open-source/personal-data-taxonomies-and-detectors.md` §7; re-checked through the GitHub API on 2026-12-10). The platform behind it, ethyca/fides, is archived. Both licences permit commercial use with attribution. **AppIntel complies with the stricter one, CC BY 4.0:**
  - the vendored taxonomy data carries attribution to Ethyca and fideslang, a link to the licence, and a note of any changes we make;
  - the version is pinned at fideslang 3.1.4, commit `7c27b5a5cfc8a46a299506fdf116383432813518`, and the data files are vendored, not fetched.

  Asking the maintainers to reconcile the two files remains optional; this choice holds under either licence.

## 2. Identity

**Within a snapshot, identity is a deterministic natural key** (table above). It needs no stored assignment state, so analysing the same input from scratch gives the same keys. [Agreed]

Scoping rules: [Agreed]
- **Public DNS names are global.** `api.stripe.com` is one host for everyone.
- **Private names are scoped to the context that resolves them.** `db`, `postgres` and `localhost` belong to a compose project, cluster namespace or environment.
- **Services and processes are namespaced** by system.
- **A logical entity is separate from its deployed instance** in each environment.

**Across snapshots, continuity is an explicit link** produced by change verification. [Agreed]

| Link | Meaning | PoC |
|---|---|---|
| continues as | one entity becomes one entity: a rename or move | Built. Files by Git rename detection; services by the same build context, image or port |
| split into | one becomes several | Representable, not produced in the PoC |
| merged into | several become one | Representable, not produced in the PoC |

A link carries a standing like any claim. User declarations and confirmations attached to the old entity carry forward over a link at supported or better. Over a link that is only proposed, they need re-confirmation.

**Matching across sources inside one snapshot** works in two steps: [Agreed]
- deterministic alias rules first, for example a compose service key and the same `OTEL_SERVICE_NAME`;
- otherwise a "same as" claim, proposed with evidence.

Entities are never merged destructively, so a wrong match can be withdrawn.

## 3. Claim types and extensibility

Every relation or attribute is a claim of a **claim type**. A claim type is a declarative definition: [Agreed]
- its name, in a namespace;
- its subject kinds;
- its object kind or value type;
- whether several values may hold at once;
- its invalidation dependencies;
- a verification criterion referenced by name.

| | PoC | Later |
|---|---|---|
| Where definitions come from | Core and GDPR definitions compiled in, about 30 core types, added through code review | Packs supply definitions as data, decided when a second pack exists |
| Where logic lives | Verification criteria, extractors and pack logic are Rust code | Pack logic in an embedded language such as Rego or WebAssembly |
| Storage | Already generic: the predicate is a value, not a table | Unchanged |

Not built now: dynamic loading of packs, schema migrations, or pack logic in an embedded language.

Core examples: service exposes endpoint; service calls endpoint; service reads or writes datastore; data field holds data category; data field maps to data field; function calls function; flow serves purpose; service deployed as instance in environment; process uses endpoint; package belongs to third party.

GDPR examples, in the pack's namespace: lawful basis of a processing activity; controller or processor role; transfer mechanism; retention period. A **processing activity** (process, purpose, categories, recipients, retention) is a GDPR concept built over core flows and processes.

## 4. Hops and flows

**Hops** are binary claims the graph projection traverses: function calls function, service writes datastore, field maps to field. They are cheap and deterministic. [Agreed]

**Flows** are entities, created only for candidate or confirmed paths of interest, never for every path. [Agreed] A flow carries:
- its trigger, source, destination and data;
- its ordered steps, each pointing at the hop claims that are its evidence;
- its transformations: hashed, encrypted, pseudonymised, aggregated or truncated;
- its conditions: feature flag, configuration, consent check or environment;
- its security properties;
- its purposes.

**Flow identity (round 3):** (trigger, source, destination operation, data).

| Part | What it is | Example |
|---|---|---|
| trigger | The operation that starts the flow: an endpoint, scheduled job, message consumer or event handler | `POST /login`; the nightly campaign job |
| source | The data field, or the data category when there is no field | the user's email field |
| destination operation | The destination at operation level, not only host level | the provider's transactional-send API versus its contacts-sync API |
| data | The data categories carried | contact data |

- **The path is evidence, not identity.** A refactoring of the functions between trigger and destination keeps the flow and replaces its step evidence.
- **Purposes, conditions and security properties are claims on a flow, not part of its key.**
  - Purpose is usually declared or proposed, so it is learned late and may change. A key that depended on it would change identity whenever the purpose was learned.
  - Where one code path serves several purposes (a shared `sendEmail` with a template parameter), the flow has several "serves purpose" claims, each with its own conditions.
  - The GDPR pack then groups flows by purpose into processing activities.
- **Differences between paths are kept.** Several paths can share one flow identity. Each property claim on the flow (a transformation, a condition, a security property) cites the step evidence it holds on.
  - A property that holds on some paths and not on others is recorded as holding on those paths only. It is never summarised as holding for the flow.
  - Evaluation uses the weakest **discovered** path. Discovered paths are not all possible paths: "every discovered path is encrypted" is stated with its coverage, never as "the flow is encrypted", unless coverage is complete (`docs/knowledge/verification.md`, section 2).
  - A path difference becomes a separate flow only when it changes the trigger, the destination operation or the data.
- **An unknown trigger** is the value `unknown`. When the trigger is learned and one flow becomes several, they are joined by a "split into" link, not by rewriting history.

## 5. The structural index

The structural index is the extractor's full output per unit version: every definition, import and call. [Agreed]
- It is not claims: it has no standing and is not shown as knowledge.
- Candidate generation and the tools query it, including task analysis for code that is not relevant to GDPR today.
- It is kept as long as a manifest references its unit version.
- Its format is versioned with the extractor.

Joern's graph stays in Joern (decision 0003).

## 6. Versioning, snapshots and the basis

- **Content and analysis are separate identities.** [Agreed]
  - A unit version is (unit, content hash).
  - An analysis of it is (unit version, analyser fingerprint). The analyser fingerprint covers the extractor, its rules and its configuration, per component and per language.
  - An extractor upgrade re-analyses only what that extractor covers.
- **Rules, packs and prompts are versioned too.** [Agreed]
  - Verification results are keyed by verification-rule version.
  - Requirement results are keyed by pack version.
  - Investigations are keyed by prompt and model (decision 0004).
- **Snapshot.** Per repository, either a commit or a **working state**: a base commit plus an overlay of changed file contents. [Agreed]
  - An uncommitted file is simply a new unit version.
  - A working state's manifest is the base manifest plus the overlay.
  - Working states are ephemeral and expire.
  - Change verification on a working tree is part of the PoC (decision 0013).
- **The basis of an evaluation** has three independent parts: [Agreed]
  - the code state (one snapshot per repository);
  - the business-context version;
  - the set of runtime observations.
- **A plan is an optional fourth part of the basis**, for task analysis. Plan-scoped claims describe entities and flows that do not exist yet, and are never mixed into observed knowledge (decision 0007; `docs/requirements/gdpr-pack.md`, section 7).
- **Origin is not scope.** [Agreed] A business declaration is scoped to the application (optionally an environment or jurisdiction) and to its context version. It never becomes a repository-scoped observation. Runtime claims carry their observation window and coverage.

## 7. Executions and the validity of accumulated knowledge (round 3)

- **Input fingerprint and execution are separate.** [Agreed]
  - The input fingerprint (objective, prompt, model and read set, decision 0004) is the cache and invalidation key.
  - Each execution has its own identity, keeps its own trace, and is the source of the claims it proposed.
- **Omission never removes knowledge.** Claims accumulate across executions. A claim is removed or downgraded only by:
  - an explicit dependency change whose re-check fails;
  - a contradiction;
  - a withdrawal;
  - a failed verification.

  A later execution that does not rediscover a claim changes nothing about it.
- **No "active execution" pointer.**
  - Under a fingerprint, the knowledge is the union of claims from its executions, deduplicated by claim key, with the evidence of each execution attached.
  - The cache rule is simply "this fingerprint has at least one completed execution".
- **When inputs change, claims are re-checked, not discarded.**
  - A claim from an old fingerprint whose inputs changed is re-checked deterministically on the new basis. The re-check tests **relevance, not only existence**: the same check that first moved the claim to supported is run again on the new basis.
    - A structural claim is re-extracted at the cited location and must yield the same claim key. Text merely still present at that line is not enough.
    - A flow's Joern template is re-run and must still connect the same trigger, source and destination operation.
    - A claim whose relevance check needed the model cannot be re-checked deterministically. It drops to proposed and returns to its objective's coverage.
  - If the re-check passes, the claim carries forward with its standing.
  - If no, its standing drops and the item returns to its objective's coverage.
  - Only claims the re-check cannot settle need a new investigation.
  - The re-check is cheap, and it is also what change verification needs.
- **Rediscovery is an instability signal, never evidence.**
  - Executions of the same model on the same inputs are not independent sources (decision 0002, rule 6), so rediscovery never raises confidence.
  - A claim still only proposed (no non-AI check passed) that later executions do not rediscover is flagged, for example "proposed in 1 of 3 executions". It is kept, but it does not count toward "understood".
  - Published results show run-to-run instability concentrated in exactly these claims (Snyk: 80 of 161 unmatched findings appeared in 1 of 5 runs).
- **Consistency experiments run in an isolated space.** Their executions are stored for measurement and never add claims to the model.

## 8. Inspection and views

- **Canonical JSON export,** with stable ordering. [Agreed]
- **CLI queries:**
  - an entity with its claims and evidence;
  - the paths between two entities;
  - a flow with its steps;
  - the difference between two bases.
- **Views** (architecture, data flow, lifecycle) are produced from a format-independent view model of nodes, edges, groups and layers. The PoC renders Mermaid; an Excalidraw renderer can be added later without changing the model. [Agreed]

## 9. Design now, build in the PoC, later

| Item | Design now | PoC | Later |
|---|---|---|---|
| Kinds in section 1 | yes | producers for the chosen languages and artifacts | cloud and infrastructure APIs |
| Declarative, namespaced claim types | yes | compiled in | packs as data, embedded logic |
| Hops and flow entities | yes | yes | |
| Natural keys, scoping, logical versus deployed | yes | yes | |
| Continuity links | one-to-one and one-to-many | one-to-one: files, services | splits, merges, symbols |
| Content versus analysis identity | yes | yes | |
| Working-state snapshots | yes | prioritised candidate | |
| Basis = code state + context version + observations | yes | yes | |
| Executions, accumulation, re-check on change | yes | yes | |
| View model | yes | Mermaid | Excalidraw, interactive |

## 10. Decided elsewhere

- **The verification criteria per claim type and the confidence scale:** decision 0006, `docs/knowledge/verification.md`.
- **Processing activities, lawful basis and the GDPR claim types:** decision 0007, `docs/requirements/gdpr-pack.md`.
- **Which languages and frameworks get producers:** decision 0010, `docs/architecture/extractors-and-language-coverage.md`.
- **What business context must carry:** decision 0011, `docs/knowledge/business-context.md`.
- **Table layout and indexes:** implementation, within decision 0001.
