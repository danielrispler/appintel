# Real-repository scale measurements

Status: draft. Date: 2026-12-08.

Marks: **[V]** verified (command or file given), **[A]** assumption or inference, **[P]** proposal. Nothing here is a vendor claim.

## 1. Question

The storage benchmark (`prototypes/storage-bench/DESIGN.md`, "Datasets") and `storage-architecture-comparison.md` section 1.2 rest on size and history assumptions that nobody has checked. How far do five real repositories support them? What does real history look like, and what does that mean for versioning (a manifest of every unit per commit, or a delta per commit)?

Limit stated up front: no AppIntel analysis exists. A structural graph from Graphify is not the Application Knowledge Model. It has no endpoints with meaning, no fields, no data categories, no claims, no evidence. Counts of entities, claims and evidence in the AKM are therefore bounded by these proxies, not measured. [A]

## 2. Alternatives considered

- Size proxy: `scc` 4.1.0 for lines (chosen); `tokei` (needs a Rust build, no gain); `git ls-files | wc -l` alone (no language split).
- Graph proxy: Graphify `extract --code-only` (chosen, as in `graphify-and-flatgraph-reuse.md`); Joern (JVM, not run). Graphify's output is a code symbol graph; it overcounts relative to an AKM entity set (every local symbol is a node) and undercounts what an AKM adds (fields, data categories, deployments).
- History window: last 2,000 commits reachable from the default-branch head, as specified.

## 3. Repositories and versions

All cloned with `git clone --filter=blob:none`, default branch head checked out, on 2026-12-08. No repository code was run. [V: `data/real/<name>/stats.json`, `head_sha`]

| Name | Repository | Head SHA | Branch | Commits reachable | Window (first to last commit date) |
|---|---|---|---|---|---|
| otel-demo | open-telemetry/opentelemetry-demo | `449b6a4a4761e71848a6e70230a30022c48c7d09` | main | 2,609 | 2023-11-06 to 2026-12-08 |
| microservices-demo | GoogleCloudPlatform/microservices-demo | `cd7185dbb0818991ba8ec452d1770a85e8ad4c9b` | main | 2,701 | 2022-05-13 to 2026-12-08 |
| juice-shop | juice-shop/juice-shop | `bbcf269708853b5b0456566e66f812e9104117cc` | master | 23,964 | 2026-03-13 to 2026-11-28 |
| cal.com | calcom/cal.com | `ae027bb70e694e2d2c44569f398d6cbcee0389b1` | main | 16,517 | 2025-10-25 to 2026-11-13 |
| sentry (the "L" candidate) | getsentry/sentry | `2cefabf104990459009282fd281800bc5586cf82` | master | 117,211 | 2026-11-16 to 2026-12-08 |

Tools [V: `stats.json` `tools`, `.tools/gvenv-freeze.txt`]: Graphify `graphifyy` 0.9.128 (with extras `sql`, `terraform`, `solidity` so those files are parsed (the first run lacked them, SQL, Terraform and Solidity files were then skipped; all numbers here are from the rerun with them); tree-sitter-sql 0.3.13, tree-sitter-hcl 1.2.0, tree-sitter-solidity 1.2.13), Python 3.13.18 for Graphify, scc 4.1.0, Apple git 2.54.0, uv 0.13.13. The windows differ a lot in time span (3 weeks for sentry, 4 years for microservices-demo), which matters for how "a commit" compares across repositories.

Sentry was run in full: Graphify took 103 s, well under the 30-minute cut-off.

## 4. Method

Scripts: `prototypes/storage-bench/realdata/measure.py` and its README (exact commands). [V]

- **Size (A).** Lines by language: `scc` over the checkout. Deployables: counted file names (Dockerfile*, `services:` keys in compose files, `kind: Deployment|StatefulSet|DaemonSet` in non-test YAML, manifest file names). Routes, models, fields and hostnames: regular expressions over tracked non-test files. All of these are grep-level and rough; patterns and caveats are in `stats.json` under `heuristic`.
- **Graph (B).** `env -u ANTHROPIC_API_KEY -u OPENAI_API_KEY -u GEMINI_API_KEY -u GOOGLE_API_KEY GRAPHIFY_BACKEND=none GRAPHIFY_OUT=<dir> /usr/bin/time -l graphify extract . --code-only`, from the clone root, output directory emptied first (cold run). Node `kind` is derived by a heuristic (Graphify has no kind field; see `stats.json` `kind_heuristic`). Edge direction is the arc order of `links`. Edge `file` is the file of the source node. Nodes with no tracked file path (empty, or a non-path value) get the file of an incident edge if one exists, else an empty string; counts are in `stats.json`.
- **History (C).** `git log -n 2000 --topo-order --reverse --no-renames --root --diff-merges=first-parent --name-only`. `files` is the diff against the first parent. Parents outside the window are dropped from `parents`. Merged-in commits per merge: `git rev-list --count M ^M^1` minus one. Mainline commits between fork and merge: `git rev-list --count <merge-base>..M^1`. These two count commits beyond the window too. Share of tracked files uses the file count at head as denominator, which is only approximate for older commits.

## 5. Findings

### 5.1 Size proxies [V: `stats.json` `A_size`]

| | otel-demo | microservices-demo | juice-shop | cal.com | sentry |
|---|---|---|---|---|---|
| Tracked files | 708 | 364 | 1,500 | 7,712 | 23,814 |
| Lines (scc, all languages) | 78k | 26k | 163k | 821k | 4.0M |
| Code lines (scc) | 68.5k | 19.4k | 149k | 731k | 3.33M |
| Main languages (code lines) | JSON 23k, YAML 6.7k, TS 5.2k, C++, Elixir | YAML 7.6k, Go 2.9k | JSON 59k, TS 58k | TS 471k, JSON 196k | Python 1.59M, TS 1.47M |
| Dockerfiles | 31 | 13 | 3 | 2 | 1 |
| Compose services (distinct names, all compose files) | 34 | 0 (no compose) | 6 | 9 | 0 |
| K8s Deployments (YAML) | 0 | 52 | 0 | 0 | 0 |
| Package manifests (not counting root) | 21 (go.mod 3, csproj 2, gradle 3, requirements 5, Gemfile 2, mix, package.json 3, composer, Cargo) | 12 (go.mod 4, requirements 4, package.json 2, csproj, gradle) | 1 | 118 package.json | 11 package.json |
| HTTP route matches (rough) | 15 | 2 | 432 | 261 (175 decorator, 179 tRPC counted separately) | 1,094 (1,058 are Django `path(` calls) |
| gRPC `rpc` definitions | 21 | 66 | 0 | 0 | 0 |
| DB models (rough) | 4 SQL tables, 25 columns | 0 | 21 (Sequelize) | 101 Prisma + 127 SQL tables (SQL migrations repeat tables) | 80 matched, an undercount (see below) |
| Fields (rough) | 25 | 0 | 69 | 1,451 Prisma fields, 856 SQL column lines | 58, an undercount |
| Distinct external hostnames (rough, after noise filter) | 35 | 9 | 153 | 230 | 289 |

Reading notes. Real services: microservices-demo has 13 Dockerfiles (one is a debug variant) and 52 Deployment objects repeated across manifest variants, so roughly a dozen services [A: distinct services not listed]. otel-demo has 31 Dockerfiles, which include test and tooling images, so perhaps 20 services [A: not listed]. juice-shop is one deployable. cal.com has 2 Dockerfiles but 119 `package.json` files (a workspace monorepo); "service" is not defined by anything this method counts. sentry has one Dockerfile (self-hosted) and is a single large deployable with many internal modules. The Sentry model count matches only classes whose base is literally `models.Model` or `Base`, and Sentry uses its own base classes, so 80 is a floor, not a count [A]. The hostname counts include hosts in comments, docs-in-code and strings. The route counts mix frameworks; juice-shop's 432 are Express-style `.get(`/`.post(` calls in test-challenge code as well as real routes [A: not checked per match].

### 5.2 Graphify graph [V: `stats.json` `B_graphify`, `B_graphify_run`]

| | otel-demo | microservices-demo | juice-shop | cal.com | sentry |
|---|---|---|---|---|---|
| Nodes | 8,675 | 5,160 | 5,600 | 37,810 | 206,021 |
| Edges | 13,267 | 8,841 | 11,215 | 106,257 | 654,790 |
| Nodes per code kLOC | 127 | 266 | 38 | 52 | 62 |
| Edges per code kLOC | 194 | 456 | 75 | 145 | 197 |
| Files with at least one node | 484 | 186 | 805 | 6,066 | 20,298 |
| Nodes per file (files with nodes): mean / median / p95 / max | 17.9 / 6 / 55 / 450 | 27.7 / 11 / 107 / 274 | 7.0 / 3 / 21 / 371 | 6.2 / 3 / 17 / 3,361 | 10.2 / 5 / 38 / 394 |
| Edges per file (by source node file): mean / median / p95 / max | 28.3 / 8 / 95 / 715 | 49.7 / 17 / 285 / 617 | 15.1 / 8 / 47 / 370 | 18.9 / 10 / 58 / 8,844 | 34.1 / 14 / 128 / 1,704 |
| `graph.json` size | 6.9 MB | 4.5 MB | 5.1 MB | 50 MB | 307 MB |
| Output dir size (incl. cache) | 15.9 MB | 10.5 MB | 8.4 MB | 64 MB | 705 MB |
| Run time (cold) | 2.2 s | 1.5 s | 2.9 s | 23.8 s | 103 s |
| Peak memory (max RSS / peak footprint) | 123 / 100 MB | 98 / 80 MB | 140 / 94 MB | 789 / 419 MB | 1,796 / 1,758 MB |

Nodes by kind (heuristic kinds): `symbol` (classes, types, variables and other named declarations) is the largest group everywhere (sentry 68k, cal.com 19k), then `function` and `method`. `rationale` nodes (extracted docstrings and comments) are 17k of sentry's nodes. `file` nodes are 13k in sentry and 3.7k in cal.com. Edge relations: `contains`, `calls`, `imports` / `imports_from`, `references`, `method`, `uses`, `inherits`. In cal.com the SQL extractor added 76 `reads_from`, 42 `writes_to`, 393 `indexes`, 39 `triggers`. Full tables are in each `stats.json`. Graphify's `graph.json` is flagged undirected; the converted files use arc order. No hyperedges were produced in any run.

Gaps in the graph: Graphify reported files with no symbols (49 in otel-demo, 834 in cal.com, 1,994 in sentry; mostly tests, configs, `.d.ts`) and a few syntax-error regions (4 in cal.com, 6 in sentry). 33 sentry and 25 cal.com nodes carry a `source_file` that is not a tracked path (for example package names); 16,143 sentry nodes and 2,390 cal.com nodes had no file of their own and received one from an incident edge; 15 cal.com nodes stayed empty. Graphify also dropped one sentry node because two files minted the same id (`type_loader_sentry`). [V: stderr in `stats.json`] This confirms the id-collision limit already recorded in `graphify-and-flatgraph-reuse.md`.

### 5.3 History [V: `stats.json` `C_history`]

| | otel-demo | microservices-demo | juice-shop | cal.com | sentry |
|---|---|---|---|---|---|
| Commits in window | 2,000 | 2,000 | 2,000 | 2,000 | 2,000 |
| Merge commits (share) | 1 (0.05%) | 0 | 92 (4.6%) | 0 | 39 (1.95%) |
| Octopus merges | 0 | 0 | 0 | 0 | 0 |
| Commits merged in per merge: median / p95 / max | 2 / 2 / 2 | n/a | 2 / 102 / 513 | n/a | 1 / 1 / 1 |
| Mainline commits between fork and merge: median / p95 / max | 0 / 0 / 0 | n/a | 11.5 / 765 / 1,088 | n/a | 1 / 12 / 159 |
| Subjects ending in `(#NNN)` (squash signature) | 99.8% | 99.0% | 0.05% | 95.6% | 95.7% |
| Files changed vs first parent: mean / median / p95 / max | 3.8 / 2 / 10 / 129 | 3.0 / 2 / 8 / 79 | 3.6 / 1 / 9 / 391 | 11.2 / 2 / 36 / 4,302 | 9.3 / 3 / 19 / 4,798 |
| As share of tracked files: mean / median / p95 / max | 0.50% / 0.28% / 1.4% / 18% | 0.8% / 0.55% / 2.2% / 22% | 0.2% / 0.07% / 0.6% / 26% | 0.1% / 0.03% / 0.5% / 56% | 0.04% / 0.013% / 0.08% / 20% |
| Commits touching more than 1% of files | 8.1% | 27.8% | 3.1% | 1.65% | 0.15% |
| Commits touching more than 10% of files | 0.3% | 0.25% | 0.2% | 0.05% | 0.05% |
| Distinct files touched in window | 1,245 | 393 | 1,358 | 8,833 | 9,653 |
| Delta rows (sum of files changed) | 7,526 | 6,018 | 7,112 | 22,323 | 18,606 |
| Manifest rows (2,000 x tracked files at head) | 1.4M | 0.73M | 3.0M | 15.4M | 47.6M |
| Manifest rows over delta rows | 188x | 121x | 422x | 691x | 2,560x |

The sentry mean share is computed as 9.3 files over 23,814 tracked files; the raw file rounds the per-commit mean to 0.0 at three decimals. Median and p95 are as recorded.

Findings:

- **Merges are rare in four of five histories, and the DAG is nearly a line.** Squash or rebase merging is the norm: at least 95% of commits in otel-demo, microservices-demo, cal.com and sentry end with a pull-request number, and merge commits are 0% to 2%. Squash merging hides every feature branch, so branch length cannot be recovered for those repositories. [V] The only repository with real branching in its window is juice-shop (4.6% merges, no squash signature). Its merges are lumpy: half merge 2 commits or fewer, but p95 merges 102 and the largest 513, with the mainline moving 11 commits (median) to 765 (p95) while the side branch lived. That pattern looks like long-lived branches merged into master, not short feature branches [A: not inspected branch by branch].
- **Commits are small in absolute terms and the tail is heavy.** Median 1 to 3 files changed, mean 3 to 11, p95 8 to 36, in repositories whose size differs by a factor of 30. Maximum is 79 to 4,798 files (a rename, a vendor bump or a format sweep). Share of tracked files therefore falls with repository size: about 0.5% mean in the three small repositories and under 0.1% in cal.com and sentry. [V]
- **Commits touching more than 10% of files are about 0.05% to 0.3%** (1 to 6 in 2,000). More than 1% is rare in large repositories (1.65%, 0.15%) and common in small ones (8% to 28%), because 1% of 364 files is 4 files. [V]
- **A merge commit's diff against its first parent is as large as the branch it merges.** In juice-shop the 92 merges have mean 23, median 2, p95 87, max 391 files against the first parent. Non-merge commits there average 2.6. [V]
- **The window's span is not comparable.** Sentry's 2,000 commits cover 22 days; microservices-demo's cover 4.5 years. The count of commits is comparable, the amount of calendar churn is not.

## 6. Assumptions against observations

"Holds" means the observed range overlaps or brackets the assumed range. Proxies are structural, so most rows concern an upper bound for the AKM, not the AKM itself. Repository mapping [A]: S ↔ microservices-demo, otel-demo, juice-shop; M ↔ cal.com; L ↔ sentry (3.3M code lines, below the assumed 5M).

### 6.1 `storage-architecture-comparison.md` section 1.2

| Item | Assumed (S / M / L) | Observed proxy (S / M / L) | Verdict |
|---|---|---|---|
| Size basis | 50k / 500k / 5M LOC | S: 19k to 149k code lines. M: cal.com 731k. L: sentry 3.3M | Holds in order of magnitude. L is 0.66 of the assumed LOC. |
| Entities | 1k-5k / 10k-50k / 100k-500k | Graphify nodes: 5.2k to 8.7k / 37.8k / 206k | Structural nodes alone fill or exceed the upper end at S, the middle of the range at M and L. Graphify nodes include every local symbol and docstring, so the AKM entity set should be smaller, but the AKM adds fields and data categories that the graph lacks. **Cannot be judged from these proxies**; the range is plausible as an upper bound. |
| Relations | 5k-30k / 50k-500k / 0.5M-5M | Graphify edges: 8.8k to 13.3k / 106k / 655k | Holds at all three sizes, in the lower half of each range. |
| Claims | 2k-20k / 20k-200k / 0.2M-2M | Not measurable. Bounded by edges: 9k-13k / 106k / 655k, if one claim per edge | Cannot be judged. The assumption that claims are fewer than relations is not tested. |
| Evidence items | 5k-50k / 50k-1M / 1M-10M | Not measurable. Graphify keeps one location per edge (plus `also_seen`) | Cannot be judged. |
| Versions kept | 10-100 / 100-1,000 / 1,000+ | Windows of 2,000 commits are available in all five. 2,000 commits span 22 days (sentry), 1 year (cal.com), 3 years (otel-demo) and 4.5 years (microservices-demo) | A choice, not a measurement. 1,000+ is a reachable count for any active repository. |
| Rows with validity after N commits: 1 to 3 times the snapshot | 1-3x | Distinct files touched in 2,000 commits: 0.4x to 1.8x of tracked files (otel-demo 1.8x, microservices-demo 1.1x, juice-shop 0.9x, cal.com 1.1x, sentry 0.4x). Sum of changed files over 2,000 commits: 10x to 15x tracked files at S (otel 10.6x, microservices 16.5x, juice 4.7x), 2.9x at cal.com, 0.8x at sentry. | Holds for validity ranges per unit if a unit is a file and a row changes only when its file changes: the number of new row versions over 2,000 commits is 1x to 16x the snapshot, highest in the small repositories. Over 1,000 commits it would be about half. Holds, with small repositories above the stated 3x. |

### 6.2 DESIGN.md dataset table

| Item | Assumed (S / M / L) | Observed | Verdict |
|---|---|---|---|
| Repositories | 1 / 3 / 10 | Not measured | Cannot be judged. |
| Services | 5 / 30 / 150 | microservices-demo about a dozen (13 Dockerfiles), otel-demo up to about 20 (31 Dockerfiles), juice-shop 1; cal.com 2 Dockerfiles and 119 package.json files; sentry 1 Dockerfile | S holds in order of magnitude (5 to about 20). M and L cannot be judged: the count depends on what a "service" is, and the two big repositories are one or two deployables. 150 services would be several repositories, not one. |
| File units | 500 / 5,000 / 50,000 | Tracked files 364 to 1,500 / 7,712 / 23,814; files with graph nodes 186 to 805 / 6,066 / 20,298 | S holds. M holds (1.2x to 1.5x of the assumed 5,000). L is high by about 2x for a 3.3M-line repository; about 36k tracked files if scaled to 5M lines [A]. Per-file sizes are heavy-tailed (section 5.2), so units are not uniform. |
| Flow units | 200 / 2,000 / 20,000 | Not measurable | Cannot be judged. No flow extractor was run. |
| Entities | 5k / 50k / 500k | Graph nodes 5.2k to 8.7k / 37.8k / 206k | S holds. M holds (0.76x). L is high by 2.4x against 3.3M lines, about 1.6x if scaled to 5M [A]. As an AKM count, cannot be judged. |
| Relation claims at one commit | 30k / 300k / 3M | Graph edges 8.8k to 13.3k / 106k / 655k | Too high by about 2x to 3x at S, 3x at M, 4.6x at L (3.1x scaled to 5M lines). The real graphs would need claims beyond edges (data-flow, cross-service) to fill this; those are not in the proxy. |
| Attribute claims | 10k / 100k / 1M | Not measurable. A rough bound: Prisma fields 1,451 and SQL columns 856 in cal.com; no counts for the others | Cannot be judged. |
| Evidence per claim | 1-4, mean 2 | Graphify: one location per edge, extra sightings in `also_seen` | Cannot be judged. |
| Commits | 100 / 1,000 / 1,000 | 2,000-commit windows are available | A choice. Real windows cover up to 2,000 without change in character. |
| File units changed per commit | about 1% | Mean 0.004% to 0.8%, median 0.013% to 0.55%; absolute mean 3 to 11, median 1 to 3, p95 8 to 36 | Too high for M and L (1% of 5,000 is 50 files against a real mean of 11 and median of 2; 1% of 50,000 is 500 against a mean of 9 and a median of 3). About right for S (1% of 500 is 5; real mean 3 to 4). Absolute counts are stable across repository size, so model the count (median 2, mean 3 to 11, p95 about 10 to 36, rare commits of hundreds to thousands), not a percentage. |
| History DAG | main line, feature branches of 1-10 commits merged with two-parent merges, two long-lived branches | 0 to 2% merges in four of five; one at 4.6% with long, uneven branches | Too merge-heavy as the default shape. Real GitHub histories are squash-style and nearly linear. Branches of 1 to 10 commits are not visible at all in squash repositories. Keep merge-heavy DAGs as a stress case, not the baseline. |
| About 2% contradicting, about 5% retracted | | Not measurable | Cannot be judged. |

## 7. What this implies for versioning

Computed from 5.3. [V for the numbers, A for the inference]

- A per-commit manifest (one row per commit per unit) would hold 0.7M to 47.6M rows over 2,000 commits. A delta per commit would hold 6k to 22k. The ratio is 120x to 2,560x, growing with repository size, because commits change about the same absolute number of files whatever the repository size. For DESIGN's M (1,000 commits, 5,000 units) the manifest is 5M rows against about 11k delta rows at the observed cal.com rate. For L the manifest is 50M rows. A manifest only becomes cheap if it shares structure across commits (a tree, as Git does) instead of listing every unit per commit. [A]
- With linear history, a snapshot read from deltas walks up to N ancestors. Checkpoints every K commits bound the walk. A delta store also needs a rule for merges: the diff of a merge against its first parent is as large as the merged branch (juice-shop: mean 23, max 391 files), and the second parent's view cannot be read from first-parent deltas alone. In four of five repositories this applies to under 2% of commits. [A]
- Whole-commit rewrites exist (a 4,300 to 4,800 file commit in cal.com and sentry, 56% of cal.com's files). They are 0.05% of commits but dominate the sum for cal.com: one commit is 19% of its 22,323 delta rows. A delta format must tolerate this and not assume 1% per commit. [V for the figure: 4,302 of 22,323; A for the inference]
- Branch shapes cannot be recovered for squash workflows, so history benchmarks that need real branches need either a repository with merge commits (juice-shop, with 92) or synthetic ones. Real data cannot supply "feature branches of 1 to 10 commits merged back" from these five repositories.

## 8. Limits and risks

- Graphify's graph is a code symbol graph. It is not the AKM and says nothing about claims, evidence, data categories, or flow units. Entity and claim counts above are bounds, not measurements.
- Graphify was run with a single configuration. It reports files it cannot parse (for example 834 in cal.com); the node counts are lower bounds on a full parse. Node ids are lossy and one id collision was observed in sentry (section 5.2).
- The route, model, field and hostname counts are grep-level. The Sentry model count is known to be an undercount. juice-shop routes include non-production challenge code. No match was reviewed by hand.
- Service counts depend on what is counted (Dockerfiles, compose services, Deployments, manifests). They disagree with each other (cal.com: 2, 9, 0, 119).
- Five repositories, one language mix each, three of them demo applications. No security-sensitive production monolith with a long-lived release branching model other than juice-shop. Results should not be generalised to enterprise repositories with merge-commit workflows.
- The share-of-files denominators use the head file count, which overstates the denominator for older commits in a growing repository.
- "Last 2,000 commits" starts from the head at the time of measurement; a re-run on a later head gives different numbers.
- Peak memory is the OS's maximum resident set size from `/usr/bin/time -l` on macOS arm64; Linux numbers will differ.
- Network: Graphify was run with no API keys in its environment and `GRAPHIFY_BACKEND=none`, with `--code-only`. Network traffic was not monitored, so "no outbound call" is inferred from configuration and from Graphify's source reading in `graphify-and-flatgraph-reuse.md`, not observed. [A]

## 9. Evidence

- `prototypes/storage-bench/realdata/measure.py` and `README.md` (not committed here).
- `prototypes/storage-bench/data/real/<name>/stats.json`, `commits.jsonl`, `nodes.jsonl`, `edges.jsonl` for the five names (untracked).
- `prototypes/storage-bench/data/graphify-out/<name>/graph.json` (raw Graphify output, untracked).
- `prototypes/storage-bench/.tools/gvenv-freeze.txt` (pinned Python packages).
- Validation run by `measure.py`: JSONL parses, node ids unique, every edge endpoint is a node, every in-window parent precedes its child. Result `ok` in all five `stats.json` (`validation`).

## 10. Recommendation [P]

1. Treat the section 1.2 ranges for entities and relations as upper bounds at S and M and in range at L; keep them, mark them "structural proxy supports, AKM unmeasured".
2. In DESIGN.md, lower relation claims at one commit to about 15k / 100k / 650k for a structural-only dataset (observed graph edges), and keep the current figures only as a stress size; or state that the extra claims come from flows, which no proxy covers.
3. Replace "about 1% of file units changed per commit" with a count model: median 2, mean about 5 to 10, p95 about 10 to 40, plus rare commits that touch hundreds to thousands, drawn per commit independent of repository size.
4. Make a near-linear DAG with under 2% merges the baseline history. Keep the merge-heavy DAG as a named stress case. Use juice-shop's real merges for the one branchy real dataset.
5. Compare the manifest-per-commit design only with tree-sharing, or drop it; a flat commits-times-units manifest is 120x to 2,560x the delta size on real data.
6. Keep dataset `R` from cal.com (37.8k nodes, 106k edges, 2,000 commits, no merges) as the M-size real dataset and sentry as the L-size one; use juice-shop for merge handling; the two demos for S.

## 11. Remaining uncertainty

- How many AKM entities, claims and evidence items a real analysis yields per repository. Needs the first extractor, or a Joern run.
- Whether Graphify's per-file node counts (heavy tail, max 3,361 nodes in one file) change which unit size the benchmark should use.
- A better service count (Compose plus Deployment plus workspace analysis) for cal.com and sentry.
- Real branching shape beyond one repository: a project with merge-commit workflow and short branches (for example a Linux subsystem tree) was not measured.
- Whether the cal.com 4,302-file commit is a single bulk change or a rename sweep; not inspected.
