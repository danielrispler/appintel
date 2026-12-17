# Restart guide

**AppIntel is on HOLD since 2026-12-17, by the owner's decision.** Development is paused, not abandoned. No ticket starts until the owner lifts the hold. Every decision and open ticket stays as it is.

This guide is a snapshot of that day. GitHub Issues and `docs/decisions/` win where they differ.

## 1. Where the project stands

`main` holds a working, deterministic-only CLI. On 2026-12-17, `cargo test --workspace` on `b650c59` gave 590 passed, 0 failed and 15 ignored (they need the real Opengrep or the development corpus). There is no AI layer, no API client and no CI.

| Milestone | State | Record |
|---|---|---|
| M1 Walking skeleton (#96) | Done | [status.md](status.md) |
| M2 Deterministic layer (#110) | Done | [m2-exit-report.md](m2-exit-report.md) |
| M3 Knowledge and evaluation core (#111) | Done | [m3-exit-report.md](m3-exit-report.md) |
| M0 Evaluation dataset (#112) | Done, `dataset-v1` frozen | below |
| M4 AI layer (#113, spec #206) | Planned and ticketed, no code written | section 2 |
| M5 Workflows (#113) | No spec, no tickets | section 2 |
| M6 Evaluation and demonstration (#113) | No spec, no tickets | section 2 |

**Frozen dataset.** The owner supplied these SHA-256 hashes; no product session has checked them.

| Commitment | SHA-256 |
|---|---|
| Encrypted archive | `0c949e734848b256a3861be2a748506893abaa59e5dc62ce315fc790f6d43e2f` |
| `MANIFEST` | `5715212835b9cec918868af9fa23d8e2fd0d7663a641e011216c883a919e5b48` |

- The dataset stays off-limits to product work until final scoring (decision 0016 §2), also during the hold.
- The dataset has no remote copy. **Owner:** keep the encrypted archive, the `age` identity, its backup and the passphrase. If they are lost, M6 needs a new dataset.

## 2. What remains

### M4: 28 open tickets

Each ticket carries its route and acceptance criteria. GitHub holds the blocking links.

| Ticket | Work | Blocked by |
|---|---|---|
| #207 | Engine tools as a parameter; the run recorded last | none |
| #208 | Mark ambiguous hosts; give log calls an extent | none |
| #209 | Egress guard | none |
| #210 | Trusted settings for AI runs | none |
| #211 | Store investigations as they happen | none |
| #219 | Sealed set for the path check | none |
| #229 | **Owner:** confirm the pinned model ID | none |
| #212 | Read tools and `appintel tool` | #208, #209, #210 |
| #213 | AI switch and transport seam | #207, #210 |
| #214 | First investigation, with a scripted model | #211, #212, #213 |
| #215 | Spending cap | #214 |
| #216 | Reuse investigations | #214 |
| #217 | Messages API client | #215 |
| #218 | Flows investigation | #214 |
| #220 | Path check and its gate | #219 |
| #221 | Flows into logs reach requirement 12 | #218 |
| #222 | Flow standings from the path check | #220, #221 |
| #223 | Data-inventory investigation | #214 |
| #224 | Statements from supplied documents | #223 |
| #225 | Follow-up round | #214 |
| #226 | AI claims in both exports | #218, #223 |
| #227 | `appintel explain` | #215, #216 |
| #228 | Proposals through `appintel tool`; subscription script | #218, #223 |
| #230 | Tune and freeze the prompts | #222, #224, #225, #228, #229 |
| #193 | Flow-recall measurement | #230 |
| #231 | **Owner:** decide on the paid stage | #193 |
| #232 | Paid stage on D's client, only if approved | #216, #217, #231 |
| #233 | Exit check | #217, #226, #227, #231 |

### M5 and M6

- **M5:** task analysis with plans, change verification with working states, the harness for baselines A and C, and the C_api arm. It also adds the switch that turns investigation reuse off.
- **M6:** stage 0, then paid stages 1 to 4, then the recorded demonstration. It cannot start until #193 is final, which needs D's own paid run.
- Each needs its own grilling, spec and tickets. Scope: [poc-scope.md](../product/poc-scope.md) §6.

### Other open issues

- **#200:** read nested Prisma deletes on their own model. They give needs review today.
- **#168:** what could make requirement 9's processor row satisfied. It is labelled `needs-info`.
- **#113** is the parent for M4 to M6, **#206** is the M4 spec, and **#1** is the planning map.

### Blockers

- **The hold itself.** No technical blocker stops #207 to #211 or #219.
- **The owner's input:** #229 before the prompt freeze, #231 before any paid call.

## 3. M4 decisions

### Agreed (decision 0018, spec #206)

- M4 is the AI layer of `analyze` only.
- Four objectives: application understanding, data inventory, flows, open questions.
- AI conclusions stay proposed and change no result unless a non-AI check supports them.
- A path check may raise an AI-found flow to supported, if it passes its own gate.
- Flows reach one requirement check: no personal data in logs (requirement 12).
- Sinks are ranked by risk and investigated in groups. A claim covers only the sinks it cites.
- An egress guard runs last on every request and exempts no host.
- The cap is $4 per run by default, in trusted configuration. A repository can only lower it.
- One model for every objective. The product calls Claude with an API key only.
- Subscription results are preliminary and never stand for D's performance.

**Settled later, in the tickets and not in the text of #206:**
- A flow supported only by an Opengrep trace gives needs review (#221, and the GDPR pack).
- The public hosts whose `@` URLs may be sent (#209).
- The closed list of reformatting and protecting operations (#220).
- A sealed set that falls short counts as a failed gate (#219).

### Unresolved

| Question | Settled by |
|---|---|
| Which model ID does the private MANIFEST pin? `claude-sonnet-5-5` is an assumption | Owner, #229 |
| Does the path check pass its gate? If not, M4 goes on without it | #220 |
| Do investigations make up for the low flow recall? | #193, then #232 |
| What does an investigation really cost? $1.18 is E5's preliminary upper bound | #193, #232 |
| Is the paid stage approved, and for how much? | Owner, #231 |
| How is the cap shared between objectives? 15, 15, 45 and 25% to start with | #230 |

## 4. Limits, risks and deferred work

**Risks**
- **Low dataflow recall is the main PoC risk.** Opengrep credits 1 of 53 labelled flows on three development repositories. Two attempts to raise it were no-gos (#108, #190), and Opengrep experiments have stopped.
- **The budget is thin.** About $78 in total pays for roughly two to four investigations per application analysis. It is a ceiling, not an authorisation.
- **The path check's gate is a screen.** 0 false confirmations on 20 negatives still allows a true rate near 14%.
- **Time.** Model IDs, prices, the provider's API and the GDPR catalogue's retrieval dates will age. Check them on restart, before #217 and #230.

**Limits today**
- TypeScript on macOS only. `analyze` without `--deterministic-only` stops with an error.
- Redaction is best-effort and was built for extracted facts, not source text. It misses, for example, `postgres://app:hunter2@localhost:5432/app`. Nothing may be sent to a provider before #209.
- Dotted credentials in a malformed URL can still be stored locally as a host (#202's remainder).
- Values that reach a log through variables or calls are not examined.
- CDK resources are not parsed. More limits: [m3-exit-report.md](m3-exit-report.md) §6 and [cargo-workspace.md](../architecture/cargo-workspace.md).
- The GDPR pack is an unreviewed draft. No legal professional has checked it.

**Deferred or dropped**
- Runtime observation, hosted mode, MCP, Skills, Hooks, CI integration, Linux and Windows are outside the PoC.
- No type checker for now (#109).

## 5. Run and demonstrate the CLI

Checked on 2026-12-17 on a copy of sea-notes. It needs macOS and the Rust toolchain. `init` downloads the pinned Opengrep; analysis makes no AI call.

```sh
cargo build --release -p appintel
BIN="$PWD/target/release/appintel"

cp -R ~/work/appintel-e12-corpus/seanotes /tmp/seanotes-demo
cd /tmp/seanotes-demo

"$BIN" init                              # downloads and verifies Opengrep 2.1.0
"$BIN" analyze --deterministic-only      # about 5 s: 3,531 claims, 5 requirements
"$BIN" analyze --deterministic-only      # under 1 s: everything reused
"$BIN" questions --top 3                 # 90 open questions, ordered by risk
"$BIN" context status                    # where declarations go, and how to approve them
"$BIN" report /tmp/seanotes-report.md    # the Markdown report
"$BIN" export > /tmp/seanotes-model.json
"$BIN" export --format appintel-eval/1 > /tmp/seanotes-eval.json
```

**What to show:**
1. The second run reuses everything.
2. Each result in the report gives its value, its coverage and what was not examined.
3. Most results are unknown or needs review, because nothing is declared. That is intended: AppIntel does not guess.
4. To show a result change, fill in the declarations file that `context status` names, run it again, and add the line it prints to the trusted `config.toml`.

**Good to know:**
- Run it outside Claude Code's Bash sandbox, because AppIntel starts its own.
- Data goes to `~/Library/Application Support/appintel`, whatever `HOME` says. Delete that folder to start clean. It did not exist when the hold began.
- Full check: `scripts/m3-exit-check.sh`. It needs the local folders `~/work/appintel-e12-corpus`, `-gt`, `-tools` and `-tuning`. It was last recorded as passing at M3's exit and was not run again for this guide.

## 6. Local state at the hold

Nothing below was deleted. No pull request is open besides the one that adds this guide.

| Item | What it holds | On GitHub? |
|---|---|---|
| Worktree `sa-arm-e2c7` (`exp/sa-arm-e2c7`) | **Uncommitted:** a changed `run_combination.py`, the untracked `methods/e2/c7/` folder and `tests/c7.py` from the stopped E2 experiment | Commits yes, **uncommitted work no** |
| Worktree `agent-a554ea44a5ea91708` (`exp/investigation-cost-protocol`) | **Uncommitted:** one added line in `frozen.lock.json` (E5) | Commits yes, **uncommitted line no** |
| Worktree `agent-a31a41370c69f96e6` (detached, `50906c0`) | Two early commits for #202; the fix was merged in #203 | No |
| Stash `d566992d` | The owner's M0 documentation edits, merged in reworded form in #204 | No |
| Branches `fix-89`, `fix-90`, `fix-92` | Experiment branches | Yes, under `exp/*` |
| Branches `issue-165-m3-exit-check`, `issue-175-eval-schema`, `m1/97-workspace`, `worktree-agent-a7d6fc70a87567787` | Commits from before the squash merges of M1, M3 and M0; each differs from what was merged | No |
| Branch `worktree-agent-a31a41370c69f96e6` | Nothing beyond `main` | Yes |
| Remote branch `docs/stack-0015` | Merged in #114 | Yes |
| `~/work/appintel-e12-*` | Development corpus, labels, tools and tuning data that the exit checks and M4 need | Outside this repository |

The owner decides what to keep. **Back up the uncommitted work and the `~/work/appintel-e12-*` folders if this machine may change.**

## 7. Recommended sequence

1. **Restart check.** Lift the hold in the documents, run the tests and the demonstration, and read the M4 tickets against decision 0018.
2. **Foundations:** #207 to #211, in parallel worktrees. The order of merging is free.
3. **First investigation:** #212 and #213, then #214. Most later work waits for it, so stop here and look at the result.
4. **Cost and flows:** #215, then #217; also #216, #218, #223 and #225.
5. **Path check:** #219, then #220, at any time. One session builds the set and another builds the check.
6. **The rest of the product:** #221, #222, #224, #226, #227, #228.
7. **Freeze and measure:** #229, #230, #193.
8. **The owner's decision:** #231, then #232 if approved, then #233.
9. **M5, then M6,** each from its own grilling session.

## 8. Prompt for a fresh session

```text
I am lifting the HOLD on AppIntel. Read AGENTS.md, docs/INDEX.md, docs/planning/status.md and docs/planning/resume.md, then decision 0018 and the M4 spec, issue #206.

First do a restart check, and change no product code:
1. Compare resume.md with GitHub (open issues, blocking links, open PRs), git branches, worktrees and stashes, and tell me what changed since the hold.
2. Run `cargo test --workspace` and the demonstration in resume.md section 5.
3. Check from public sources whether the assumed Claude model, its price and the API behaviour that #206 relies on still hold.
4. Remove the HOLD notes from status.md, docs/INDEX.md and the Wayfinder map (#1), and open a docs-only PR.

Then report in a few lines and recommend which of #207 to #211 and #219 to start. Wait for my go before implementing. After it, work one ticket at a time, as AGENTS.md says.

Do not access the private evaluation dataset. Do not make paid API calls. Do not delete uncommitted work. The session that builds #219 must not work on #220.
```
