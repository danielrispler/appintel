# E2 C7 spike · 2026-12-10

**Verdict [V] — native without Node works.** The Go client opened codu’s root tsconfig and returned the same answers as both Node clients at all 15 positions in each of three fresh processes per host. Six cross-file calls and three same-file calls resolved to the same declaration file and span. Four imports resolved to the same module file. The call to `headers` from `next/headers` and the import of `zod` were unresolved on all three hosts.

**Cost order [P].** Keep `["X", "T", "TX", "X+C7", "X+C6"]`. Before freeze, set `combinations["X+C7"].hosts` to `["native"]`. The frozen rule turns on demonstrating native execution. Timing and tuning recall do not enter it. This is a proposal for #76/#80. [E2 configuration](../../../config/e2.json)

## What the native host did

- **[V]** Both executables in the native process group are arm64 Mach-O binaries. The Go host starts the packaged `lib/tsc --api --async` with anonymous stdio pipes, sends Content-Length-framed JSON-RPC requests, calls `initialize`, and opens `tsconfig.json` with `createSnapshot`. The Node 7 control uses the public `typescript/sync` client, whose default stdio transport uses MessagePack to reach the same compiler. The two transports share the checker operations. [Compiler transport source](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/tsc/internal/api/server.go) · [Published client source and API documentation](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/packages/typescript/src/api/sync/api.ts)
- **[V]** For a callee identifier, the client sends `getSymbolAtPosition` with its UTF-16 offset, follows `getAliasedSymbol` for an import alias, and reads the value declaration handle. It retrieves the target file’s compiler-produced AST with `getSourceFile`, checks the file identity, node kind and node index, and reads the declaration’s start and end. For an import it locates the string literal at the requested position and passes its handle to `getResolvedModuleFromModuleSpecifier`. The compiler supplies the resolved filename, including extension and directory-index resolution. The harness converts spans to half-open, 1-based Unicode code-point coordinates and hashes the exact declaration text after leading trivia. [Request and response types](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/tsc/internal/api/proto.go) · [Checker handlers](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/tsc/internal/api/session.go) · [Binary AST layout](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/packages/typescript/src/api/node/protocol.ts)
- **[V]** The Node 6 control reads the same tsconfig, creates a compiler program and type checker, follows alias symbols at the callee token, and queries the program’s module resolution at the string literal. All hosts keep their project open for the 15 queries. Separate, untimed binding lookups produce E2’s named/default import keys. [TypeScript 6 program source](https://github.com/microsoft/TypeScript/blob/050880ce59e30b356b686bd3144efe24f875ebc8/src/compiler/program.ts)
- **[V]** The corpus content digest matched the lock at codu commit `4c0de11926963d4125bfb51926d9fa23dd61ae4e`. Every measured host ran under Seatbelt with network and filesystem writes denied. The exec allowlist for the native run contained only the Go host and native compiler. Its PATH contained only system binaries. The 7.1 clients left external code execution disabled. The TypeScript 6 compiler API did not load language-service plugins. The checker read repository files as data. [Sandbox profile](probe.sb) · [RC spawn options](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/packages/typescript/src/api/options.ts)

## Query evidence and timings [V]

Medians in ms from three repetitions at each fixed position. The first ten rows form the call batch. Declaration spans include the declaration body. The three same-file results refer to `app/api/cron/daily-review/route.ts`. Input files and lines, complete paths, declaration spans and text hashes are available for replay. [Query fixture](codu.json) · [Raw answers](../../../raw/c7-spike/codu/answers.jsonl)

| Callee or import | Returned declaration span or module | Go 7 | Node 7 | Node 6 |
|---|---|---:|---:|---:|
| `getPresignedUrl` | `server/common/getPresignedUrl.ts` 31:14–58:2 | 0.989 | 1.720 | 1.175 |
| `clientIpFromHeaders` | `server/lib/rateLimit.ts` 187:1–191:2 | 0.615 | 0.393 | 0.092 |
| `rateLimit` | `server/lib/rateLimit.ts` 145:1–161:2 | 0.134 | 0.248 | 0.074 |
| `manageNewsletterSubscription` | `server/lib/newsletter.ts` 27:1–100:2 | 0.390 | 0.244 | 0.047 |
| `mapReason` | same file 61:1–74:2 | 1.169 | 0.439 | 0.079 |
| `isBedrockEnabled` | `server/lib/bedrock.ts` 31:1–34:2 | 0.274 | 0.216 | 0.102 |
| `titleCase` | same file 76:1–81:2 | 0.046 | 0.049 | 0.150 |
| `autoReview` | `server/lib/autoReview.ts` 51:1–111:2 | 0.458 | 0.187 | 0.052 |
| `isAuthorized` | same file 54:1–58:2 | 0.045 | 0.098 | 0.083 |
| `headers` | unresolved | 0.076 | 0.143 | 0.075 |
| `@/server/common/getPresignedUrl` | `server/common/getPresignedUrl.ts` | 0.216 | 0.789 | 0.029 |
| `@/server/db/schema` | `server/db/schema.ts` | 0.159 | 0.205 | 0.011 |
| `../../components/markdocNodes/Code/Code` | `components/markdocNodes/Code/Code.tsx` | 0.084 | 0.183 | 0.010 |
| `@/server/db` | `server/db/index.ts` | 0.028 | 0.109 | 0.007 |
| `zod` | unresolved | 0.177 | 0.147 | 0.006 |

| Host | Cold first answer, ms | Project load, ms | Call batch of 10, ms | Median call, ms | Median import, ms | Peak group RSS, MiB |
|---|---:|---:|---:|---:|---:|---:|
| Go + native 7.1 RC | 57.18 | 47.06 | 4.29 | 0.388 | 0.159 | 92.8 |
| Node + 7.1 RC sync | 99.72 | 67.32 | 3.75 | 0.227 | 0.183 | 140.9 |
| Node + 6.0.3 | 585.34 | 552.39 | 1.93 | 0.082 | 0.010 | 253.1 |

Fresh hosts ran sequentially in rotating order on one macOS 27.2.1 arm64 machine. Cold time runs from spawning Seatbelt until the parent receives the first answer. Project load covers library loading or checker spawn and in-memory program setup. There is no persistent index build. Query time includes IPC and AST retrieval when needed. The batch sums the first ten query durations within each run. Call and import medians pool 30 and 15 observations, respectively. Other columns take the median of the three runs. RSS sums the host and compiler’s process group every 100 ms plus one live sample before teardown. This last sample covers runs shorter than a sampling interval. OS file caches were warm. Other experiment activity on the shared Mac could not be independently excluded, so timings are descriptive. [Individual run timings](../../../raw/c7-spike/codu/timings.json)

## codu tuning score [V]

The repository scorer compared the **15 selected positions** with all eligible gold facts in complete codu sample files. The denominators explain the small recall values. The two unresolved answers stay outside precision. The scorer assigns an unresolved call to the gated cross-file population. All three clients emitted identical facts. [Predictions](../../../raw/c7-spike/codu/facts.jsonl) · [Scorer output with Wilson intervals](../../../results/c7-spike-codu.json)

| Scorer class | Precision (matched/predicted) | Recall (matched/gold) | Unresolved predictions |
|---|---:|---:|---:|
| call_edge | 1 (6/6) | 0.2608695652173913 (6/23) | 1 |
| call_edge_same_file | 1 (3/3) | 0.25 (3/12) | 0 |
| call_edge_external | n/a (0/0) | 0 (0/122) | 0 |
| import_resolution | 1 (4/4) | 0.04040404040404041 (4/99) | 1 |
| route_handler | n/a (0/0) | 0 (0/5) | 0 |
| server_action | n/a (0/0) | 0 (0/2) | 0 |
| orm_site | n/a (0/0) | 0 (0/121) | 0 |
| env_key | n/a (0/0) | 0 (0/27) | 0 |
| outbound_call | n/a (0/0) | 0 (0/15) | 0 |

The native tsconfig program listed 452 repository source files with zero file-level syntactic errors. One sampled file, `cdk/lambdas/avatarResize/index.js`, fell outside the configured program. The scorer counted zero contradictory predictions. This spike does not measure X+C7 precision, recall or qualification. [Parse manifest](../../../raw/c7-spike/codu/manifest.jsonl)

## Versions, stability and limits

- **[V]** Exact packages are `typescript@7.1.1-rc`, `@typescript/typescript-darwin-arm64@7.1.1-rc` at source commit `75280642094620aaa7fa01077be1f456d0178655`, and `typescript@6.0.3` installed as `ts6`. All three are Apache-2.0. The 7.1 release package includes vendored MIT-licensed vscode-jsonrpc 10.0.0. The native probe uses the Go 1.26.2 standard library and the Microsoft compiler. Both Node controls used 22.23.1. npm 12.2.0 supplied the pinned packages before the runs. Python 3.9.6 drove timing and scoring. [Package lock and integrity hashes](package-lock.json) · [Microsoft licence](https://github.com/microsoft/TypeScript/blob/75280642094620aaa7fa01077be1f456d0178655/LICENSE.txt)
- **[VC]** Microsoft described the December 4 build as feature-complete pending stable release. **[V]** The tagged source is in `microsoft/TypeScript`. The earlier `microsoft/typescript-go` repository is archived. The published interface documents JS entry points. The raw RPCs, compiler node handles and version-9 binary AST layout used by the Go host are implementation details. Compatibility with a later compiler remains open. [Microsoft RC status](https://devblogs.microsoft.com/typescript/announcing-typescript-7-1-rc/) · [Archived repository](https://github.com/microsoft/typescript-go)
- **Scope.** The hand-picked inputs cover plain callee identifiers, imported aliases through tsconfig paths, a relative TSX import, and a directory index. The probe answers symbol-declaration identity. Overload selection, dynamic dispatch, workspace packages, and recovery of absent package declarations remain unmeasured. Frozen held-out qualification belongs to the combination runs. No merge was built.
- **Budget.** Local setup, implementation, measurements and scoring took about 9 minutes (13:41–13:50 UTC), within the half-day box. Total wall time including documentation and independent score replay was about 11 minutes. No paid run or held-out access was needed.
