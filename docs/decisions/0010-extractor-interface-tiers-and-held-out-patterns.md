---
status: accepted
date: 2026-12-09
decided-by: the user, in "Language and framework depth for the PoC" (#58), two rounds
---

# One extractor interface with declared support levels, two tiers, held-out framework patterns

Details: `docs/architecture/extractors-and-language-coverage.md`. This refines decision 0003.

## Decision

1. **All extractors share one interface** and declare their languages, their frameworks, and a support level (supported, partial or unsupported) for each capability. Coverage statements and reports are built from these declarations. The core never branches on a language.
2. **Tier 1, TS/JS and Go,** gets framework extractors and Joern confirmation. **Tier 2, Ruby, C# and the rest,** gets generic structure only. A framework is supported only because a subject or the development set uses it.
3. **Extractors are general.** They key on framework APIs and conventions. A CI check rejects subject-specific identifiers.
4. **Held-out framework patterns,** taken from official framework examples, are labelled and frozen with the dataset. Extractor accuracy is reported separately on subjects and on held-out patterns.
5. **The private application uses Prisma,** and its specification stays free of implementation idioms.
6. **If Joern handles Next.js TSX or server actions poorly,** a lightweight complement is tried first: parser-only transpiling with source maps, or queries rooted at the trigger. A replacement dataflow engine is never built.

## Considered options

- **Repository-specific patterns** tuned to the subjects. Rejected: they overfit, and the held-out patterns would expose it.
- **Framework extractors for Ruby and C#.** Rejected for the PoC: one structure-only subject each does not justify them.
- **Accepting Joern's TSX limits without trying a complement.** Rejected at the user's request.

## Amended by decision 0014 (2026-12-10)

**Tier 1 is TypeScript and JavaScript only:** Next.js App Router including server actions, Express, Prisma and Drizzle. Go and Tier-2 generic extraction are deferred. The extractor interface and support levels stay.

The TypeScript substrate (tree-sitter, Oxc, the TypeScript compiler API or tsgo) and the dataflow engine are decided after E1 and E2. Also to be accounted for: the engines' silent completeness limits (Joern skips functions above 4,000 definitions and excludes directories such as `i18n`, `docs` and `www` by default).

**Held-out patterns** must be disjoint from the E1/E2 corpus.

## Amended by decision 0015 (2026-12-10)

[Decision 0015](0015-provisional-stack-and-build-first.md) selects Oxc as the single TypeScript structural extractor.
A checker may fill `unresolved` fields through the fill-unresolved interface. It cannot add, remove or override facts. M1 ships without a checker.
