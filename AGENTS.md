## Agent compatibility

These docs are shared by Codex and Claude Code; Claude Code reads them through `CLAUDE.md`, which imports this file. `$skill` means `/skill` in Claude Code (plugin skills may appear as `/mattpocock-skills:<name>`).

## Where this came from

The studio moved here from `danielrispler/Falinks`'s `apps/studio` and `docs/studio` (danielrispler/Falinks#605), with its history. A bare `#N` in this repo means this repo's issue. Issues and PRs from before the move are cited as `danielrispler/Falinks#N`; the ones that moved here redirect from their old links.

## Local evidence

Raw evidence from finished real runs (run directories, screenshots, terminal output) lives on Daniel's machine in `local-evidence/` at the root of the main checkout, `/Users/danielrispler/work/plotkeeper/local-evidence/`. It is gitignored, so clones and CI lack it, and it is never pushed: it holds Daniel's real sessions and third-party copies. Before looking for a past run's files, read its index, `local-evidence/README.md`. When a real run finishes, move its directory there and add a row to the index.

## Hard rules

- **Never open scored runs** (`"scored": true` in `result.json`), per danielrispler/Falinks#228. This is stricter than the engine's lifted "Scored-batch inspection" rule; the studio follows the stricter rule.
- **Never read, copy or send credential files or tokens of any CLI** (Claude Code, `gh`, Codex, `gcloud` and the like).
  - Running a CLI as a normal user (for example `gh issue list`) is fine. Reading its stored credentials or config that may hold tokens (such as `~/.claude.json`, `~/.claude/.credentials.json`, the keychain, the Secret Service, the Windows Credential Manager, `~/.config/gh/hosts.yml`) is not. This binds agents and the studio's code alike, and covers key-scoped reads (such as `jq '.someKey'`) of those files too.
  - The exceptions:
    - the studio's skills browser reads only the `enabledPlugins` key of Claude Code's settings files (danielrispler/Falinks#592).
    - plotkeeper's own code may read and write its own API keys in the macOS Keychain, on Linux in the Secret Service through `secret-tool` (in both, service `plotkeeper`, accounts `anthropic-api-key` and `openai-api-key`), and on Windows in the Credential Manager (entries `plotkeeper/anthropic-api-key` and `plotkeeper/openai-api-key`).
    - `plotkeeper install` may read, back up and rewrite hook-only files whose documented format has no credential field (Codex's `~/.codex/hooks.json`, Cursor's `~/.cursor/hooks.json`).
  - Agents themselves still never read the Keychain, the Secret Service or the Credential Manager.

## Workflow

- **Grill, spec, ticket, then build.** By default, work moves through `$grilling`, then `$to-spec`, then `$to-tickets`, and only then to implementation, of one ticket or a whole spec. `$to-spec` and `$to-tickets` are user-invoked: they load when Daniel types them. Without them, follow `docs/agents/ticket-authoring.md`.
- **Stop after diagnosis.** A bug report or `$diagnosing-bugs` starts with diagnosis only. Reproduce the failure, using a throwaway test if needed. Report the cause, the reproduction command, and the observed failure, then end the turn. Resume at `$grilling` when Daniel asks. The skill's fix and regression-test phase starts during implementation, after the spec and ticket. Daniel can explicitly waive a step.
- **Grillings ask Daniel only what is his.** By default a grilling asks him only product, UX/UI, scope, workflow, privacy/quota and roadmap questions and settles implementation ones itself; "full technical grill" asks everything. A spec that changes code behaviour passes a cold critic, then his veto summary, before `$to-tickets`. Both are in `docs/agents/learning.md` ("Planning and questions").
- **Effort is Daniel's to set.** Planning runs at effort `high`, `/implement-spec`'s orchestration at `medium`; he sets them with `--effort` or `/effort`, since a session cannot change its own effort.
- **Implement in a worktree.** Each change gets its own worktree under `.claude/worktrees/`, on a new branch from `origin/main`; the main checkout stays on `main`. Work in the main checkout only when Daniel says so.
- **Finish with a PR.** When an implementation is done:
  1. `npm run check:fast` passes ("Checks" below). A Release PR runs `npm run check`.
  2. If the PR changes Rust or TypeScript, run the correctness pass (`docs/agents/issue-tracker.md`, "Correctness pass").
  3. With the work committed, run the outside review from the worktree: `node scripts/review/outside-review.mjs --out <scratchpad>`. It decides whether Gemini reviews the diff and prints the verdict first (`docs/studio/development.md`); a review takes up to 15 minutes, so run it as a background task. On `reviewed`, check each finding in its JSON file against the code and fix the valid ones. The review has one round: don't run it again on the fixes.
  4. With `npm run check:fast` passing on the review fixes too, push the branch and open a PR against `main`, its body written with `$pr`. It has the `CI:` line ("Checks" below) and an "Outside review" section: the model, the round's `cost:` line, and each finding marked fixed or rejected with its reason, and whether the correctness pass had already reported it. For `skipped` or `review unavailable` the section is that one line, and the PR goes ahead.
  5. When the line is a quota one (`review unavailable: the Gemini quota is used up`, `... is under its floor (...)` or `... could not be read`), also post it as a comment on the PR once it is open, so Daniel sees that Gemini did not review it.
  6. Daniel reviews the PR; merge only when he asks, by the merge procedure in `docs/agents/issue-tracker.md` (`/ship-it <pr>`).

  Under `/implement-spec` a ticket's PR goes to the spec's `spec-*` branch instead, without steps 2, 3 and 5 or the "Outside review" section, and the orchestrator merges it (`docs/agents/issue-tracker.md`, "Implementing a spec"). A PR to `main`, the spec's own included, still merges only when Daniel asks.
- **The ruleset is Daniel's.** Ask him before any change to a ruleset, branch protection or a required check's name (#1572). A red required check is fixed or rerun, never worked around.
- **Blocked commands go to Daniel.** When auto mode blocks a Bash command you need, stop and tell Daniel the command, its folder and why the work needs it. He handles it in his IDE or agent the regular way (plotkeeper only shows the session as waiting on him), and you carry on once he has. An implementer subagent reports the command to its orchestrator and stops instead. Hand over a command that needs his keyboard: write it into `<scratchpad>/run-<name>.sh`, end your reply with that path, and he runs `bash <path>` in his terminal. Other blocks (a tool other than Bash, a permission rule) keep Claude Code's own notice.

## Implementation language

plotkeeper is a Rust server (`server/`) that serves the TypeScript page (`ui/`) on 127.0.0.1, started by hand in any terminal (spec #319, "Solution"); don't propose switching. The Tauri 2 desktop app it replaced (`archive/src-tauri/`) and its terminal daemon (`archive/terminal-daemon/`) are archived, unmaintained and out of the build (#332, #415).

## Checks

Before a PR, run `npm ci` once, then `npm run check:fast`, the fast lane, from the repository's root; it needs `cargo nextest` (`brew install cargo-nextest`) and `cargo machete` (`cargo install --locked cargo-machete`). It runs every static check, the fast Rust tests, the slow ones the change edits or whose file it matches, every Node test, and the snap fixtures the change adds or edits (Chrome). The PR's CI runs the rest: every Rust test in `ubuntu rust` and every fixture in `ubuntu snap`, so a red one there can be a test the lane left out.

- The lane decides by itself. It runs the full `npm run check` when the change edits code for macOS alone, which no PR's CI runs, and `npm run snap:all` when it edits the snap runner. `npm run check:fast -- --plan` prints what it would run and why, and starts nothing.
- A branch that goes into another one than `main` passes it: `npm run check:fast -- --base origin/<branch>`.
- When the lane's last line says a report is due, run `npm run check:missed` and show Daniel what it prints: what CI caught and the lane did not.
- `npm run check`, every check but the fixtures, stays for a Release PR and for anyone who wants it.
- CI runs macOS on a Release PR and, without the fixtures, every night on `main` (`nightly-macos.yml`), so shared code that breaks only on a Mac can show a day after the merge.

Run `npm run snap:journey -- <screenshots-folder>` locally, on macOS or Linux, for every change to the first-run journey. It builds the page and the server first. Use Snap's Chrome (`CHROME` overrides the binary). For the acceptance run, pass the batch's `local-evidence/<batch>/screenshots/` path and list the screenshots in the PR. With no folder argument, the script writes to a new directory under `TMPDIR`. This check runs by hand, outside `snap:all` and CI.

**You choose a PR's extra CI.** A PR, draft or ready, runs Ubuntu by itself, and the rulesets of `main` and `spec-*` let it merge only once `ubuntu rust`, `ubuntu static` and `ubuntu snap` are green; `main` runs Ubuntu and Windows after the merge, and a Release PR runs everything. Before opening a PR, decide whether the change could break what Ubuntu can't show, and start only those runs once the branch is pushed:

- `gh workflow run windows.yml --ref <branch>`: paths, processes, signals, file locks, shells, hooks, a `cfg(windows)` arm.
- `gh workflow run release.yml --ref <branch>`: a dependency, the toolchain, `npm/`, `scripts/npm/`, a `plugin*/` folder. It packs and smokes, and publishes nothing.

The size of the diff is no reason to skip one. Say the choice in the PR body in one line with its reason: `CI: Ubuntu only, <reason>` or `CI: + Windows, <reason>`. After a push to the PR, decide again: a run covers only the commit it ran on.

A change to Rust also runs `npm run check:windows` when the Windows target is installed (`rustup target list --installed` shows `x86_64-pc-windows-msvc`): it type-checks the workspace for Windows, about 9 s cold, and fails on a Unix-only item with no Windows arm or gate. `.github/workflows/windows.yml` runs the tests on Windows after the merge, or by hand on a branch (`docs/studio/development.md`).

The README's pictures (`loop.gif`, `changed.png`, `could-break.png` and `missed.png` in `docs/studio/assets/readme/`) come from recorded real sessions, so no script redraws them: a PR that changes what one of them shows says so in its body. `npm run snap:readme` draws the four older pictures beside them, which the npm pages of versions up to 0.11.2 still load from `main`.

plotkeeper embeds `dist/` when it is built, so a merged change reaches Daniel's running plotkeeper only after a rebuild. After merging a change to it, tell him to stop plotkeeper (Ctrl+C) and run `npm run start` from the main checkout: it builds the page, the hook and the server, installs `plotkeeper` and starts it.

A worktree builds in its own `target/`, cargo's default: never point `CARGO_TARGET_DIR` at the main checkout's target or at a dir another worktree has used, and that holds for `/implement-spec` implementers and mergers too. A workspace crate's build lands at the same path whichever checkout built it, and cargo trusts it while the sources are older than that build, so a shared or reused dir builds another checkout's copy of a crate: in #26's run every parallel implementer hit errors that didn't match its source, and a check can pass against code the worktree doesn't hold ([resolution](https://github.com/danielrispler/plotkeeper/issues/38#issuecomment-6955167603), which also lists the options rejected). A worktree's first check starts cold, about 84 s against 50 s warm (danielrispler/Falinks#549).

Wait on a check through its own process: run it in the foreground with a long timeout, or start it as a background task and wait for its completion notice, so a finished worker leaves no polling loop behind.

- With muzzle installed a check can wait up to 10 minutes in its queue before it runs, and the fast lane's fixtures wait once more (`docs/studio/development.md`): give a foreground run a 30-minute timeout.
- On Claude Code, run every command that goes through muzzle (the next rule lists them) with the Bash sandbox disabled (`dangerouslyDisableSandbox: true`). In the sandbox it stops with `state.lock: Operation not permitted` (exit 125) and nothing runs.
- Never fix that by adding muzzle's folder to `allowWrite`: a sandboxed gate deletes other callers' tickets from the queue.
- **Every heavy command goes through muzzle, which limits only what starts through it.** These npm scripts queue by themselves: `check`, `check:fast`, `check:static`, `check:rust`, `check:windows`, `test`, every `snap…`, `demo:check`, `start`, `pack:npm` and `wayfinder-startup`. Run any other heavy command through the wrapper they use, `sh scripts/check/muzzle.sh <label> <command>`, such as `sh scripts/check/muzzle.sh core-tests cargo nextest run --locked -p studio-core`.
  - Heavy is `cargo` with `build`, `check`, `clippy`, `run`, `test`, `nextest`, `bench` or `install`, the whole Node suite, a script of `scripts/snap/` or `scripts/demo/` that drives Chrome, a script that repeats tests, a benchmark, an `ffmpeg` encode. `cargo fmt`, `cargo machete`, `npm run build`, `npm run lint` and one Node test file are not.
  - The wrapper claims 3 slots, waits at most 10 minutes for them and stops the command after 15. It sets cargo's and nextest's job limits from the slots, so leave out `-j`. A command inside a claim runs in it and never queues again. Without muzzle the command runs as it is.
  - In a loop, queue each run and not the whole loop, so other sessions get their turn.
  - Never pipe one queued command into another: the first holds its slots while the second waits for some. Put the pipe inside one claim, `sh scripts/check/muzzle.sh <label> sh -c '… | …'`.
  - A program that runs for long and mostly waits (a trial on a real model, a server) holds no claim: queue its `cargo build`, then start it.
  - Put this rule in the brief of every subagent that builds or tests, and name no heavy command there without its wrapper: on 2026-12-25 three subagents ran `cargo nextest -j 3` directly, and a 10-core Mac reached load 15 with none of their runs in muzzle's queue.
- To repeat a few fixtures, run `npm run snap:some -- <fixtures> --repeat <n>`: it queues under its own rule, `snap-focused`, so it needs no script or `muzzle run` of your own.
- To run every fixture several times under one claim (an old and new comparison, say), run `muzzle run --rule snap-batch --slots 3 --class high --timeout 600 --run-timeout 900 -- sh <script>`, whose script calls `node scripts/snap/shared.mjs`. Never label a batch `snap-all`: `muzzle report` then counts the whole script as one `snap:all`, and four runs of 70 s read as one of 277 s. `snap-batch` needs no entry in muzzle's config, since `--slots` gives its weight, and its warning that the rule is not there is expected.
- A wait that matches the check's text, such as `until ! pgrep -f "npm run check"; do sleep 5; done`, matches its own shell's command line and never ends: in spec #102's run three implementers sat an hour past their green checks that way (#141).

Never edit a frozen sample in `understanding/tests/fixtures/stored/`: a failing one is fixed in the reading code, and a changed stored type adds a new sample beside the old (its `README.md`).

A test that fails on code the diff didn't touch gets one rerun. When the same test fails a second time, in any run or CI, treat it as a bug: reproduce it red and find its cause before going on, and say it in the PR. In #319's run a test was rerun six times as a flake; its cause was git reading `--since=0` as about now.

A red `snap:all` or `ubuntu snap` on a fixture the diff didn't touch gets one rerun, said in the PR (in CI, of the failed job: `gh run rerun <id> --failed`); a second failure is real. `snap:all` has no automatic retry. A failing `snap` prints the tail of Chrome's own stderr.

Rust is formatted by `cargo fmt`. TS, JS and Markdown have no formatter, so never run one (Prettier, `biome format`, `biome check --write`, …). Biome lints TS, JS, HTML and CSS, lint only, in `npm run check` (`npm run lint`); never run it with `--write`.

## The system map

A change that adds, moves or removes files, changes what a part does or how parts connect, or changes a law, changes `system-map.json` in the same PR. `npm run check` runs `system-map check` and fails on what it can see. Never remove or loosen a law, or add a link, only to make it pass: say so in the PR instead. `docs/studio/behaviour/map.md` says how to edit the map and tag a test with `@law: <id>`.

## Agent skills

### UI changes

Every UI change (HTML, CSS or client-side JS, in `ui/` or elsewhere) uses two skills: run `$modern-web-guidance` before writing the code, and `$web-design-guidelines` on the result before handing it off.

### Tests

`$tdd`, which `$implement` and `$implement-spec` call, adds these rules to its loop here:

- **Extend before adding.** Another case of a behaviour that already has a test is a new row in that test's table (turn the test into a table if it is not one yet). A new test function is for a new behaviour.
- **Replace narrower tests in the slice.** When the slice's test covers what older, narrower tests check, merge or delete those in the same slice, provided each one passes before and after the change and is not protected. Protected: a test tagged `@law:`, a test of the frozen samples in `understanding/tests/fixtures/stored/`, and a bug-regression case unless its exact input survives as a case of the test that replaces it. List every removed or merged test in the PR body, with the test that now covers it.
- **Fake programs are Rust.** A new test that needs a fake program uses `test-support`'s fake (`studio_test_support::fake`), never a `#!/bin/sh` script, and new code and tests never start `sh` or `bash` by bare name (on Windows a bare `bash` from Rust is WSL's launcher: `docs/studio/research/windows.md`, "CI spike results"). The existing shell fakes and bare `sh` starts stay until the Windows port moves them.
- **Windows has an arm or a gate.** New code that uses a Unix-only item (`std::os::unix`, `libc`, a mode, a signal) gives Windows its own `cfg(windows)` arm, or sits behind `cfg(unix)` with a one-line comment saying why; a Unix-only test does the same (`// Unix only: <reason>` above `#[cfg(unix)]`). A test helper that sets `HOME` also sets `USERPROFILE`, which Windows' `home_dir` reads.

### Learning

Before planning, grilling or explanations, read `docs/agents/learning.md`. During session openings, planning, grilling, decision questions and explanations, it overrides any terse or brevity output mode. Follow its state/goal brief and explanation guidance during grilling, Wayfinder, and ordinary planning. After a meaningful ticket that merges a diff, suggest `$dsh-explain-diff` in the final message. Explanations are optional and never block ticket resolution or progress; run the skill only when explicitly invoked.

### Issue tracker

Track issues and specs in GitHub Issues for `danielrispler/plotkeeper`. Read `docs/agents/issue-tracker.md` to read, list, claim, route or merge, before a correctness pass, and before running `/implement-spec`. To create, edit or resolve issues, read `docs/agents/ticket-authoring.md`.

A ticket or spec lives in GitHub Issues: read it with `gh issue view` ("Read and list" in `docs/agents/issue-tracker.md`). Search for files inside the checkout, your worktree or a named folder, never from `/` or `~` (`find /`, `grep -r /`, `mdfind` without `-onlyin`): in one session a `find /` for ticket #621 ran over 5 minutes on a machine already at load 31 on 10 cores (#665).

### Wayfinder

For Wayfinder sessions, run `npm run -s wayfinder-startup -- [map-number]`. It needs an open `wayfinder:map` issue. The control-room map (#3) is closed and work runs by spec, so list what can run now with `-- --all`. Claim a ticket with `--claim <n>`. Follow the startup steps in `docs/agents/issue-tracker.md` and the ticket-context rules in `docs/agents/ticket-authoring.md`.

### Triage labels

Use the five default triage labels. Before triaging issues, read `docs/agents/triage-labels.md`.

### Domain docs

Studio vocabulary is `docs/studio/CONTEXT.md`. Before exploring the codebase, read `docs/agents/domain.md`. Before proposing a design, grilling or researching, read Daniel's standing preferences in `docs/agents/preferences.md`. Decisions and findings up to 2026-11-28 are indexed in the closed control-room map (`gh issue view 3 --json body --jq .body`); later decisions are in each spec's Implementation Decisions, later findings in `docs/studio/research/`. Read the linked resolution comment before proposing a design change.
