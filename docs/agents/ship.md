# Ship

Read by the `ship-it` skill from dsh (named so because Claude Code's own `/ship` took the name `ship`). plotkeeper's merge procedure is "Merge procedure" in [issue-tracker.md](issue-tracker.md#merge-procedure); follow it in full. It covers:

- **Checks:** (trial line of #1630) the PR's own CI; its Mac checks ran locally (`AGENTS.md`, "Checks").
- **Merge method:** squash, keeping the remote branch until the end.
- **Stacked PRs and worktrees:** retarget first; rebase only a branch no worktree holds.
- **After the merge:** `wayfinder-startup --done <issue>` (or a Release PR's worktree and branch removal), the remote branch deleted, `git pull --ff-only` in the main checkout, and the rebuild notice.
