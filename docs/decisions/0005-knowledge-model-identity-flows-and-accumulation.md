---
status: accepted
date: 2026-12-09
decided-by: the user, in "Knowledge model: entities, relations, identity and versioning" (#19), three rounds
---

# The knowledge model: natural keys with continuity links, flows as entities, accumulated claims

The full design is `docs/knowledge/model.md`. This record keeps the choices that are hard to reverse and would surprise a later reader.

## Decision

1. **General-purpose core, packs as consumers.**
   - Architecture, code, data and business kinds are core. Data category, data subject and purpose are core data-governance concepts.
   - Regulatory concepts are pack-owned and namespaced, for example `gdpr:lawful_basis` and `gdpr:processing_activity`.
   - Claim types and kinds are declarative definitions. They are compiled in for the PoC, with no plugin system.
2. **One datastore kind with a type attribute**, rather than overlapping storage kinds. A **data field** belongs to a container (table, payload, message, telemetry attribute set, log record) and has a nested path. It replaces "column".
3. **Identity.**
   - Within a snapshot, every entity has a deterministic natural key. Private names are scoped to their resolution context; public DNS names are global.
   - Across snapshots, identity continues through explicit links: continues as, split into, merged into. Each link carries a standing.
   - No persistent surrogate identifiers.
   - The PoC produces only one-to-one links, for files and services.
4. **Hops and flows.**
   - Hops are binary claims.
   - A flow is an entity, created only for candidate or confirmed paths. Its identity is (trigger, source, destination operation, data).
   - Paths are evidence. Purposes, conditions, transformations and security properties are claims on the flow, qualified by the paths they hold on, and evaluated on the weakest path.
5. **The structural index is not knowledge.** The extractor's full output is kept per unit version for candidate generation and the tools. It is never shown as claims.
6. **Versioning.**
   - Content identity (unit, content hash) is separate from analysis identity (unit version, analyser fingerprint per component and language).
   - Rules, packs, prompts and models are versioned.
   - A snapshot may be a **working state**: a base commit plus an overlay of changed files.
   - An evaluation's **basis** is the code state, the business-context version and the runtime observations. Origin is not scope.
7. **Accumulated claims.**
   - An investigation's input fingerprint is separate from each execution. All executions are kept.
   - Claims accumulate across executions, and there is no active-execution pointer.
   - Omission never removes a claim. Only a failed re-check after a dependency change, a contradiction, a withdrawal or a failed verification does.
   - Re-checks test that the evidence is still relevant to the claim, not only that it still exists.
   - Rediscovery never raises confidence. A proposed claim seldom rediscovered is flagged as unstable.
   - Consistency experiments are isolated and add no claims.

## Considered options

- **Persistent surrogate identifiers.** Rejected. They need stored assignment state, they make analysis from scratch non-reproducible, and they still require the matching logic that continuity links use.
- **Purpose as part of a flow's identity.** Rejected. Purpose is learned late and may change, so identity would shift whenever it was learned. The trigger and the destination operation separate the real cases deterministically.
- **Every path as a flow.** Rejected. Paths multiply combinatorially.
- **The latest execution's claims replacing earlier ones.** Rejected. A less complete later run would silently erase supported knowledge.
- **A separate storage-resource kind.** Rejected. It overlaps with datastore and would produce duplicate entities.

## Amended by decision 0014 (2026-12-10)

Made in "Verification semantics and knowledge-model corrections" (#82). Details are in `docs/knowledge/model.md`, at the sections marked "Changed 2026-12-10".
- **Point 4, flow identity, becomes (trigger, source, destination operation).** Data categories are often proposed by the AI, so they left the key and became claims on the flow. Where no data field is resolved, the source is the container key with the root path.
- **Unresolved trigger.** The key uses the outermost function reached, `entry:<function key>`. Flows found later from resolved triggers are new entities. Declarations on the earlier flow carry over as needing re-confirmation, so no "split into" link is needed (§4).
- **Datastore fallback keys** for connections not known statically: the environment variable within its resolution context, then the client or datasource definition. Lower keys are kept as aliases, so continuity holds when the host becomes known (§2).
- **Claim scope and dependency set** replace "every claim belongs to exactly one unit version" (§6).
- **Point 7, executions.** They are grouped by (objective, prompt version, model, target), and the input fingerprint checks their validity. Engine results have a conservative read set. Query re-execution stays, keyed by natural keys, and new items it returns are evaluated (§7).

**Revised the same day after the formal review of #82:**
- **Every flow-key part has deterministic provisional anchors**, and a field that is only proposed never enters a key. A declaration carries over from an anchor-keyed flow only when every key part is equal or refines the anchor (§4).
- **Canonical typed keys** are defined for claims (claim type, subject, object or value, scope) and for open questions (§4).
- **Datastore fallback keys are scoped to service and deployment.** Resolved endpoints that differ never match. Continuity through a fallback alias alone is a proposed claim (§2).
- **Visibility is evaluated against the whole basis:**
  - each unit version in its own repository's manifest;
  - non-code inputs at the versions the basis selects;
  - engine input sets (§6).
- **Execution validity decides cache reuse only.**
  - Claims are kept by their own dependency sets.
  - Re-checks re-derive standing through every applicable criterion.
  - Query fingerprints include the returned properties an investigation consumed (§7).

**Final review round (2026-12-10):**
- **Datastores.** An unresolved datastore whose alias is shared by several resolved stores with differing endpoints stays unresolved (§2).
- **Flow anchors.** The last source and destination anchors are scope-based: `value:<scope key>/<binding>` and `sink:<scope key>/<client symbol>#<n>`, with a module scope for module-level code. Each refines to the key the same binding or call site resolves to (§4).
- **Dependency sets hold more.** They include the producing analysis fingerprint, the criterion versions and the approved decision records relied on. An analyser upgrade that would no longer emit a claim therefore triggers its re-check (§6).

**Closure (2026-12-10):**
- **Datastore matching.** An unresolved datastore matches a resolved one only if every resolved store reachable through any of its aliases has the same endpoint. Otherwise it stays its own unresolved datastore (§2).
- **Unbound values.** A value with no binding uses the call-site anchor `value:<scope key>/call#<n>`, which refines when it is resolved (§4).
