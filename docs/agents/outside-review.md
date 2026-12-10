# Outside review: Gemini reads a risky diff before its PR

`node scripts/review/outside-review.mjs [--force] [--issue <n>] [--model <id>] [--out <folder>]`

Gemini, through `agy`, reads a risky diff once before its pull request is opened (`AGENTS.md`, "Finish with a PR"). The script is ported from plotkeeper's `scripts/review/outside-review.mjs` (2026-12-10), with appintel's own risk triggers.

## What it reviews

It reads HEAD's commits since the merge-base with `origin/main`. It fetches `origin main` first; if the fetch fails, it says so and uses the `origin/main` it already has. Uncommitted changes are not reviewed.

It reviews only when one of these holds:

- **A serde type changed.** A changed line falls inside a struct or enum that derives `Serialize` or `Deserialize`, in a `.rs` file outside a `tests/` folder. The script reads the whole type in the file after the change, not just the changed lines. These are the stored and wire types: `crates/model`, `crates/store`, `crates/export`, and also the runtime's configuration and the Opengrep output the engine parses. The script reads the text, not the grammar, so it misses a type that implements serde by hand or gets its derive from a macro.
- **A store migration changed.** Any file under `crates/store/migrations/` was added, edited, deleted or renamed.
- **The redaction crate changed.** Any file under `crates/redact/`, the vendored gitleaks rules included.
- **The trust boundary changed** (`docs/architecture/threat-model.md`). This means `crates/appintel/src/repository.rs`, which reads the analysed repository's git configuration; `crates/engine/src/`, the adapter that runs Opengrep under the sandbox and parses its output; and `crates/runtime/src/sandbox.rs`, the sandbox itself.
- **The branch's issue is a spec**, meaning it has sub-issues. The issue is `--issue <n>`, or else the number in an `issue-<n>-<slug>` branch name. Without either, GitHub is not asked. The script asks `gh` only when nothing else matched.

`--force` reviews any diff, but it still respects the quota floor. Any other diff prints `skipped: no risk match`. If a risky path above moves, update `RISKY` in the script.

## How it runs

The review is one `agy -p` run with `gemini-4-neon-medium` (`--model` names another), cut at 15 minutes. It runs in a throwaway folder that holds a detached worktree of HEAD, the diff and the file lists. `scripts/review/deny-hook.mjs` denies every tool except a read inside that folder and `finish`, the tool through which `agy --json-schema` hands over its answer. Afterwards the script checks that the throwaway tree and the reviewed checkout are unchanged, warns if either changed, and removes the tree. If it is killed mid-review, it ends `agy` and removes the tree first.

The review has one round. The fixes for its findings get no second review.

## Verdict

The first line of output is the verdict:

- `reviewed: <n> findings (<model>; <why>)`. It is followed by the findings' JSON file (in `--out`, else the system's temp folder) and a `cost:` line with the minutes, the tokens and the Gemini quota left before and after.
- `skipped: <reason>`: no risk match, or no change since the merge-base.
- `review unavailable: <reason>`: `agy` is not installed, the review hit the 15-minute cut, the quota is used up or under its floor, or `agy` failed. Whatever the reason, the script exits 0. Only a wrong option exits 2, before any review runs.

## Quota

Before it runs, the script reads Gemini's quota (`agy -p /usage`). If a window is under its floor, or there is no reading, it prints one of these and runs no review:

- `review unavailable: the Gemini quota is under its floor (<window> <n>% left, floor <m>%)`
- `review unavailable: the Gemini quota could not be read`

The floors are `FLOORS` in `outside-review.mjs`: 50% of the 5-hour window and 10% of the week. `scripts/agents/critic.mjs` imports them, along with the deny hook set-up, the `agy` arguments and the quota reading.

## Log

Every run appends one line to `local-evidence/outside-review/runs.jsonl` in the main checkout, whatever its verdict. The line holds the time, branch, head, base, model, round, verdict, why it ran, findings, tokens, seconds, and the quota before and after. A reviewed run also keeps its findings file beside the log. The script writes the log only where git ignores `local-evidence/` (`.gitignore`, or `.git/info/exclude` on a branch without that line). If the log cannot be written, nothing else changes.

## Running it on another checkout

The script works on the checkout it is started in (its working directory), wherever the script itself lives. It finds the deny hook next to itself. For example, from a checkout of a spec's integration branch:

```sh
cd <checkout> && node <path-to>/scripts/review/outside-review.mjs --issue <spec> --out <scratchpad>
```

## Tests

`node --test scripts/review/*.test.mjs` (Node 22 does not take a folder after `--test`). The tests cover the decision, the options, the `agy` arguments, the verdicts and the hook, and run the script in a scratch repository with a stand-in `agy` and `gh`. They never run the real `agy`.
