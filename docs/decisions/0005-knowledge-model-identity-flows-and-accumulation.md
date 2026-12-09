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
