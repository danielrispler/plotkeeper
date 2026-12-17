# Release

Read by the `release` skill from dsh. The full procedure and its reasons are in [development.md, "Cutting a release"](../studio/development.md#cutting-a-release).

- **Tag:** `v*`. A repo without one has no release to start from (the tags were backfilled by #516).
- **Who notices:** a user of the npm package: the page, the `plotkeeper` CLI and its flags, `plotkeeper install`'s output and what it wires, the data folder, and the package itself (its README and LICENSE on npm). Agent docs, skills, CI and workflows, tests, snap fixtures, refactors, the system map and the development docs get no note.
- **Level:** `minor` when any line is a new user-visible feature or a breaking change (a CLI flag removed or changed, `plotkeeper install`'s output changed, the data folder's format changed; a breaking change also goes under `Breaking`). `patch` when every line is a fix or polish. Never `major` or 1.0.0: those are Daniel's, and the script refuses `major`.
- **Bump:** `node scripts/npm/release.mjs bump <patch|minor>`. It owns `npm/package.json`, `server/Cargo.toml` and `Cargo.lock`.
- **Changelog:** `CHANGELOG.md`, the section `## X.Y.Z` above the newest version's section and below the intro.
- **Docs to check:** the root `README.md` and the landing page's copy in `site/index.html`. The site deploys on its own when a fix to `site/` merges, not with the release.
- **Branch:** a worktree `.claude/worktrees/release-vX.Y.Z` on a new branch `release-vX.Y.Z` from `origin/main`.
- **Check:** `npm ci`, then `npm run check` from the worktree root. Its node test fails when `CHANGELOG.md` lacks the new version's section.
- **PR:** before opening it, run the outside review as `AGENTS.md` says; a Release PR's diff gets `skipped: no risk match`, which is its "Outside review" line. No correctness pass: the diff has no Rust or TypeScript. The body is written with `$pr`. The branch's name starts every CI job on it, macOS, Windows, snap and the package's included, so it stays `release-vX.Y.Z`; it merges only when all of them are green.
- **Publish**, run by Daniel after he merges the PR: `gh workflow run release.yml --ref main -f publish=true`. It must run on the Release PR's own commit: when anything merges to `main` after it, the release commit guard fails the run ("main moved past the Release PR, run /release again").
- **Hand-off:** name the tickets the publish unblocks: read each open `parked` issue (`gh issue list --label parked --state open`) and list those whose start condition is an npm release, each with its condition's check, as "After the publish, unpark: …", or one line "No parked ticket waits on a release". Leave the labels alone.
