# AppIntel

The language of the Application Intelligence Engine: what it knows about an application, how that knowledge is versioned, and where it comes from.

## Knowledge and versioning

**Application Knowledge Model**:
AppIntel's own record of one application: its entities, the claims about them, and the evidence behind each claim, at every analysed commit.
_Avoid_: knowledge graph (as a name for the whole model), AKG

**Claim**:
A single statement about the application (a relation between two entities, or an attribute of one), with a scope and a standing, traced to evidence.
_Avoid_: fact, finding

**Evidence**:
A located record supporting or opposing a claim, such as a code location, tool output, runtime observation, document passage or user statement, with the origin it came from.
_Avoid_: proof (evidence may fail to prove the claim)

**Origin**:
Where a piece of evidence came from: static observation, runtime observation, user declaration, documented (text in a repository or supplied document), or AI inference. It belongs to evidence, never to a claim, and implies no fixed ranking.
_Avoid_: source type, claim type

**Standing**:
How well a claim is established: proposed, supported, verified, contradicted or withdrawn. It is derived from the claim's evidence and verification history, and is never set by hand or by AI.
_Avoid_: status (ambiguous with requirement results), confidence

**Verification**:
Applying the claim type's explicit criteria to decide whether a claim's evidence actually proves it. Checking that cited evidence exists is a weaker, separate step.
_Avoid_: validation

**Confirmation**:
A person affirming that a declaration is what they intend or do. It establishes the declaration, not its correctness: a confirmed lawful basis is not thereby legally valid.
_Avoid_: verification (for business facts)

**Claim type**:
The kind of statement a claim makes, which fixes its subject and object kinds, its verification criteria, and what invalidates its verification.
_Avoid_: predicate (in prose), fact type

**Scope**:
The part of the basis a claim belongs to (a repository's code state, a business-context version, a set of runtime observations or a plan), and within it the environment and, for runtime evidence, the observation window and coverage.

**Dependency set**:
Every unit version and input version (declaration item, plan, document, engine input set) a claim rests on; a change to any of them triggers the claim's re-check.
_Avoid_: owning unit version (a claim may rest on many)

**Independent evidence**:
Pieces of evidence that trace to different underlying sources; several tools reading the same code location count once.

**Contradiction**:
Two claims that cannot both hold for the same subject in overlapping scopes (snapshot, environment, observation window and coverage), each supported or better on its own. Both are kept with their evidence; an incompatible claim that is only proposed is a challenge, not a contradiction.
_Avoid_: conflict (for claims that differ only in scope)

**Open question**:
Something the engine needs to know and cannot yet answer, recorded explicitly with what was tried. "Unknown" is a requirement result or an open question, never a claim's standing.
_Avoid_: unknown claim, gap (unless it is a requirement gap)

**Data field**:
A named piece of data inside a container (a table, an API payload, a message, a telemetry attribute set or a log record), identified by the container and its path within it.
_Avoid_: column (except for a relational table's own field)

**Datastore**:
Anything that keeps data: a database, object store, file volume, search index or cache, distinguished by its type.
_Avoid_: storage resource

**Hop**:
A single directed step that data or control can take between two entities, such as one function calling another or a service writing to a datastore.

**Flow**:
A path of interest by which data moves from a source to a destination, identified by its trigger, source and destination operation. The actual paths are its evidence, and the data categories it carries are claims on it; neither is part of its identity.
_Avoid_: data flow (for a single hop), path

**Trigger**:
The operation that starts a flow: an endpoint, scheduled job, message consumer or event handler.

**Continuity link**:
An explicit claim that an entity in one snapshot continues as, splits into, or merges into entities in another, such as after a rename or move.
_Avoid_: rename tracking

**Structural index**:
The full set of definitions, imports and calls extracted from a unit version; queried by tools, never presented as knowledge.

## Requirements

**Requirement**:
One independently evaluable obligation in a requirements pack, citing the provisions it rests on and stating exactly what of them it covers and excludes.
_Avoid_: rule, control (for the obligation itself)

**Facet**:
One of three separately evaluated parts of a requirement's assessment: technical (what the application does), documentation (what has been declared) and legal (what needs a person's judgement).

**Measure**:
A non-binding technical or organisational suggestion for meeting a requirement, with its source. Finding a measure never means the requirement is met.
_Avoid_: control, requirement

**Acceptance criterion**:
A check's success condition instantiated on the application's own entities, such as the specific datastores an erasure path must reach.

**Plan**:
A described future change (new entities, integrations, flows or infrastructure) whose claims are scoped to the plan and never mixed into observed knowledge.
_Avoid_: proposed claim (that is a standing, not a scope)

**Processing activity**:
In the GDPR pack, a grouping of flows and business processes by purpose, with its roles, lawful basis, data categories and recipients.

**Erasure trigger**:
The endpoint or function through which a data subject's erasure request enters the application. It is declared, never inferred; until it is declared, erasure results stay unknown.
_Avoid_: delete route (a delete route may remove other records)

**Subject identifier**:
The data field that identifies a data subject's records in a container. A deletion targets the subject only when it selects by this field, directly or through a schema cascade.

**Applicability**:
Whether a requirement applies to the application, decided separately from whether it is implemented or verified. Outcomes: applies, not applicable, exempt, unknown or needs review.

**Requirement result**:
The outcome of evaluating one facet of an applicable requirement: satisfied, violated, needs review or unknown, always together with its coverage statement. No value combines the facets. A facet whose tree ends neutral is reported as that facet being not applicable or exempt; only the applicability tree sets whether the requirement applies.
_Avoid_: compliance status, combined result

**Coverage-qualified result**:
A satisfied or violated result over a bounded, enumerated inventory, stated with that inventory's coverage: "satisfied over the 4 datastores found; coverage: …". It never claims the inventory is complete.
_Avoid_: partial result (there is no such value)

**Inventory obligation**:
An obligation that every eligible item of a bounded, enumerated inventory has a property, such as every datastore holding the subject's data being reached by erasure; eligibility is evaluated per item, so an item of unknown eligibility is unknown, not dropped. It may be satisfied or violated at incomplete coverage.

**Path or absence obligation**:
An obligation over paths or occurrences that cannot be enumerated, such as no personal data reaching a log. It is violated when an instance is found, and needs review otherwise while coverage is incomplete.

**Condition**:
A requirement's applicability condition or exception, valued true, false, unknown or needs review, and combined with and, or and not; a separate type from a result. Its leaves are factual (about the application; a declaration never makes one false), declaration (what the approved context declares) or judgement leaves.
_Avoid_: check (a check yields a result)

**Exempt**:
An applicability outcome: an exception in the requirement holds, shown with its evidence. Distinct from not applicable, where the requirement's condition does not hold.

**Check**:
One named test over the knowledge model that yields a result (a value with its coverage) and the claims and evidence behind it; requirements combine checks.

**Authoritative evidence**:
The evidence a claim type names as able, on its own, to establish its claims, such as the route definition for a declared route.

**Coverage statement**:
What an analysis actually examined (scope, depth, languages, files parsed and not parsed, and for an inventory the items found), attached to every negative or universal claim, every engine result and every requirement result.

**Verification record**:
The lasting account of one check that changed a claim's standing: what was examined, by which method, and a redacted statement of what was established. It keeps old results explainable after their sources are gone.

**Judgement**:
A person's recorded professional or legal decision settling a check that needs review as satisfied or violated, or a condition that needs review as true or false; reported as theirs, never as AppIntel's.

**Risk acceptance**:
A person's recorded acceptance of a violated, unknown or needs-review result, with owner, scope and expiry. It never changes the result.
_Avoid_: waiver, override

**Finding**:
A requirement result that needs attention, with the claims and evidence behind it.
_Avoid_: issue, alert

## Analysis and reasoning

**Structural fact**:
A fact read from the shape of the code: a definition, import, call or framework pattern such as a route, ORM model or outbound client.

**Package**:
A dependency declared in a manifest, keyed by its purl. Being installed says nothing about whether any data reaches its provider.

**SDK call**:
A call in the application's code that invokes a client created from an installed package. It is the evidence that links a package to a function; an installed package with no SDK call is never a recipient. It is evidence of the package's provider only when the client's endpoint is the provider's. The `endpoint` attribute on an SDK call is the host the call goes to (none set, a static host or unresolved), not an HTTP entry point of the application. The extractor records a client's construction and hand-offs as SDK sites too, each labelled with its SDK call level.
_Avoid_: integration (for an installed package alone)

**SDK call level**:
How an SDK site involves its client: **construction** (the client is built), **direct** (a method is called on the client) or **indirect** (the client is handed to other code, such as a wrapper or a URL signer). A direct call has **data transfer** when an argument carries program data rather than a static value. Only a direct call with data transfer, on an endpoint of the provider, is evidence that data reaches the provider; construction or an indirect hand-off alone never makes a provider a recipient.
_Avoid_: usage (for a construction alone)

**Dataflow fact**:
A fact that a value from a source reaches a sink, possibly across functions.
_Avoid_: taint (except for a tool's own feature)

**Candidate**:
A possible source, sink or flow put forward for checking, by deterministic discovery or by an investigation. It becomes a claim only when evidence is cited for it.

**Path check**:
A non-AI check that each cited step of a flow joins the next in the code. It answers unchanged, transformed or unproven.
_Avoid_: verification (it raises a flow to supported, never to verified)

**Transformed value**:
A value that reaches a destination only after a named operation changed it. A hashed, encrypted or truncated value is never reported as the original arriving; it may still be personal data.
_Avoid_: anonymised (unless established)

**Sink group**:
Related sinks investigated together to save budget. A claim covers only the sinks it cites, never the group.

**Objective**:
What an investigation must establish, with its mandatory coverage, its tools and its budget, all fixed by the engine.

**Mandatory coverage**:
The items an objective must account for; each one ends as claims with cited evidence or as an open question.

**Covered**, **Understood**, **Verified** (of a mandatory item):
Three separate measures. Covered: the item ended as claims or an open question. Understood: it has claims at standing supported or better that answer the objective. Verified: those claims reached standing verified.
_Avoid_: "done" or "complete" for any of the three

**Investigation**:
One bounded AI reasoning session against one objective. The model chooses its strategy and tools; it ends with proposed claims, open questions, or a record of what was tried.
_Avoid_: agent run, subagent

**Application analysis**:
The workflow that analyses a whole application at a snapshot.

**Task analysis**:
The workflow that, before a coding change, finds the requirements and constraints that apply to the code a planned task will touch.

**Change verification**:
The workflow that, after a change, finds which claims and requirement results a difference between two snapshots affects.
_Avoid_: re-scan

## Business context

**Declaration**:
A business fact the user states (a purpose, lawful basis, recipient agreement, retention period); it records what the user declared and never overrides technical evidence.
_Avoid_: business fact (for discovered or inferred information)

**Evidence located**:
A flag on a proposed claim whose quoted passage was found in the document version; it moves no standing, because existence is not relevance.

**Proposal** (of a declaration):
A discovered or inferred candidate declaration offered to the user with its evidence; it counts as nothing until the user accepts it.

**Approved context version**:
The version of the user's declarations that the user has explicitly approved; official results rest on it.

**Proposed context change**:
Any change to the declarations since the approved version; evaluated separately and reported by its impact until approved.

## Coverage of languages and frameworks

**Support level**:
How well a capability (entry points, data model, outbound calls, sinks, configuration, dataflow) is analysed for a language or framework: supported, partial (with named gaps), or unsupported (generic structure only).

**Held-out pattern**:
A framework usage example outside the evaluated applications and the development set, used to detect analysis tuned to those applications.

## Evaluation

**Ground truth**:
The expected answers an evaluation scores against, each with its evidence and provenance; kept apart from every configuration under evaluation.
_Avoid_: labels (for the whole set), gold standard (for items not built by construction)

**Constructed fact**:
A ground-truth item that was specified first and then implemented, so it is known independently of any model.

**Development set**:
Subjects that AppIntel and the baselines may be tuned on freely and that never count in headline results; the evaluation dataset excludes them, at any commit and with their forks (the exclusion list).

**Quarantined subject**:
A subject whose labels were exposed to implementers, so it may serve only as development material and never as evaluation ground truth.

**Evaluation set**:
Subjects held out for recorded evaluation runs only.

**Business profile**:
A fictional operator's declarations for one subject (activities, purposes, lawful bases, roles, processors, retention, notice), given as input; never ground truth itself.

**Trap**:
A ground-truth item that looks relevant but must not be reported, or a change that must not flip any result.

**Evaluation outcome**:
What the evaluation concludes about the architecture: continue, fall back to Claude with tools, stop, or inconclusive. Every outcome is a valid end of the proof of concept.

**Preliminary result**:
A measurement made through a subscription instead of AppIntel's own client. It guides work and never stands for full AppIntel's performance.

**Configuration**:
One system under evaluation: Claude alone, deterministic tools alone, Claude with equivalent tools and sources, the attribution arm, or full AppIntel.
_Avoid_: baseline (for full AppIntel)

**Attribution arm (C_api)**:
AppIntel's own API client, tools, model, effort and shared instruction base, without the knowledge model, stages, verification or reuse; the measured difference between full AppIntel and this arm is reported as what those parts add, and it decides no outcome.

## Trust and egress

**Trusted configuration**:
The user's own settings, kept outside every analysed repository; the only place that can widen what AppIntel may do, such as sending code to an AI provider, or make a human decision count, by listing the hash of an approved context version or decision record.
_Avoid_: project config (a repository's own configuration is untrusted and can only narrow)

**Egress**:
Anything AppIntel sends off the machine, in practice requests to an AI provider; off unless trusted configuration enables it for the repository.

**Egress guard**:
The last step before anything is sent: it removes or withholds credentials and sensitive parts of URLs, whatever the host.

**Deterministic-only run**:
A run with egress off: every non-AI claim and result is produced and nothing leaves the machine.

## Analysis units and versions

**Unit**:
The smallest piece of the application that AppIntel analyses and versions as a whole, such as a source file or a derived flow.
_Avoid_: module, component

**Unit version**:
One immutable analysis of a unit's content. Claims reference unit versions through their dependency sets; a claim may rest on several.
_Avoid_: "the claim's unit version" (amended 2026-12-10, decision 0014: this entry said every claim belongs to exactly one unit version)

**Manifest**:
The set of unit versions that makes up the application at one commit.
_Avoid_: snapshot table, file list

**Snapshot**:
The application's code as AppIntel knows it at one commit or working state per repository, read through the manifests.

**Working state**:
A base commit plus uncommitted or proposed file changes, analysed like a commit and kept only temporarily.

**Basis**:
Everything one evaluation rests on: the code state, the business-context version, the runtime observations and, for task analysis, a plan.
_Avoid_: snapshot (which covers code only)

**Analysis identity**:
A unit version together with the fingerprint of the analysers that read it; an analyser upgrade changes it while the content identity stays.

**Input fingerprint**:
The objective, prompt, model and everything one execution read; the check that its cached result is still valid.

**Execution group**:
All executions of one objective, prompt version and model for one target; the unit over which consistency ("proposed in 1 of 3 executions") is counted.

**Execution**:
One run of an investigation in an execution group, with its own identity, trace, input fingerprint and proposed claims. All executions are kept.

**Graph projection**:
A rebuildable, in-memory copy of one snapshot's relations, used only to answer graph questions and never written to directly.
_Avoid_: graph database, second store

**Code graph**:
The syntax, call and data-dependence graph that an analysis engine builds and keeps in its own artifact; distinct from the Application Knowledge Model.
_Avoid_: CPG (except when referring to Joern's specifically)
