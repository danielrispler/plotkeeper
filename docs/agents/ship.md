# Ship

Read by the `ship-it` skill from dsh (named so because Claude Code's own `/ship` took the name `ship`). plotkeeper's merge procedure is "Merge procedure" in [issue-tracker.md](issue-tracker.md#merge-procedure); follow it in full. It covers:

- **Checks:** the PR's own CI, which runs everything; the fast lane (`npm run check:fast`) ran on its author's Mac before it (`AGENTS.md`, "Checks"). A Release PR ran `npm run check`.
- **Merge method:** squash, keeping the remote branch until the end.
- **Stacked PRs and worktrees:** retarget first; rebase only a branch no worktree holds.
- **After the merge:** `wayfinder-startup --done <issue>` (or removing the worktree and branch of a Release PR or a spec by hand), the remote branch deleted, `git pull --ff-only` in the main checkout, and the rebuild notice.
