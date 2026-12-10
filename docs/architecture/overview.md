---
status: accepted
date: 2026-12-09
decided-by: the user, in "Overall system architecture" (#16), review rounds of 2026-12-09
---

# AppIntel: overall system architecture

This is the architecture-alignment milestone. It assembles decisions 0001 to 0004, the user’s architecture review and the provisional stack in decision 0015. Detailed designs follow in their own tickets: the knowledge model, verification, the GDPR pack and the threat model.

**AppIntel is an application intelligence engine, not only a GDPR scanner.** It builds an evidence-backed understanding of an application's architecture, business processes, data and behaviour. GDPR is the first requirements pack evaluated against that understanding.

**The same architecture as an editable canvas:** [appintel.excalidraw](appintel.excalidraw). Open it in Excalidraw or the VS Code Excalidraw extension. It has nine numbered sections, from the product vision down to deployment.

**How to read the diagrams:**
- Solid boxes are in the PoC. Dashed boxes are the complete vision only.
- Items marked **[Proposal]** are left to the detailed design tickets named beside them. The sections below cite the decisions behind the design. Section 11 records the original review answers.

## 1. Context

```mermaid
flowchart LR
  classDef vision stroke-dasharray: 5 5,color:#777
  dev["Developer or privacy lead"]
  agent["Coding agent<br/>(Claude Code and others)"]:::vision
  ci["CI and pull requests"]:::vision

  subgraph inputs["Inputs, all untrusted data"]
    repo["Git repositories<br/>(read-only)"]
    ctx["Business context:<br/>declarations, documents"]
    otlp["OTLP trace files<br/>deferred (0014)"]:::vision
    live["Live telemetry,<br/>cloud and infra APIs"]:::vision
  end

  app(["AppIntel"])
  claude["Claude API"]

  dev -- "CLI: analyse, answer questions" --> app
  agent -.->|"MCP: task analysis,<br/>change verification"| app
  ci -.->|"change verification"| app
  repo --> app
  ctx --> app
  otlp -.-> app
  live -.-> app
  app -- "redacted prompts, tool results" --> claude
  app -- "report (human),<br/>results (JSON)" --> dev
```

**PoC:** a local CLI used by one person, with a machine-readable output and a human-readable report (map notes, 2026-12-08).
- CLI versions of all three workflows are PoC deliverables (decision 0013): application analysis, task analysis and change verification. Together they demonstrate the whole development lifecycle, including guidance before a change is coded.
- At analysis time, egress is off by default. When enabled in trusted configuration, it goes only to the Claude API. Setup downloads pinned Opengrep once (section 7).

## 2. Components

One Rust process: a modular monolith with internal module boundaries. External engines run as separate processes behind adapters (decisions 0003 and 0015). Joern remains an optional engine behind the engine-adapter interface, outside the PoC.

```mermaid
flowchart TB
  classDef vision stroke-dasharray: 5 5,color:#777
  classDef ext fill:#eee,stroke:#999

  subgraph ifaces["Interfaces"]
    cli["CLI"]
    api["HTTP API and job runner"]:::vision
    mcp["MCP server"]:::vision
  end

  subgraph wf["Workflows"]
    wa["Application analysis"]
    wt["Task analysis"]
    wv["Change verification"]
  end

  orch["Orchestrator<br/>stages, objectives, budgets,<br/>run records"]
  envm["Environment manager<br/>installs pinned Opengrep,<br/>checks its checksum and manages the sandbox"]

  subgraph ingest["Ingestion"]
    reader["Repository reader<br/>(commits, files)"]
    units["Units and versions<br/>hashing, manifests, invalidation"]
    intake["Business context intake<br/>free-form description,<br/>declarations, answers"]
  end

  subgraph disc["Deterministic discovery"]
    struct["Structural extractor<br/>Oxc (TypeScript)"]
    artif["Artifact parsers<br/>compose, k8s, IaC, proto, OpenAPI"]
    schema["Schema and model parser<br/>SQL, migrations, ORM"]
    pd["Personal-data classifier<br/>fideslang + DPV overlay"]
    cand["Candidate generator<br/>sources, sinks, flows"]
  end

  subgraph adapters["Engine adapters"]
    aopengrep["Opengrep adapter<br/>anchored queries, own rules"]
    aotel["OTLP file adapter<br/>deferred (0014)"]:::vision
    ascip["SCIP adapter"]:::vision
    agraphify["Graphify cross-check"]:::vision
  end

  subgraph know["Knowledge"]
    store["Store interface<br/>SQLite, WAL, synchronous=FULL"]
    proj["Graph projection<br/>petgraph, rebuildable"]
    stand["Checks and standing<br/>evidence checks, claim-type criteria,<br/>contradictions"]
  end

  subgraph reason["Reasoning"]
    inv["Investigation runner<br/>bounded agent loop"]
    tools["Tool layer<br/>read-only + propose"]
    guard["Redaction and<br/>untrusted marking"]
    cache["Investigation cache<br/>grouped by objective, prompt, model, target;<br/>validated by read set"]
    llm["Claude client<br/>HTTP"]
  end

  subgraph req["Requirements"]
    pack["Requirement pack: GDPR"]
    applic["Applicability"]
    evalr["Requirement evaluation"]
  end

  report["Reports and export<br/>JSON, Markdown/HTML"]
  exportx["SARIF and OSCAL export"]:::vision

  opengrep["Opengrep<br/>sandboxed native binary"]:::ext
  claudeapi["Claude API"]:::ext

  cli --> wa & wt & wv
  api -.-> wa & wt & wv
  envm --> opengrep
  evalr -- "missing information:<br/>new objective" --> orch
  mcp -.-> tools
  wa & wt & wv --> orch
  orch --> ingest & disc & inv & stand & applic & report
  reader --> units
  disc --> store
  cand --> proj
  units --> store
  intake --> store
  proj -- "built from" --> store
  inv --> tools
  tools --> store & proj & aopengrep
  tools -.-> aotel
  tools -.-> ascip
  inv --> guard --> llm --> claudeapi
  inv --> cache
  aopengrep --> opengrep
  stand --> store
  pack --> applic --> evalr --> store
  report --> store
  report -.-> exportx
```

**Correction (2026-12-10, decision 0014):** the Claude client box read "HTTP, batch". The Message Batches API cannot drive an investigation's multi-turn tool loop. Investigations therefore use the ordinary Messages API. Batch is allowed at most for a genuinely single-call stage, and it is not eligible for zero data retention (decision 0004, amended).

### Responsibilities and interfaces

| Module | Responsible for | Main interface (proposal) | Status |
|---|---|---|---|
| Interfaces | Parsing commands, starting workflows, presenting open questions | CLI commands; later HTTP and MCP | CLI decided by the map notes; HTTP and MCP vision |
| Workflows | One per use: application analysis, task analysis, change verification. CLI versions of all three are PoC deliverables (updated 2026-12-10; previously "candidate PoC deliverables") | `Workflow::run(snapshot, inputs) -> RunId` | Decision 0004; review answer Q4; decisions 0013 and 0014 |
| Orchestrator | Stage order, objectives and their mandatory coverage, budgets, parallel investigations, run records and cost accounting. It also takes the objectives raised by requirement evaluation | Internal to the core | Decision 0004 |
| Environment manager | Installs and upgrades pinned Opengrep, verifies its checksum and manages sandboxed invocations (section 7) | `ensure(component) -> handle` | Decision 0015 |
| Repository reader | Commits, parents and file contents through Git, without executing anything | `snapshot(repo, commit)` | Proposal |
| Units and versions | Content hashing, reuse of unchanged unit versions, manifests, dependency-based invalidation | `UnitStore` | Decision 0001; invalidation rule from decision 0002 |
| Business context intake | Accepts a free-form business description, structured declarations (a file in the PoC), answers to open questions, and supplied documents. A free-form description is a supplied document: an investigation turns it into proposed claims, each with two evidence items, the passage (origin documented) and its interpretation (origin AI inference). *Changed 2026-12-10 (decision 0014, #82): it was "evidence of origin user declaration".* | `describe(text)`, `declare(...)`, `answer(question, ...)` | Review answer Q5; the questions asked are designed in "Business context intake" |
| Structural extractor | Definitions, imports, calls and framework patterns from Oxc, the single TypeScript structural extractor | `Extractor` per language: unit in, claims and evidence out | Decisions 0003, 0010, 0015 |
| Artifact parsers | Services, deployments, ports, addresses, topics, external hosts from manifests and configuration | Same `Extractor` shape | Proposal, from the architecture-discovery research |
| Schema and model parser | Tables, columns and ORM models | Same `Extractor` shape | Proposal |
| Personal-data classifier | Labels fields, parameters and attributes with data categories | `classify(entity) -> category claims` | Proposal, from the personal-data taxonomy research |
| Candidate generator | Candidate sources, sinks and flows from rules over the projection | `candidates(snapshot, objective)` | Decision 0004 |
| Engine adapters | Run an external engine with a pinned version, limits and normalised output | `EngineAdapter`: request in, evidence out | Decisions 0003, 0015 |
| Knowledge store | System of record for entities, claims, evidence, unit versions, manifests, runs, investigations, open questions and results. SQLite in the local CLI and PostgreSQL for hosted mode | `KnowledgeStore` | Decisions 0001, 0015 |
| Graph projection | Graph queries at a snapshot; never written to directly | `Projection::at(snapshot)` | Decision 0001 |
| Checks and standing | Evidence existence checks, claim-type verification criteria, standing derivation, contradiction detection | `derive_standing(claim)` | Decisions 0002, 0006 |
| Investigation runner | The bounded agent loop per objective | `investigate(objective) -> proposals, questions, trace` | Decision 0004 |
| Tool layer | Read-only structured tools plus two proposal tools; the same tools later served over MCP | `Tool { name, schema, run(snapshot, args) }` | Decision 0004 |
| Redaction and marking | Removes secrets and personal values; marks repository text and tool output as untrusted | Applied to every outgoing prompt | Decisions 0004, 0008 |
| Claude client | HTTP calls, prompt caching, retries, token and cost accounting | `LlmClient` | Decision 0004 |
| Requirement pack | GDPR requirements, their applicability conditions and evaluation logic, as data | YAML plus JSON Schema, embedded | Decision 0007 |
| Applicability and evaluation | Applicability first, then a result per applicable requirement: satisfied, violated, needs review or unknown. When a needed claim is missing, it raises an open question, and the orchestrator runs a bounded investigation for it before the result is fixed | `evaluate(snapshot, pack)` | Decision 0002 rule 8; review refinement |
| Reports | Findings with claims and evidence, open questions, cost; JSON and a human-readable report | `report(run)` | Map notes |

## 3. Application analysis: dataflow

```mermaid
flowchart TB
  classDef vision stroke-dasharray: 5 5,color:#777
  classDef store fill:#eef,stroke:#88a

  start(["analyse repo at commit"]) --> s1
  s1["1. Snapshot and units<br/>hash files, reuse unchanged unit versions"]
  s2["2. Deterministic discovery<br/>structure, artifacts, schemas,<br/>personal-data labels"]
  s2b["Runtime observations<br/>OTLP deferred (0014)"]:::vision
  s3["3. Build graph projection<br/>generate candidates"]
  s4["4. Investigations, one per objective<br/>run in parallel, bounded"]
  s5["5. Checks and standing<br/>cited evidence exists? claim-type criteria?<br/>Opengrep checks candidate flows"]
  s6["6. Applicability, then requirement results"]
  s7["7. Report and open questions"]
  user(["User answers"])
  db[("Knowledge store")]:::store

  s1 --> s2 --> s3 --> s4 --> s5 --> s6 --> s7
  s2b -.-> s3
  s7 --> user -- "user-declaration evidence,<br/>invalidates dependents" --> s4
  s6 -- "missing information:<br/>bounded follow-up investigation" --> s4
  s2 -- "claims: origin static observation" --> db
  s2b -.->|"claims: origin runtime observation,<br/>with window and coverage"| db
  s4 -- "proposed claims, open questions, traces" --> db
  s5 -- "standing" --> db
  s6 -- "results" --> db
  db -- "built from" --> s3
```

**Stages 1 to 3 and 5 to 7 are deterministic.** Only stage 4 calls the model. Runtime observation stays in the knowledge model with its window and coverage. OTLP ingestion is deferred (decision 0014).

An Opengrep trace anchored at both endpoints is a deterministic engine observation that raises a candidate flow’s standing under decision 0002. Verification still requires the claim type’s criteria. An unconfirmed flow remains unknown (decisions 0006 and 0015).

**Requirement evaluation can loop back.** When evaluating a requirement needs a claim that is missing, the evaluator raises an open question, and stage 4 runs a bounded investigation for it. Then the requirement is evaluated again. The number of follow-up rounds per run is capped (default 1). An item still missing afterwards makes the result unknown, with the attempt recorded. In stage 5 nothing the model said is trusted: a proposed claim moves to supported only when a non-AI check confirms its cited evidence, and to verified only when its claim type's criteria pass by a non-AI method (decision 0002).

**Objective types in the PoC.** Understanding comes first; GDPR is evaluated on top of it.

| Objective | Mandatory coverage | Typical tools |
|---|---|---|
| Architecture understanding | Each service or deployable: its responsibility, boundaries, interfaces, integrations with other services and third parties, and its relationships | Model (artifacts, routes, clients), code |
| Business-process understanding | Each declared or inferred business process: its actors, the services and endpoints that carry it, and the data it uses | Model, business context, code, raise question |
| Interpret business context | Each free-form description, declaration and supplied document | Model, documents, raise question |
| Data inventory | Each schema table, ORM model and API payload type with candidate personal-data fields | Model, code, schema |
| Flow candidates per sink class | Each deterministic sink candidate: external hosts, stores, queues, logs and telemetry, third-party SDKs | Model, code, anchored Opengrep query |
| Resolve open question | The question, including those raised by requirement evaluation | All read tools, then ask the user |
| Explain finding | Each finding that is violated or needs review | Model, evidence |

The claim types behind the coverage lists are set in decisions 0005 and 0007.

### Coverage is not understanding, and understanding is not verification

Every mandatory item gets three separate measures, and the report shows all three.

| Measure | Holds when | What it does not mean |
|---|---|---|
| **Covered** | The item was accounted for: it ended as claims or as an open question | That anything was learned about it |
| **Understood** | The item has claims at standing supported or better that answer what the objective asked | That those claims are proven |
| **Verified** | Those claims reached standing verified under their claim types' criteria | That a requirement is satisfied; that is a separate result |

A run can be fully covered and poorly understood. That is reported as such, never as success.

## 4. The investigation loop

```mermaid
sequenceDiagram
  autonumber
  participant O as Orchestrator
  participant I as Investigation runner
  participant C as Claude client
  participant T as Tool layer
  participant K as Knowledge store and projection
  participant E as Engines (Opengrep)
  participant S as Checks and standing

  O->>I: objective: coverage list, tools, budget, snapshot
  I->>I: cache lookup: executions of (objective, prompt, model, target)
  Note over I,K: read set = items read plus every query and search with its result fingerprint over natural keys
  I->>K: re-run recorded queries and searches on the new snapshot
  alt cache hit, no item changed, every recorded query returns the same result
    I-->>O: cached proposals and trace
  else run
    loop until coverage is complete or budget is spent
      I->>C: context: objective, coverage left, results so far (marked untrusted)
      C-->>I: tool call chosen by the model
      alt read tool
        I->>T: tool(args, snapshot)
        T->>K: query model, file range, code search
        T->>E: anchored Opengrep query(args)
        T-->>I: result, marked untrusted, read set grows
      else propose claim with cited evidence
        I->>K: store as proposed
      else raise open question
        I->>K: store open question
      end
    end
    I->>K: store trace: calls, read set, tokens, cost
    I-->>O: done, or budget spent: uncovered items become unknown with what was tried
  end
  O->>S: check proposals
  S->>K: evidence exists and is relevant? claim-type criteria pass?
  S-->>O: standing derived
```

**The engine holds:**
- the objective and its mandatory coverage;
- which tools exist and what they may touch;
- the budget;
- when the loop stops;
- what counts as verified.

**The model holds:** the strategy, which tool to call next, what to follow up, and whether to revisit an earlier claim. Each investigation starts with a fresh context and reads earlier conclusions through tools (decision 0004).

**Cache validity covers what is new, not only what changed.** The read set holds two kinds of record:
- the items the investigation read: unit versions, configuration, business context, the requirement pack;
- every model query and code search it ran, with its parameters and a fingerprint of its result.

A cache entry is reused only when no read item changed **and** every recorded query and search, re-run on the new snapshot, returns the same fingerprint. So a new file, entity or relation that a search or query would now return invalidates the entry, even though the investigation never read it. Re-running the queries is deterministic and cheap compared with a model call. The rule amends decision 0004, rule 8.

> **Changed 2026-12-10 (decision 0014, #82).** Three refinements, set out in `docs/knowledge/model.md` §7:
> - executions are grouped by (objective, prompt version, model, target), and the read set validates each one;
> - query results are fingerprinted by natural keys, never by line and column;
> - new items that a re-executed query returns are evaluated, not only signalled as a cache miss.

## 5. Claim standing

Standing is derived from evidence and verification history, and is never set by hand or by the model (decision 0002).

```mermaid
stateDiagram-v2
  state derive <<choice>>
  [*] --> derive: claim recorded (AI, user or tool)
  derive --> withdrawn: withdrawn by its source or a person
  derive --> contradicted: incompatible claims, both supported or better on their own, same subject, overlapping scope
  derive --> verified: claim-type criteria passed by a non-AI method
  derive --> supported: a non-AI check found the cited evidence exists and is relevant
  derive --> proposed: otherwise
  proposed --> derive: evidence, checks or dependencies change
  supported --> derive: change
  verified --> derive: change
  contradicted --> derive: change
  withdrawn --> derive: change
```

**Any standing can be re-derived.** Whenever a claim's evidence, checks or dependencies change, its standing is derived again from scratch. The first rule that holds, in this order, decides: withdrawn, contradicted, verified, supported, proposed. So a verified claim can fall to proposed when its evidence is removed, and a contradicted claim returns to supported or verified when the contradiction is resolved. Two incompatible claims are contradicted only when both are supported or better on their own support, derived without the contradiction. A proposed incompatible claim is a challenge: it stays proposed, the other keeps its standing, and an open question is raised (`docs/knowledge/verification.md` §3.7).

> **Changed 2026-12-10 (decision 0014, #82).** The diagram drew a fixed set of transitions. It omitted some, for example verified to proposed, and suggested that standing was a state machine rather than derived.

Deterministic tool observations, such as a route found by the extractor, enter as supported directly, because the extraction is itself the evidence check (review answer Q3). **Such a claim asserts only what the extraction establishes.** "This file declares route `POST /orders`" may enter as supported. "This route handles orders" is an interpretation; it enters as proposed and needs its own evidence. "This route is reachable in production" needs runtime or deployment evidence. Which claim types qualify is set in "Verification and evidence" (#48).

## 6. The development lifecycle: task analysis, implementation, change verification

AppIntel works before and after a change, not only on a finished application. CLI versions of task analysis and change verification are PoC deliverables (decisions 0013 and 0014; updated 2026-12-10, previously "candidate PoC deliverables" from review answer Q4). Integration with coding agents, CI and pull requests is vision.

```mermaid
flowchart LR
  classDef vision stroke-dasharray: 5 5,color:#777

  k[("Knowledge model<br/>at the base commit")]
  t1["Planned task<br/>(text)"] --> t2["Task analysis<br/>investigation locates the entities,<br/>flows and processes the task touches"]
  k --> t2
  t2 --> t3["Guidance before coding<br/>applicable requirements, constraints,<br/>current claims, open questions"]
  t3 --> impl["Implementation<br/>by Claude Code or a developer"]
  impl --> c1["New commit or branch"]
  c1 --> c2["Change verification<br/>manifest diff, invalidation by dependency<br/>and by changed query results"]
  c2 --> c3["Re-run affected discovery<br/>and objectives only"]
  c3 --> c4["Result diff<br/>new, resolved, changed findings"]
  c4 --> c5["Knowledge update<br/>new snapshot, unchanged work reused"]
  c5 --> k
  c4 -.-> pr["PR comment, CI status,<br/>agent response over MCP"]:::vision
```

- **Task analysis** turns the task description into a **plan**: claims about entities, integrations and flows that do not exist yet, scoped to the plan and never mixed into observed knowledge (decision 0007). It instantiates acceptance criteria on the planned entities. Change verification later checks the actual change against them: planned and found, planned but not found, found but not planned.
- **Task analysis** returns guidance before any code is written: which entities, flows and business processes the task touches, which requirements apply there, the constraints that follow, and what is unknown. It is an investigation with its own objective, run against the current model.
- **Change verification** takes two snapshots. It re-runs only what the change affects and reports the result diff. That covers what changed (decisions 0001 and 0002) and what is new (cache rule in section 4).
- **What makes both cheap:**
  - immutable unit versions and per-commit manifests (decision 0001);
  - dependency-based invalidation (decision 0002);
  - query-aware read-set caching (section 4);
  - one tool layer behind a stable interface (decision 0004).

## 7. Deployment and trust boundaries

```mermaid
flowchart TB
  classDef vision stroke-dasharray: 5 5,color:#777
  classDef ext fill:#eee,stroke:#999

  subgraph local["PoC: local CLI on the user's machine"]
    core["AppIntel process<br/>(Rust, with environment manager)"]
    sqlite["SQLite behind store interface<br/>WAL, synchronous=FULL"]
    cachedir["Pinned engine releases<br/>downloaded once, checksums verified"]
    subgraph sb["Sandbox boundary: no network,<br/>read-only repository, limits"]
      og["Opengrep native binary"]
    end
    repo2["Analysed repository<br/>(read-only)"]
  end
  claude2["Claude API"]:::ext

  core -- "reads and writes" --> sqlite
  core -- "manages sandboxed invocations" --> og
  cachedir --> og
  og --> repo2
  core --> repo2
  core -- "if enabled:<br/>redacted prompts" --> claude2

  subgraph hosted["Vision: self-hosted and hosted"]
    apis["API server"]:::vision
    workers["Analysis workers<br/>(same core)"]:::vision
    pgs["PostgreSQL server<br/>record and job queue"]:::vision
    sbx["Sandboxed engine workers<br/>per job"]:::vision
  end
  apis -.-> pgs
  workers -.-> pgs
  workers -.-> sbx
```

- **Same core in every mode** (decisions 0001 and 0015). Hosted mode adds an API, workers and tenant isolation. The store interface provides the path from SQLite to PostgreSQL, using portable SQL.
- **Automatic setup** (decision 0015). The environment manager installs and upgrades the pinned Opengrep v2.1.0 native binary, verifies its checksum, and manages its sandbox and cleanup. SQLite is embedded in the CLI. There is no database server or JVM to start.

  *Changed 2026-12-10 (decision 0014, #85).* The store and the dataflow engine are being re-decided (0001 and 0003 reopened); these rules hold for whichever are chosen. *The stack reopening was superseded by decision 0015.*
  - **The store never lives in the project folder.** Its data and every engine work directory live in AppIntel's data directory under the platform data directory, and AppIntel refuses a data directory it did not create (`docs/architecture/threat-model.md` §8).
  - **"The user configures nothing" has two exceptions.** Inside Claude Code's sandbox, the user adds AppIntel's absolute path to `excludedCommands` (decision 0008). On Linux, which is not a PoC platform, Ubuntu 24.04 and later restrict unprivileged user namespaces through AppArmor and block `bwrap` until the user changes that; AppIntel reports it and fails closed.
- **The hosted job queue is a PostgreSQL table** (review answer Q7), not a separate broker, until measurements say otherwise.
- **Analysed code is never executed** in the PoC: no builds, no package installs, no SCIP indexers that run the project's build.
- The sandbox and its limits are decided in `docs/architecture/threat-model.md` (decisions 0008 and 0015). On macOS, Opengrep runs under `sandbox-exec` with no network, a read allowlist and one writable scratch directory. It fails closed.

## 8. Main records (sketch)

The full design is `docs/knowledge/model.md` (decision 0005). The sketch shows how the decided pieces connect.

```mermaid
erDiagram
  COMMIT ||--|| MANIFEST : has
  MANIFEST }o--o{ UNIT_VERSION : lists
  UNIT ||--o{ UNIT_VERSION : versions
  CLAIM }o--o{ UNIT_VERSION : "depends on"
  CLAIM }o--o{ INPUT_VERSION : "depends on"
  ENTITY ||--o{ CLAIM : "subject or object"
  CLAIM ||--o{ EVIDENCE : "supported or opposed by"
  CLAIM }o--o{ CLAIM : "contradicts, supersedes"
  RUN ||--o{ INVESTIGATION : runs
  INVESTIGATION ||--o{ CLAIM : proposes
  INVESTIGATION ||--o{ OPEN_QUESTION : raises
  REQUIREMENT ||--o{ RESULT : "evaluated as"
  RESULT }o--o{ CLAIM : "based on"
  RUN ||--o{ RESULT : produces
```

> **Changed 2026-12-10 (decision 0014, #82).** A claim no longer has one owning unit version. It depends on unit versions and input versions (declaration items, plans, documents, engine input sets) through its dependency set (`docs/knowledge/model.md` §6).

## 9. Complete vision and PoC

| Area | PoC | Complete vision |
|---|---|---|
| Use | Local CLI, one user | Self-hosted and hosted, many users and concurrent jobs |
| Understanding | Architecture, business processes, data inventory and flows | Deeper process and runtime understanding |
| Workflows | All three as CLI commands, plus one manual demonstration with Claude Code (decision 0013) | All three served to coding agents, CI and pull requests |
| Interfaces | CLI, JSON results, human-readable report | HTTP API, MCP server, SARIF and OSCAL export |
| Setup | Automatic: pinned Opengrep and its sandbox managed by AppIntel | Same, plus managed servers in hosted mode |
| Storage | SQLite WAL with `synchronous=FULL` behind a store interface, petgraph projection | PostgreSQL server, projection eviction for many tenants |
| Structure | Oxc for TypeScript (decision 0015). Tier-2 generic extraction deferred (decision 0014) | More languages and frameworks |
| Dataflow | Opengrep on demand for TypeScript, with anchored queries and our own rules | Optional Joern through the engine adapter; more languages once measured; SCIP where it pays |
| Runtime | Runtime observations in the model; OTLP ingestion deferred (decision 0014) | Live collector or eBPF capture, cloud and infrastructure APIs |
| AI | Bounded investigations, mid-tier model by default, prompt caching | Same, served to coding agents over MCP |
| Requirements | GDPR pack | Further packs |
| Business context | Declarations file, proposals, approved context versions, questions (decision 0011) | Questionnaire, document ingestion, integrations |

## 10. Where the details are decided

- **Knowledge model:** `docs/knowledge/model.md` (decision 0005).
- **Verification, confidence and retention:** `docs/knowledge/verification.md` (decision 0006).
- **GDPR pack:** `docs/requirements/gdpr-pack.md` (decision 0007).
- **Threat model and sandbox:** `docs/architecture/threat-model.md` (decision 0008).
- **Evaluation:** `docs/evaluation/method.md` and `docs/evaluation/acceptance-criteria.md` (decisions 0009, 0012).
- **Extractors and language coverage:** `docs/architecture/extractors-and-language-coverage.md` (decision 0010).
- **Business context:** `docs/knowledge/business-context.md` (decision 0011).
- **PoC scope and roadmap:** `docs/product/poc-scope.md` (decisions 0013 to 0015).
- **Provisional stack and first milestone:** [decision 0015](../decisions/0015-provisional-stack-and-build-first.md).

## 11. Review answers (2026-12-09)

> The local stack in Q1 was superseded by [decision 0015](../decisions/0015-provisional-stack-and-build-first.md). OTLP ingestion in Q6 was deferred by decision 0014, as confirmed in 0015.

The user accepted the first draft's seven proposals, with refinements now written into the sections above:

| | Answer |
|---|---|
| Q1 Shape | One Rust process; PostgreSQL and Joern as child processes; the only egress is the Claude API; analysed code is never executed. The setup and lifecycle of PostgreSQL and Joern are automated |
| Q2 Objectives | Adds architecture understanding and business-process understanding beside the GDPR-facing objectives |
| Q3 Tool observations | Enter as supported, asserting only what the extraction establishes |
| Q4 Workflows | Basic CLI versions of all three workflows are candidate PoC deliverables, to show the full lifecycle including guidance before coding. *Since decided (2026-12-10): all three are PoC deliverables (decisions 0013 and 0014).* |
| Q5 Business context | Free-form descriptions as well as declarations and follow-up questions |
| Q6 Runtime | The optional file adapter is built and validated against real or controlled traces during implementation |
| Q7 Hosted | Same core; PostgreSQL job queue; sandboxed engine workers |

Further refinements:
- requirement evaluation can trigger bounded investigations (section 3);
- the cache is invalidated by new results, not only changed inputs (section 4);
- coverage, understanding and verification are reported separately (section 3).
