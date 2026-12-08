# Planning status

Updated 2026-12-08.

## Phase

Architecture and product definition. No product code. Implementation needs the user's explicit approval after the planning destination is reached.

## Where we are

Wayfinder, "chart the map", step 1: naming the destination. The first round of destination questions has been put to the user and is unanswered. No map and no tickets exist yet.

## Done so far

- Repo initialised (`git init`, branch `main`, nothing committed).
- Both original reports preserved under `docs/research/original-reports/` and digested in `docs/research/market/original-reports-digest.md`.
- `docs/INDEX.md`, `AGENTS.md`, `CLAUDE.md` created.
- Tracker decided (user, 2026-12-08): GitHub Issues. Public repo `danielrispler/appintel` created and set as `origin`; nothing pushed. The five triage labels exist there.
- Engineering-skill configuration written: `docs/agents/issue-tracker.md`, `docs/agents/triage-labels.md`, `docs/agents/domain.md`, and the `## Agent skills` block in `AGENTS.md`.

## Next

1. Get the user's answers to the destination questions (round 1, below).
2. Grill breadth-first to map the open decisions.
3. Create the map and the first tickets as GitHub issues (see `docs/agents/issue-tracker.md`), then start the research tickets.

## Open questions with the user (round 1)

1. Is the destination a PoC-first specification, with the long-term architecture kept to a sketch?
2. Is the product direction (application-understanding engine, GDPR first) settled for this effort, with the reports' objections recorded as risks, and what single hypothesis must the PoC prove or kill?
3. Who is the PoC's reader, and what does it hand them?
4. What build capacity should the PoC scope assume?

## Unresolved inputs

- The NotebookLM synthesis mentioned in the brief has not been supplied.
- The GitHub repo is public and empty. Nothing is committed locally. Whether and when to push the planning docs (they would be publicly visible) is the user's call.
