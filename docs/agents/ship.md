# Ship

How a pull request is merged in this repo. Read by `ship-it`.

## Checks

None. The repo has no CI workflows and no local check command, so there is nothing to run or wait on. Do not start `gh pr checks --watch`. Revisit this section when CI is added.

## Merge method

Squash, and delete the branch: `gh pr merge <n> --squash --delete-branch`.

## Stacked PRs and worktrees

No stacked PRs: each PR is one branch off `main`. Each implementation has its own worktree under `.claude/worktrees/` (`AGENTS.md`, "Worktrees"), and the main checkout stays on `main`.

Cleanup removes, with `git worktree remove` (never `--force`):

1. the merged PR's worktree;
2. every other worktree under `.claude/worktrees/` whose branch has a merged PR (`gh pr list --head <branch> --state merged`), then its local branch.

A worktree with uncommitted changes is kept and named in the report. Worktrees whose branches have no merged PR (open work, `exp/*` experiments) stay.

## After the merge

1. The issue closes through `Closes #<n>` in the PR body. If the PR body lacked it, close the issue by hand as in [issue-tracker.md](issue-tracker.md).
2. Pull `main` in the main checkout (the first row of `git worktree list`): `git -C <main checkout> pull`.
