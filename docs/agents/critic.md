# Critic: an outside read of specs and ticket breakdowns

A spec that changes code behaviour moves in this order: grill, draft spec, critic, fixes, veto summary, publish, `/to-tickets`. Then the breakdown goes through the same steps: draft, critic, fixes, the owner's approval, publish. A docs-only or research spec skips the critic and goes from its draft to the veto summary.

- **Critic.** One round, by a fresh-context reviewer. From the repository root run `node scripts/agents/critic.mjs --spec <draft>` (or `--breakdown <file>`, the spec followed by each ticket with its route and blockers). The critic reads the committed tree at HEAD, so commit anything it needs to see first.
  - When the first line names `agy`, Gemini ran read-only in a worktree of HEAD and its findings follow.
  - When it names `claude` (Opus at `high`, because Gemini is under its quota floor or gave no findings; the `why:` line says which), the lines after it are the critic's prompt: spawn a fresh subagent with that model and effort (never a fork, which ignores both) and pass it the prompt.
  - Write the critic's answer to the scratchpad as `critic.md`; the critic changes nothing.
- **Fixes.** Check every finding against the code. Answer each one fixed or rejected, with evidence, and fix the draft. The critic does not run again on the fixes.
- **Veto summary.** Give the owner at most eight lines: the consequential decisions made without them (hard to undo, visible to them, or spending quota) and every rejected finding. Publish only once they pass it.

`scripts/agents/critic.mjs` is copied from plotkeeper's `scripts/agents/delegate.mjs`, critic only. It shares the outside review's parts, as plotkeeper's does: the deny hook (`scripts/review/deny-hook.mjs`), the `agy` arguments, and the quota reading and its floors (`scripts/review/outside-review.mjs`, [outside-review.md](outside-review.md)). The outside review reads code diffs before a PR. The critic reads specs and breakdowns. `routing.json` lists the candidates in order: Gemini `gemini-4-neon-medium` through `agy`, then Opus at `high`. Gemini runs only while at least 50% of its 5-hour window and 10% of its week are left. It runs on the subscription, which `AGENTS.md` allows for development.
