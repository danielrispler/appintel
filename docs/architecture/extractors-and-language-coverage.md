---
status: accepted
date: 2026-12-09
ticket: "Language and framework depth for the PoC" (#58)
decision: 0010
---

# Extractors and language coverage

This refines decision 0003: our own tree-sitter extraction, with Joern confirming flows for JS/TS and Go. The subjects come from decision 0009.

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
| **Partial** | Works with named, recorded gaps (for example Go map-literal flows, finale-rest generated handlers) | coverage "partial", with the gap list |
| **Unsupported** | Generic structure only: definitions, imports, calls | coverage "unsupported for <capability>" |

- **Coverage statements are assembled from these declarations** (decision 0006). Reports always show which capabilities were supported, partial or unsupported for each part of the application.
- **The core knows no language.** Languages and frameworks enter only through extractors and engine adapters. Claim types, the knowledge model and evaluation never branch on a language.

## 2. Tiers for the PoC

- **Tier 1, TS/JS and Go:** framework extractors plus Joern confirmation.
- **Tier 2, Ruby, C# and anything else tree-sitter parses:** generic structure only. Claims there come from investigations citing code, at the standing their evidence earns.
- **A framework is supported only because a subject or the development set uses it.**

## 3. Tier-1 frameworks

| Capability | TS/JS | Go |
|---|---|---|
| Entry points | Next.js App Router route handlers, server actions, middleware; Express routes; `@grpc/grpc-js` services | `net/http` handlers; gRPC services; scheduled jobs |
| Data model | Drizzle schema and queries; Prisma schema and client calls; Sequelize models | `database/sql` and `pgx` with literal SQL |
| Outbound | `fetch`; SDK clients identified through the provider catalogue | `net/http` client; sarama producer |
| Sinks | `console`, pino, OpenTelemetry span and log attributes | `log`, `slog`, OpenTelemetry attributes |
| Configuration | `process.env` (keys only) | `os.Getenv` (keys only) |
| Browser code | Generic structure, plus initialisation of client-side third-party SDKs | |

**Language-agnostic artifacts:**
- parsed: Protobuf, Docker Compose, SQL migrations, package manifests (`package.json`, `go.mod`, `Gemfile`, `.csproj`), and `.env.example`-style files (keys only, never values);
- not parsed in the PoC: Kubernetes, Helm, Terraform, OpenAPI.

## 4. Guarding against overfitting

- **General patterns only.** Extractors key on framework APIs: imports, call signatures, decorators, file-system conventions. They never key on a subject's paths, names or domain terms. A CI check rejects subject-specific identifiers in extractor rules.
- **Held-out framework patterns.** For every Tier-1 framework, the evaluation dataset includes official framework examples that are not subjects, for example from the Next.js, Prisma, Drizzle and grpc-go example repositories.
  - Their structural facts are labelled by the decision-0009 process and frozen with the dataset.
  - Extractor precision and recall are reported separately on subjects and on held-out patterns, and a large gap signals overfitting.
  - These runs are deterministic and cost nothing.
- **The private application stays independent.** Its specification describes product features, not implementation idioms. Codex chooses the idioms. Extractors are developed without access to the evaluation repository.

## 5. Joern on Next.js

- **The first implementation spike** runs alongside the sandbox-path spike. It checks two things:
  - TSX through `jssrc`;
  - flows that start in server actions.
- **If either is inadequate, a lightweight complement is investigated before the limitation is accepted.** The candidates:
  - transpiling TSX to JS with a parser-only tool (swc or esbuild, sandboxed, never running project code), with locators mapped back through source maps;
  - starting Joern queries at the server action's own parameters, which our extractor already marks as a trigger, so no link from the form is needed.
- **No replacement dataflow engine is built.** If neither complement works, the capability is declared partial and flows stay unconfirmed.
