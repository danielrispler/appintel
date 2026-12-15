---
status: accepted
date: 2026-12-09
ticket: "Language and framework depth for the PoC" (#58)
decision: 0010
---

# Extractors and language coverage

This refines decisions 0003 and 0010 as amended by [decision 0015](../decisions/0015-provisional-stack-and-build-first.md). Oxc extracts TypeScript structure and Opengrep checks candidate flows. The subjects come from decisions 0009 and 0014.

## 1. One extractor interface, with declared capabilities

- **Every extractor implements the same interface** and ships a **capability declaration**:
  - the languages it handles;
  - the frameworks it recognises, each by package name and version range;
  - for each capability, a **support level**.
- **The capabilities:**
  - entry points (triggers);
  - data model;
  - outbound calls;
  - log and telemetry sinks;
  - configuration reads;
  - dataflow confirmation.
- **The support levels:**

| Level | Meaning | Reported as |
|---|---|---|
| **Supported** | Framework-aware extraction, tested on the subjects and on held-out patterns (section 4) | coverage "supported" |
| **Partial** | Works with named, recorded gaps (for example unresolved cross-file calls or files omitted from the interfile graph) | coverage "partial", with the gap list |
| **Unsupported** | The extractor declares no support for the capability | coverage "unsupported for <capability>" |

- **Implementation (M2, #121):** the interface is the `Extractor` trait in `crates/model` (name, fingerprint of everything besides the repository that changes its output, capability declaration, extraction). The TypeScript extractor's declaration is in `crates/extractor-ts/src/typescript.rs`; the artifact parsers (`package-json` in `package_manifest.rs`, `docker-compose` in `compose.rs`) implement the trait with their own declarations. Analysis drives each extractor through the trait (`crates/appintel/src/analysis.rs`): every extractor's name and fingerprint enter the extraction cache key and the run's analyser fingerprint, each extractor gets its own coverage record under its name (units it read, facts, dropped locators, reuse, and its support levels with the gaps of each partial level), and an extraction claim rests on, and names in its verification record, the extractor that produced its facts. The export carries them. (Review fix, 2026-12-10: until then the artifact parsers ran inside the TypeScript extractor, so their names and fingerprints were unused and coverage had one record, named `extractor`.) Until the held-out patterns are evaluated, no capability is declared supported.
- **Coverage statements are assembled from these declarations** (decision 0006). Reports always show which capabilities were supported, partial or unsupported for each part of the application.
- **The core knows no language.** Languages and frameworks enter only through extractors and engine adapters. Claim types, the knowledge model and evaluation never branch on a language.

## 2. Tiers for the PoC

- **Tier 1, TypeScript:** Oxc is the single structural extractor, using its parser, semantic analysis and resolver. Framework extractors build on its output; Opengrep handles dataflow confirmation.
- **Unresolved fields:** Oxc emits `unresolved` when it cannot settle a key field. A checker may fill these fields through the fill-unresolved interface. It cannot add, remove or override facts. M1 ships without a checker. The TypeScript 7.1 native API and the TypeScript 6 compiler API are candidates for a spike when a real subject needs more resolution.
- **Tier 2, generic structure:** deferred by decision 0014.
- **A framework is supported only because a subject or the development set uses it.**

## 3. Tier-1 frameworks

| Capability | TypeScript |
|---|---|
| Entry points | Next.js App Router route handlers, server actions and middleware; Express routes |
| Data model | Drizzle schema and queries; Prisma schema and client calls |
| Outbound | `fetch`; SDK clients identified through the provider catalogue |
| Sinks | `console`, pino, OpenTelemetry span and log attributes |
| Configuration | `process.env` (keys only) |
| Browser code | Generic structure, plus initialisation of client-side third-party SDKs |

Static extraction can identify telemetry sinks. Runtime observation and OTLP ingestion are deferred (decision 0014).

**Language-agnostic artifacts:**
- parsed: Docker Compose and package manifests (`package.json`, `go.mod`, `Gemfile`, `.csproj`);
- not parsed in the PoC: Kubernetes, Helm, Terraform, OpenAPI, Protobuf, SQL migrations, AWS CDK stacks and `.env.example`-style files.

**Amended 2026-12-10 (M2 spec, #110):** Protobuf, SQL migrations, AWS CDK stacks and `.env.example` files were moved from parsed to not parsed in the PoC.
- Protobuf does not occur in the development corpus.
- SQL migrations: codu's Drizzle migrations duplicate its Drizzle schema, which is parsed.
- AWS CDK does occur. codu's `cdk/` lambdas are analysed as code, but its stacks are not parsed, so codu's datastore inventory misses the resources they define. The M2 exit report states this as a coverage gap.
- `.env.example`: environment keys already come from `process.env` reads, and parsing example files would carve an exception into the `.env*` masking boundary (threat model section 6).

### Access control and sinks (M2, #131)

Settled from the tuning repositories only: codu (`4c0de119`), sea-notes (`c9385c6c`) and juice-shop (`bbcf2697`), at the commits in `prototypes/static-analysis/corpus.json`. Skateshop, ecom and chadnext were not read. Each fact is attributed to its enclosing function.

Verified: the patterns below were read at the cited lines, and the extractor (0.1.5) emits exactly the 7 guard sites and the 1 middleware listed here on codu and sea-notes. juice-shop is not in the local tuning workspace; its two files were read through the GitHub API at the pinned commit and not run through the extractor.

**Auth guards** (`access_guard`, keyed by package and operation):

| Pattern | Operation | Source |
|---|---|---|
| next-auth v5: a call of `auth` destructured from `NextAuth(...)` | `auth` | codu `auth.ts:21`, called in `app/api/fetch-metadata/route.ts:161` and `server/auth.ts:8`; sea-notes `application/src/lib/auth/auth.ts:83`, called in `src/middleware.ts:16`, `src/lib/auth/withAuth.ts:26`, `src/app/api/notes/events/route.ts:49`, `src/app/api/ai/generate-content/route.ts:52` and `src/app/(protected)/dashboard/page.tsx:11` |
| express-jwt: a call of its default export (or the named `expressjwt` of later versions) | `default` | juice-shop `lib/insecurity.ts:10,52` (`isAuthorized = () => expressJwt(...)`), mounted in `server.ts:386-393` |
| jsonwebtoken `verify` | `verify` | juice-shop `lib/insecurity.ts:11,189` |

Not counted as guards:
- Local wrappers: codu's `getServerAuthSession` (`server/auth.ts:8`), sea-notes' `withAuth` (`src/lib/auth/withAuth.ts:21`) and juice-shop's `security.isAuthorized()`. The guard call inside the wrapper is recorded on the wrapper's function, and a handler reaches it through call edges. Linking a route to a guard through a wrapper or an Express `app.use` mount is left to M3, over the call edges.
- codu's tRPC `protectedProcedure` and `adminOnlyProcedure` (`server/api/trpc.ts:136-137`): session checks on `ctx`, not a library call, and tRPC procedures are not extracted as endpoints.
- `next-auth/react` `useSession` and `signIn` in client components, and jsonwebtoken `sign`: they do not check access.

**Middleware** (`middleware`, keyed by framework and matchers): a `middleware.*` file beside the App Router's `app` directory (project root or `src`) that exports `middleware` or a default. `config.matcher` may be a string, an array, or objects with a `source`; an entry that is not a string literal is `unresolved`. Without a `matcher` the middleware runs on every route and the list is empty. Source: sea-notes `application/src/middleware.ts:15,57-70`. codu has no middleware.

**Log sinks** (`log_sink`, keyed by library and operation): `console.log|info|warn|error|debug|trace`, as in sea-notes `src/lib/auth/withAuth.ts:43`. Neither pino nor OpenTelemetry is a dependency of a tuning repository, so those patterns follow the libraries' documented APIs and are tested on fixtures only (assumption: the documented API is what applications call):
- pino: the level methods (`trace` to `fatal`) of a `pino()` logger;
- `@opentelemetry/api`: `setAttribute`, `setAttributes` and `addEvent` on a span from `trace.getActiveSpan()`, `trace.getSpan()`, or `tracer.startSpan()` stored in a constant;
- `@opentelemetry/api-logs`: `emit` on `logs.getLogger(...)`.

codu's Sentry calls stay SDK outbound calls.

**Held-out patterns** (decision 0010; not recognised, to be measured on held-out framework examples): next-auth v4 `getServerSession` and `getToken`; Clerk `auth()`, `currentUser` and `clerkMiddleware`; Lucia; better-auth; Supabase `auth.getUser`; iron-session; Passport; the Next.js 16 `proxy` file convention; pino child loggers; spans received as `startActiveSpan` callback parameters; winston and morgan.

The extractor's declared gaps (`crates/extractor-ts/src/typescript.rs`) state these limits, and the Sinks capability is now partial. Log sinks are facts on their function but not yet flow-candidate destinations.

## 4. Guarding against overfitting

- **General patterns only.** Extractors key on framework APIs: imports, call signatures, decorators, file-system conventions. They never key on a subject's paths, names or domain terms. A CI check rejects subject-specific identifiers in extractor rules.
- **Held-out framework patterns.** For every Tier-1 framework, the evaluation dataset includes official framework examples that are not subjects, for example from the Next.js, Express, Prisma and Drizzle example repositories.
  - Their structural facts are labelled by the decision-0009 process and frozen with the dataset.
  - Extractor precision and recall are reported separately on subjects and on held-out patterns, and a large gap signals overfitting.
  - These runs are deterministic and cost nothing.
- **The private application stays independent.** Its specification describes product features, not implementation idioms. Codex chooses the idioms. Implementers and prompt work have no access to the evaluation application or its labels until the dataset is frozen in M0, before M4. The development corpus is the exclusion list.

## 5. Dataflow confirmation

- **Opengrep v2.1.0** runs interfile taint with AppIntel’s own rules, under the macOS sandbox. The adapter queries candidate flows with both endpoints anchored. Joern remains an optional engine behind the same adapter interface, outside the PoC.
- **What a trace establishes:** a trace anchored at both endpoints is a deterministic engine observation that raises the candidate’s standing. Verification still requires the claim type’s criteria. An unconfirmed flow stays unknown.
- **The K-stitch spike** chained Opengrep segments over Oxc’s resolved call edges. It was a no-go (2026-12-15, #108, `docs/prototypes/kstitch-on-opengrep.md`), so confirmation does not chain. Reports record files omitted from the interfile graph and declare partial coverage where there are known gaps.
