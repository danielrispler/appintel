# Ship

How a pull request is merged in this repo. Read by `ship-it`.

## Checks

None. The repo has no CI workflows and no local check command, so there is nothing to run or wait on. Do not start `gh pr checks --watch`. Revisit this section when CI is added.

## Merge method

Squash, and delete the branch: `gh pr merge <n> --squash --delete-branch`.

## Stacked PRs and worktrees

Neither is used. Each PR is one branch off `main`, worked in the main checkout.

## After the merge

1. The issue closes through `Closes #<n>` in the PR body. If the PR body lacked it, close the issue by hand as in [issue-tracker.md](issue-tracker.md).
2. `git switch main && git pull`.
