Status: draft
Date: 2026-12-15
Ticket: [#109 Spike: type-checker complement for unresolved fields](https://github.com/danielrispler/appintel/issues/109)

# Type-checker complement for unresolved fields

Labels: **[V]** verified by a run in this spike, **[VC]** vendor claim, **[A]** assumption, **[P]** proposal. No API credits were used. Time used: about 65 minutes of measurement in a 2-hour box. All five repositories are the development corpus; these are development numbers, not held-out scores.

## Short answer

**[P] Do not add a type checker now. Fix the Oxc rules first.**

- Both checkers fill 569 of the 653 M3-class fields (87%) and give the same answer on all 653. **[V]**
- Those fills change evaluated results on one repository of five: two filled fields add one correct recipient (Resend) to sea-notes. The 567 ORM fills change no requirement value, statement or question. **[V]**
- Three small Oxc rules, with no new dependency, resolve 532 of the 653 (81%) and also emit facts the checker may not add under decision 0015 §2: 104 call sites and 251 data fields. **[V]**
- The larger problem is facts that are missing, not fields that are unresolved. On sea-notes, `main` reports a **false violation** for erasure because `prisma.user.delete` is never emitted. No fill can correct that; the Oxc rules do. **[V]**

If a checker is needed later, choose **TypeScript 7.1 native**, once 7.1 is stable (§5).

## 1. Question and alternatives

How many decision-relevant fields stay `unresolved` after Oxc, which checker fills them reliably, and do the fills improve claims?

| Arm | What it is |
|---|---|
| Base | Extractor 0.1.24 on `main` at `e72228f` |
| TS6 | TypeScript 6.0.3 compiler API on Node 22.23.1 |
| TS7.1 | TypeScript 7.1.1-rc checker, through its Node sync client |
| Oxc rules | Base plus three rules, no checker (added during the spike as a control) |

The frozen C6 query rules (`methods/e2/c6/query.cjs`) filled nothing on skateshop's ORM sites and crashed on `import_resolution` queries (assignment to a `const`). `fill-spike/query.cjs` fixes the crash and extends the rules to `pgSchema().table`, typed `Database` parameters, transaction callbacks, default exports and `a ?? new PrismaClient()`. Both checkers run this same file.

## 2. Resolved fields **[V]**

Whole repository, as a normal `analyze` runs. The base counts equal the M2 exit report's 653. Cells show fields resolved out of those unresolved in Base.

| Field | Repository | Unresolved | TS6 = TS7.1 | Oxc rules |
|---|---|---|---|---|
| `orm_site.model` | codu | 50 | 28 | 0 |
| | skateshop | 563 | 510 | 510 |
| `orm_site.orm` | sea-notes | 10 | 10 | 10 |
| | ecom | 22 | 19 | 6 |
| | chadnext | 4 | 0 | 4 |
| `outbound_call.package` | codu | 2 | 0 | 0 |
| | sea-notes | 2 | 2 | 2 |
| **Total** | | **653** | **569 (87%)** | **532 (81%)** |

- Outside these classes, TS6 filled 367 of 20,277 `call_edge.target` fields, 0 of 62 imports and 0 of 2 environment keys. TS7.1 was not asked these.
- What the checkers leave on codu is `ctx.db` from tRPC, whose types come from packages that are not installed. chadnext uses Node's `global`, also untyped without `node_modules`. Much of skateshop's remainder is subqueries, aliases and raw SQL with no single table.

### Errors

- **Drizzle fills:** a plain-text check that uses neither resolver (`verify.py`) agrees on 509 of 510 skateshop fills and 28 of 28 codu fills. It cannot read the remaining one, `schema.users` filled as `users`.
- **Prisma fills:** receivers were listed for ecom and sea-notes and all are Prisma clients. There was no independent label check.
- **Tuning labels (codu, sea-notes):** ORM and outbound scores are identical in Base, TS6 and the Oxc rules (ORM precision 117/117, recall 117/121). The filled sites are outside the labelled sample or left out, so **the labels do not measure these fills**. TS6 raises cross-file call-edge recall from 56/60 to 59/60 at precision 59/59.
- ecom's frozen labels were not used: the M2 report scores them once.

## 3. Claim quality **[V]**

Each arm ran the M3 exit path (analyze, evaluate, export, report) with the fills injected by a throwaway patch.

| Repository | Checker fills | Oxc rules |
|---|---|---|
| codu | No change | No change |
| sea-notes | +1 recipient, Resend: correct | +2 recipients at repository scope: Resend correct, AWS **wrong** (OpenAI and Stripe are already in Base, from scripts). At corpus scope +4: Resend and Stripe correct, OpenAI and AWS **wrong** |
| skateshop | No change | 0 to 251 data fields and 0 to 32 data containers; "processes personal data" goes from unknown to true |
| ecom | No change | No change |
| chadnext | No change | ORM sites 4 to 23; 6 fewer questions |

Adding call-edge fills to the M3-class fills changed no evaluated result on any repository (corpus scope).

### Erasure, with a trigger declared

No corpus repository declares an erasure trigger, and requirement 9 stops before reading ORM sites without one. So sea-notes, skateshop and ecom were also run with **synthetic** declarations (`fill-spike/declarations/`).

| Repository | Base | Checker fills | Oxc rules |
|---|---|---|---|
| sea-notes, `erasure_reaches_datastores` | **violated (false for `User`)** | **violated (false for `User`)** | unknown; `User` satisfied |
| skateshop | needs review, 0 containers | the same | unknown, 32 containers listed |
| ecom | violated | the same | the same |

**Why sea-notes is wrong on `main`.** Its client is `globalForPrisma.prisma ?? new PrismaClient()`. When the client is unknown, `orm.rs` emits a site only for method names unique to Prisma, such as `findUnique`. `create`, `update`, `delete`, `upsert`, `findFirst` and `count` are dropped without a trace. The evaluator then sees every operation as resolved with no deletion, although `sqlDatabaseService.ts:93` calls `prisma.user.delete({ where: { id } })`. ecom's result was not checked against its source.

**Why ORM fills rarely matter.** `erasure.rs:423` already treats an unresolved ORM as matching the container. skateshop has no containers at all in Base, so naming its tables has nothing to attach to.

## 4. Reusable parts

`prototypes/static-analysis/methods/e2/fill-spike/`:

| File | Use |
|---|---|
| `run.py` | Ask both checkers and compare their answers |
| `query.cjs`, `host.cjs`, `host7.mjs` | Shared rules and the two hosts |
| `verify.py`, `compare.py` | Text check of Drizzle fills; diff of two evaluation exports |
| `patches/oxc-rules.patch` | The three Oxc rules, against `e72228f`. A measurement, not reviewed product code |
| `patches/inject-fills.patch` | Throwaway injection used for §3 |

The three rules: (1) `pgSchema("s").table(...)` creates a table, as `pgTable` does; (2) `cache ?? new PrismaClient()` is a Prisma client; (3) a class field annotated with one library class is that client.

To re-run the fill counts: emit facts with `e2_emit` into `WORK/x-<repo>` (with a copy of `corpus.json` whose excludes are empty, for repository scope), then run `run.py WORK CORPUS TS6_PACKAGE TS71_PACKAGE REPO...`.

## 5. The two checkers

| | TS 6.0.3 on Node | TS 7.1.1-rc |
|---|---|---|
| Runtime dependency | Node (108 MB here) and `typescript.js` (8.7 MB) | One native binary (25 MB) |
| Wall time per repository, cold process | 0.6–3.7 s, all classes | 0.1–0.5 s, M3 classes only |
| Licence | Apache-2.0 | Apache-2.0 |
| Status on npm, 2026-12-15 | Superseded major | Release candidate; `latest` is 7.0.2 |
| `baseUrl` in a tsconfig | Works | **Removed** |

- The times are not like for like: TS6 also answered the call edges.
- **`baseUrl`:** with ecom's tsconfig unchanged, TS7.1 missed 97 of the 113 fills TS6 made at corpus scope. The host has to rewrite `baseUrl` into absolute `paths`; after that the answers are equal.
- **Without Node:** this spike drove TS7.1 from Node. The earlier C7 spike drove the same compiler from Go for symbol and module queries. A native host for these rules was not built. It needs the internal RPCs and the binary AST format, which may change between releases.

## 6. Limits and risks

- **Scope.** A checker reads files the trusted analysis scope excludes. Under the corpus lock, ecom's client file (`database.config.ts`) is excluded by the `*.config.ts` pattern, and the checkers still used it. An integration must bind the checker's file access to the scope.
- **Cache and basis.** Injected fills did not change the evaluation basis id. An integration must put the checker and its rules into the extractor version.
- **Rule 3 can name the wrong recipient.** sea-notes points its OpenAI and S3 clients at DigitalOcean (`baseURL`, `endpoint`). `main` already reports OpenAI there, from a script. Recipients need a check for an overridden endpoint before rule 3 ships.
- **Rule 2 is a heuristic:** it trusts the right side of `??` when the left is unknown.
- `node_modules` was absent, as the extractor requires. Installed types might fill more, but that was not measured.
- Two fill runs on skateshop failed while other analyses ran beside them; Opengrep has a 600 s limit. The run alone passed. Load is the likely cause.
- The rules were extended after reading the unresolved sites in this corpus, so the rates are optimistic for other code.

## 7. Recommendation **[P]**

1. Fix the false violation first: rule 2, and emit a site with `orm: unresolved` for `create`, `update`, `delete` and `upsert` on a known model, so that a missed client gives "needs review" and not "violated".
2. Add rule 1 (Drizzle `pgSchema`).
3. Add rule 3 together with an endpoint-override check on recipients.
4. Keep the fill-unresolved interface of decision 0015 unbuilt. Reconsider TS7.1 when it is stable and a real subject still has unresolved fields that change a result.

This stays within decision 0015 §2, so no new decision record is proposed.

## 8. Remaining uncertainty

- Whether an unseen repository has the same pattern: missing facts mattering more than unresolved fields.
- The false-positive rate of emitting `delete` on an unknown receiver (item 1).
- The cost of a Rust host for TS7.1.
