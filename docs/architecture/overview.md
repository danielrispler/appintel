---
status: proposed
date: 2026-12-09
ticket: "Overall system architecture" (#16)
---

# AppIntel: overall system architecture

This is the architecture-alignment milestone. It assembles decisions 0001 to 0004 into one picture and proposes what is still open. Detailed designs (the knowledge model, verification, the GDPR pack, the threat model) follow it in their own tickets.

**How to read the diagrams:**
- Solid boxes are in the PoC. Dashed boxes are the complete vision only.
- "Decided" means a decision record exists. Everything else is a **proposal** until this document is accepted.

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
    otlp["OTLP trace files<br/>(optional)"]
    live["Live telemetry,<br/>cloud and infra APIs"]:::vision
  end

  app(["AppIntel"])
  claude["Claude API"]

  dev -- "CLI: analyse, answer questions" --> app
  agent -.->|"MCP: task analysis,<br/>change verification"| app
  ci -.->|"change verification"| app
  repo --> app
  ctx --> app
  otlp --> app
  live -.-> app
  app -- "redacted prompts, tool results" --> claude
  app -- "report (human),<br/>results (JSON)" --> dev
```

**PoC:** a local CLI used by one person, with a machine-readable output and a human-readable report (map notes, 2026-12-08). The only network egress is the Claude API.

## 2. Components

One Rust process: a modular monolith with internal module boundaries. External engines run as separate processes behind adapters (decision 0003).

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
    wt["Task analysis"]:::vision
    wv["Change verification"]:::vision
  end

  orch["Orchestrator<br/>stages, objectives, budgets,<br/>run records"]

  subgraph ingest["Ingestion"]
    reader["Repository reader<br/>(commits, files)"]
    units["Units and versions<br/>hashing, manifests, invalidation"]
    intake["Business context intake<br/>declarations file, answers"]
  end

  subgraph disc["Deterministic discovery"]
    struct["Structural extractor<br/>tree-sitter + ast-grep"]
    artif["Artifact parsers<br/>compose, k8s, IaC, proto, OpenAPI"]
    schema["Schema and model parser<br/>SQL, migrations, ORM"]
    pd["Personal-data classifier<br/>fideslang + DPV overlay"]
    cand["Candidate generator<br/>sources, sinks, flows"]
  end

  subgraph adapters["Engine adapters"]
    ajoern["Joern adapter<br/>fixed query templates"]
    aotel["OTLP file adapter<br/>(optional)"]
    ascip["SCIP adapter"]:::vision
    agraphify["Graphify cross-check"]:::vision
  end

  subgraph know["Knowledge"]
    store["Knowledge store<br/>PostgreSQL"]
    proj["Graph projection<br/>petgraph, rebuildable"]
    stand["Checks and standing<br/>evidence checks, claim-type criteria,<br/>contradictions"]
  end

  subgraph reason["Reasoning"]
    inv["Investigation runner<br/>bounded agent loop"]
    tools["Tool layer<br/>read-only + propose"]
    guard["Redaction and<br/>untrusted marking"]
    cache["Investigation cache<br/>keyed by read set"]
    llm["Claude client<br/>HTTP, batch"]
  end

  subgraph req["Requirements"]
    pack["Requirement pack: GDPR"]
    applic["Applicability"]
    evalr["Requirement evaluation"]
  end

  report["Reports and export<br/>JSON, Markdown/HTML"]
  exportx["SARIF and OSCAL export"]:::vision

  joern["Joern (JVM)"]:::ext
  pg["PostgreSQL<br/>embedded child process"]:::ext
  claudeapi["Claude API"]:::ext

  cli --> wa
  api -.-> wa & wt & wv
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
  tools --> store & proj & ajoern & aotel
  tools -.-> ascip
  inv --> guard --> llm --> claudeapi
  inv --> cache
  ajoern --> joern
  store --> pg
  stand --> store
  pack --> applic --> evalr --> store
  report --> store
  report -.-> exportx
```

### Responsibilities and interfaces

| Module | Responsible for | Main interface (proposal) | Status |
|---|---|---|---|
| Interfaces | Parsing commands, starting workflows, presenting open questions | CLI commands; later HTTP and MCP | CLI decided by the map notes; HTTP and MCP vision |
| Workflows | One per use: application analysis, task analysis, change verification | `Workflow::run(snapshot, inputs) -> RunId` | Decision 0004 |
| Orchestrator | Stage order, objectives and their mandatory coverage, budgets, parallel investigations, run records and cost accounting | Internal to the core | Decision 0004 |
| Repository reader | Commits, parents and file contents through Git, without executing anything | `snapshot(repo, commit)` | Proposal |
| Units and versions | Content hashing, reuse of unchanged unit versions, manifests, dependency-based invalidation | `UnitStore` | Decision 0001; invalidation rule from decision 0002 |
| Business context intake | User declarations (a file in the PoC), answers to open questions, supplied documents as evidence of origin documented | `declare(...)`, `answer(question, ...)` | Proposal; detailed scope is still on the map as "Not yet specified" |
| Structural extractor | Definitions, imports, calls, framework patterns per language | `Extractor` per language: unit in, claims and evidence out | Decision 0003 |
| Artifact parsers | Services, deployments, ports, addresses, topics, external hosts from manifests and configuration | Same `Extractor` shape | Proposal, from the architecture-discovery research |
| Schema and model parser | Tables, columns and ORM models | Same `Extractor` shape | Proposal |
| Personal-data classifier | Labels fields, parameters and attributes with data categories | `classify(entity) -> category claims` | Proposal, from the personal-data taxonomy research |
| Candidate generator | Candidate sources, sinks and flows from rules over the projection | `candidates(snapshot, objective)` | Decision 0004 |
| Engine adapters | Run an external engine with a pinned version, limits and normalised output | `EngineAdapter`: request in, evidence out | Decision 0003 |
| Knowledge store | System of record: entities, claims, evidence, unit versions, manifests, runs, investigations, open questions, results | `KnowledgeStore` | Decision 0001 |
| Graph projection | Graph queries at a snapshot; never written to directly | `Projection::at(snapshot)` | Decision 0001 |
| Checks and standing | Evidence existence checks, claim-type verification criteria, standing derivation, contradiction detection | `derive_standing(claim)` | Decision 0002; methods in "Verification and evidence" (#48) |
| Investigation runner | The bounded agent loop per objective | `investigate(objective) -> proposals, questions, trace` | Decision 0004 |
| Tool layer | Read-only structured tools plus two proposal tools; the same tools later served over MCP | `Tool { name, schema, run(snapshot, args) }` | Decision 0004 |
| Redaction and marking | Removes secrets and personal values; marks repository text and tool output as untrusted | Applied to every outgoing prompt | Decision 0004; threat model in #49 |
| Claude client | HTTP calls, batch mode, retries, token and cost accounting | `LlmClient` | Decision 0004 |
| Requirement pack | GDPR requirements, their applicability conditions and evaluation logic, as data | Pack format | Proposal; content in "GDPR pack" (#20) |
| Applicability and evaluation | Applicability first, then a result per applicable requirement: satisfied, violated, needs review or unknown | `evaluate(snapshot, pack)` | Decision 0002 rule 8 |
| Reports | Findings with claims and evidence, open questions, cost; JSON and a human-readable report | `report(run)` | Map notes |

## 3. Application analysis: dataflow

```mermaid
flowchart TB
  classDef vision stroke-dasharray: 5 5,color:#777
  classDef store fill:#eef,stroke:#88a

  start(["analyse repo at commit"]) --> s1
  s1["1. Snapshot and units<br/>hash files, reuse unchanged unit versions"]
  s2["2. Deterministic discovery<br/>structure, artifacts, schemas,<br/>personal-data labels"]
  s2b["Runtime observations<br/>(optional OTLP files)"]
  s3["3. Build graph projection<br/>generate candidates"]
  s4["4. Investigations, one per objective<br/>run in parallel, bounded"]
  s5["5. Checks and standing<br/>cited evidence exists? claim-type criteria?<br/>Joern confirms candidate flows"]
  s6["6. Applicability, then requirement results"]
  s7["7. Report and open questions"]
  user(["User answers"])
  db[("Knowledge store")]:::store

  s1 --> s2 --> s3 --> s4 --> s5 --> s6 --> s7
  s2b --> s3
  s7 --> user -- "user-declaration evidence;<br/>invalidates dependents" --> s4
  s2 -- "claims: origin static observation" --> db
  s2b -- "claims: origin runtime observation,<br/>with window and coverage" --> db
  s4 -- "proposed claims, open questions, traces" --> db
  s5 -- "standing" --> db
  s6 -- "results" --> db
  db -- "built from" --> s3
```

**Stages 1 to 3 and 5 to 7 are deterministic.** Only stage 4 calls the model. In stage 5 nothing the model said is trusted: a proposed claim moves to supported only when a non-AI check confirms its cited evidence, and to verified only when its claim type's criteria pass by a non-AI method (decision 0002).

**Proposal: objective types in the PoC.**

| Objective | Mandatory coverage | Typical tools |
|---|---|---|
| Interpret business context | Each declaration and supplied document | Model, documents, raise question |
| Data inventory | Each schema table, ORM model and API payload type with candidate personal-data fields | Model, code, schema |
| Flow candidates per sink class | Each deterministic sink candidate: external hosts, stores, queues, logs and telemetry, third-party SDKs | Model, code, Joern template |
| Resolve open question | The question | All read tools, then ask the user |
| Explain finding | Each finding that is violated or needs review | Model, evidence |

The coverage lists themselves are designed in "Knowledge model" (#19) and "GDPR pack" (#20).

## 4. The investigation loop

```mermaid
sequenceDiagram
  autonumber
  participant O as Orchestrator
  participant I as Investigation runner
  participant C as Claude client
  participant T as Tool layer
  participant K as Knowledge store and projection
  participant E as Engines (Joern)
  participant S as Checks and standing

  O->>I: objective: coverage list, tools, budget, snapshot
  I->>I: cache lookup by objective, prompt, model, read set
  alt cache hit and nothing read has changed
    I-->>O: cached proposals and trace
  else run
    loop until coverage is complete or budget is spent
      I->>C: context: objective, coverage left, results so far (marked untrusted)
      C-->>I: tool call chosen by the model
      alt read tool
        I->>T: tool(args, snapshot)
        T->>K: query model, file range, ast-grep
        T->>E: Joern template(args)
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

## 5. Claim standing

Standing is derived from evidence and verification history, and is never set by hand or by the model (decision 0002).

```mermaid
stateDiagram-v2
  [*] --> proposed: claim recorded (AI, user or tool)
  proposed --> supported: non-AI check finds the cited evidence exists and is relevant
  supported --> verified: claim-type criteria pass by a non-AI method
  verified --> supported: something it depends on changed
  proposed --> contradicted: incompatible claim, same subject and scope
  supported --> contradicted
  verified --> contradicted
  contradicted --> supported: contradiction resolved by new evidence
  proposed --> withdrawn
  supported --> withdrawn
  contradicted --> withdrawn
```

Deterministic tool observations, such as a route found by the extractor, may enter as supported directly, since their evidence check is the extraction itself. Whether that holds per claim type is set in "Verification and evidence" (#48). **[Proposal]**

## 6. Change verification and task analysis (vision; the PoC keeps room for both)

```mermaid
flowchart LR
  classDef vision stroke-dasharray: 5 5,color:#777

  subgraph cv["Change verification"]
    c1["New commit or branch"]:::vision --> c2["Manifest diff<br/>changed unit versions"]:::vision
    c2 --> c3["Invalidation by dependency<br/>code, dependencies, config,<br/>infrastructure, business context"]:::vision
    c3 --> c4["Re-run affected discovery<br/>and objectives only<br/>(cache by read set)"]:::vision
    c4 --> c5["Result diff<br/>new, resolved, changed findings"]:::vision
    c5 --> c6["PR comment, CI status,<br/>agent response"]:::vision
  end

  subgraph ta["Task analysis"]
    t1["Planned task<br/>(text from a coding agent)"]:::vision --> t2["Investigation: locate the entities<br/>the task will touch"]:::vision
    t2 --> t3["Applicable requirements<br/>and current claims there"]:::vision
    t3 --> t4["Constraints and guidance<br/>returned to the agent"]:::vision
  end
```

**What the PoC builds so these can follow without redesign:**
- immutable unit versions and per-commit manifests (decision 0001);
- dependency-based invalidation (decision 0002);
- read-set caching (decision 0004);
- one tool layer behind a stable interface.

The PoC's own regression check is change verification run from the CLI on two commits: the map's evaluation includes "knowledge reuse and regression detection after a code change". **[Proposal]** Whether that is a PoC deliverable is settled with the PoC scope.

## 7. Deployment and trust boundaries

```mermaid
flowchart TB
  classDef vision stroke-dasharray: 5 5,color:#777
  classDef ext fill:#eee,stroke:#999

  subgraph local["PoC: local CLI on the user's machine"]
    core["AppIntel process<br/>(Rust)"]
    pgl["PostgreSQL<br/>embedded child process"]
    subgraph sb["Sandbox boundary: no network,<br/>read-only repository, limits"]
      jo["Joern process"]
    end
    repo2["Analysed repository<br/>(read-only)"]
  end
  claude2["Claude API"]:::ext

  core --> pgl
  core --> jo
  jo --> repo2
  core --> repo2
  core -- "only egress:<br/>redacted prompts" --> claude2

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

- **Same core in every mode** (decision 0001). Hosted mode adds an API, workers and tenant isolation.
- **Proposal: the job queue is a PostgreSQL table**, not a separate broker, until measurements say otherwise.
- **Analysed code is never executed** in the PoC: no builds, no package installs, no SCIP indexers that run the project's build.
- The sandbox and its limits are designed in "Threat model and sandbox" (#49).

## 8. Main records (sketch)

The knowledge model ticket (#19) designs these properly. The sketch shows how the decided pieces connect.

```mermaid
erDiagram
  COMMIT ||--|| MANIFEST : has
  MANIFEST }o--o{ UNIT_VERSION : lists
  UNIT ||--o{ UNIT_VERSION : versions
  UNIT_VERSION ||--o{ CLAIM : owns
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

## 9. Complete vision and PoC

| Area | PoC | Complete vision |
|---|---|---|
| Use | Local CLI, one user | Self-hosted and hosted, many users and concurrent jobs |
| Workflows | Application analysis; change verification on two commits is a candidate | Plus task analysis and change verification for coding agents, CI and pull requests |
| Interfaces | CLI, JSON results, human-readable report | HTTP API, MCP server, SARIF and OSCAL export |
| Storage | Embedded PostgreSQL child process, petgraph projection | PostgreSQL server, projection eviction for many tenants |
| Structure | Own tree-sitter and ast-grep extraction for the chosen languages | More languages and frameworks |
| Dataflow | Joern on demand for JS/TS and Go | More languages once measured; SCIP where it pays |
| Runtime | Optional OTLP file adapter | Live collector or eBPF capture, cloud and infrastructure APIs |
| AI | Bounded investigations, mid-tier model by default, batch for non-interactive runs | Same, served to coding agents over MCP |
| Requirements | GDPR pack | Further packs |
| Business context | Declarations file and answers to open questions | Questionnaire, document ingestion, integrations |

## 10. What this document does not decide

- **Language and framework depth for the PoC.** Map: "Not yet specified".
- **The entity and relation vocabulary, identity rules and import boundary.** "Knowledge model" (#19).
- **Verification methods and the confidence scale.** "Verification and evidence" (#48).
- **GDPR requirements, applicability and the pack format.** "GDPR pack" (#20).
- **Sandbox and threat model.** "Threat model and sandbox" (#49).
- **Test applications, acceptance criteria and the kill rule.** #17 and #18.
