# Issue tracker: query and claim

Issues and specs for `danielrispler/plotkeeper` live as GitHub issues. Use the `gh` CLI for all operations. `gh` infers the repo from `git remote -v` when run inside a clone. GitHub stays authoritative.

This file covers lookups, Wayfinder startup, claims, running a spec with `/implement-spec`, the correctness pass, the routing of tickets to workers, and merging. To create, edit or resolve tickets, read `docs/agents/ticket-authoring.md`; it covers `wayfinder-startup --publish`, which creates a spec's tickets from a folder.

## Read and list

- **Read an issue with its comments**: `gh issue view <number> --json title,url,body,labels,assignees,comments`. Drop `comments` when you need only the body.
- **Read a PR with its comments and reviews**: `gh pr view <number> --json title,url,body,comments,reviews`. Use `gh pr diff <number>` for the diff.
- **Read one linked resolution**: `gh api repos/danielrispler/plotkeeper/issues/comments/<comment-id> --jq .body`.
- **List issues**: `gh issue list --state open --limit 100 --json number,title,url,labels,assignees`, with `--label` and `--state` filters. Load bodies and comments on demand.

GitHub shares one number space across issues and PRs, so a bare `#42` may be either. Try `gh pr view 42`, then `gh issue view 42`. A reference written `danielrispler/Falinks#N` is from before the move (`AGENTS.md`, "Where this came from"); read it with `--repo danielrispler/Falinks`.

## When a skill says "fetch the relevant ticket"

Use **Read an issue** above. Keep `comments` when the task depends on them.

Read the relevant linked decision resolutions before loading full issue histories. This also applies when you synthesize a completed map. Expand into issue bodies or comments only to fill a known gap or to check for supersession. Follow replacement resolution links when present.

## Wayfinder startup

Used by `/wayfinder`. The **map** is one issue. Its **child** issues are the tickets.

1. Run `cargo run --bin wayfinder-startup -- [map-number]`.
   - Without a number it uses the newest open issue labelled `wayfinder:map`.
   - With no open map it exits non-zero and lists recent maps. It never falls back to a closed map.
   - An explicit closed or missing map is an error.
   - Studio work runs by spec since the control-room map (#3) closed on 2026-11-28. With no open map, list what can run with `--all` (**Frontier** below).
   - It reads the map once, then the open children in map order. Each row shows the assignees, the open blocker numbers (`blocked_by`) and `frontier`. This repo uses native GitHub sub-issues and dependencies; missing blocker metadata is an error.
   - It prints the map title and URL, then the rows. Add `--body` to append the map body, which holds Decisions-so-far and the implementation progress log.
2. Use the named ticket, or the first row with `frontier: true`. Claim it before any work (see **Claim** below). Then work in the worktree path it prints.
3. Load that ticket's body, its reading links and its required skills once. Expand to other decisions or evidence only when the question needs them. Check for superseded decisions. Read triage guidance only when triaging.
4. Open the session with the state and goal brief in `docs/agents/learning.md`. Follow its explanation guidance when planning or asking decision questions.

## Frontier

`cargo run --bin wayfinder-startup -- <map-number>` lists the frontier. A row has `frontier: true` when the ticket is open, unassigned and has no open blockers. The first such row in map order wins. The listing run only reads GitHub. For repo-wide planning (what can run now or in parallel, across every spec), run `cargo run --bin wayfinder-startup -- --all`. It makes one GraphQL query and lists every open issue by number, with its `parent`, `assignees`, open `blocked_by` and `frontier`. A row that is another row's `parent` is a spec, not a ticket. It also warns on stderr, once per pair, when two open tickets that are claimed or ready share a file in their `## Touches` **Files** line and are in different specs, or in one spec with no blocking edge between them (a directory such as `wayfinder/` shares every path under it). A ticket with no Touches line is skipped. It warns too, once per claimed or ready ticket, when the ticket's Touches names a path that is not in the checkout: refresh that ticket's Touches (`docs/agents/ticket-authoring.md`, Ticket context). A path with `new` right before it is one the ticket creates, and a blocked ticket is skipped, since a blocker may create its files. Paths under `local-evidence/` are not looked up. The warnings never block anything. Where native relationships are not available, apply the task-list and `Blocked by` conventions in `docs/agents/ticket-authoring.md` by hand.

## Claim

`cargo run --bin wayfinder-startup -- --claim <n>` is the session's first write.

- It refuses closed tickets, blocked tickets and tickets assigned to someone else.
- It assigns the issue to you.
- It reuses the ticket's worktree, or checks out its existing local or `origin` `issue-<n>-*` branch, or creates branch `issue-<n>-<slug>` from `origin/main`. New worktrees go under `.claude/worktrees/`.
- It warns on stderr, never blocking, when another claimed or ready ticket's Touches files overlap this ticket's, or when its own Touches names a path that is not in its worktree (the same checks as `--all`).
- It prints the worktree path.
- After the PR merges, `--done <n>` run from the main checkout removes that worktree and branch; `--help` lists what it refuses.

Daniel picks how parallel tickets run: separate sessions he starts (one `--claim <n>` command and one prompt per terminal), or `/implement-spec` over a spec's tickets. Every ticket runs in auto mode, whatever its Touches `Session:` line says, and `/implement-spec` takes every ticket of the spec.

When auto mode blocks a command the work needs (a nested `claude -p`, a sandbox run, a push), the agent stops at that command and guides Daniel: what the command is, why the work needs it, and how to run it (`AGENTS.md`, "Blocked commands go to Daniel"). Once he has allowed or run it, the agent carries on in auto mode.

## Implementing a spec

The rules for `/implement-spec`'s orchestrator, implementers and mergers.

### Integration branch

- Name it `spec-<spec>-<slug>` and push it from `origin/main`'s tip when you create it. Its PR into `main` stays a draft while tickets merge. Draft PR #1614 is older: it keeps its `issue-*` name, and tickets merge into its branch by direct push.
- Everything enters it through a PR. The ruleset on `spec-*` refuses a direct push, a force push, and a PR that is red (`ubuntu rust`, `ubuntu static`, `ubuntu snap`) or not up to date with the branch. Nobody can bypass it. One direct push gets through: the head of an open PR that is green and up to date, which GitHub counts as merging that PR. Don't use it: it skips the squash. Never name another branch `spec-*`: its pushes would be refused too.
- **A ticket's PR.** The implementer opens it from its `issue-<n>-<slug>` branch (**Implementers** below), and the orchestrator merges it with `gh pr merge <n> --squash`. Merging into `spec-*` is part of `/implement-spec` and needs no word from Daniel; the spec's own PR into `main` merges only when he asks (**Merge procedure** below).
- Merges happen on GitHub, so the local integration branch goes stale: `git pull --ff-only` in its worktree after each merge, and always before reading its log, starting a worker from its tip or reviewing it.
- **One at a time.** Merge one PR, then update only the next in line: in its worktree, `git fetch origin`, `git merge origin/<integration branch>` and `git push`, then wait for its CI (`gh pr checks <n> --watch`, as a background task). When that merge conflicts, a merger subagent resolves it in that worktree, runs `npm run check:fast -- --base origin/<integration branch>` and pushes. Only that PR updates and reruns CI. The PRs waiting behind it are not updated until their turn, however far behind the branch they fall.
- **`main` comes in through its own PR**, at the start of each pass, so the branch carries `main`'s fixes: create `main-into-spec-<spec>` from the integration branch's tip, merge `origin/main` into it (a conflict goes to a merger subagent), push it and open a PR into the integration branch. Merge that PR with `gh pr merge <n> --merge`, never `--squash`: a squash hides that `main`'s commits are already in, and the same conflicts return at every later merge. Then delete `main-into-spec-<spec>`, here and on `origin`, so the next pass can use the name.
- Implementers do not run `freeze`. It runs once, after the last ticket's merge. Its commit and the final review's fixes go in through one PR too, from an `issue-<spec>-<slug>` branch.
- `studio.yml` runs on every PR into the integration branch, and on each merge into it once its own PR is open, draft or not; a newer push cancels the older run. Its `ubuntu snap` job renders every fixture; `snap.yml` renders them on macOS, on a Release PR alone; `windows.yml` runs on `main`, on a Release PR and by hand.
- Run `windows.yml` once per spec, not after each merge: once the last ticket and the final review's fixes are merged into the integration branch, the orchestrator starts it (`gh workflow run windows.yml --ref <branch>`) and waits on that run (`gh run watch` on it, as a background task) before marking the PR ready; a red run goes to a fix implementer on `strong`, with the merged tickets' commits as leads. A ticket with `cfg(windows)` test rows also runs it on its own branch (**Implementers** below).
- After a ticket's PR has merged, run `--done <n>` from the main checkout and `git push origin --delete <its branch>`. After the spec's PR has merged, remove the integration branch by hand (**Merge procedure**, step 4).

### Implementers

- Never spawn background implementers unasked.
- Spawn a ticket's implementer once its blockers are merged into the integration branch, as the branch's `git log` shows (in #102's run, #126 started before #125 landed).
- Before spawning a ticket's implementer, refresh its Reading and Touches against `origin/main` (`ticket-authoring.md`, Ticket context): in #53's run the tickets cited `ui/places.ts` after #41 renamed it. Then re-check its route and spawn its worker by **Routing** below.
- When its ticket is done, an implementer runs `npm run check:fast -- --base origin/<integration branch>`, pushes its branch and opens a PR into the integration branch (`gh pr create --base <integration branch>`). It does not merge it. The correctness pass and the outside review run once, on the whole integration branch, not on a ticket's PR. GitHub closes issues only from a PR into `main`, so the `Closes #<n>` lines go in the spec's PR.
- Each implementer builds in its own worktree's `target/` (`AGENTS.md`, "Checks").
- Put this sentence in every implementer and fix brief: "Run each new test red, an assertion failure, not an import failure, before writing its fix."
- A brief for a ticket with a real agent trial also says "Read `docs/studio/research/agent-trials.md` before the trial and add what it teaches you."
- An implementer subagent that hits a block reports the command and stops; the orchestrator passes it to Daniel and resumes the implementer after.
- Each implementer's `npm run check:windows` (`AGENTS.md`, "Checks") stays the per-ticket Windows check. An implementer whose ticket adds Windows-only test rows (`cfg(windows)`) pushes its `issue-*` branch, Daniel approving the push when auto mode stops it, starts `windows.yml` on it by hand, and shows each row red, then green, in those runs before the merge.

### Unmet criteria

When a criterion of a ticket stays unmet, move it to a follow-up ticket that says how often the case happens in the real event log (`domain.md`) before the PR closes the ticket (#111's worktree edits, 55% of Edit/Write calls, became #142).

## Correctness pass

Run a correctness pass on every PR into `main` that changes Rust or TypeScript (docs-only PRs skip it): `/code-review high`, or a reviewer told to trace state, ordering and concurrency across components. In a spec's final review it covers the whole branch beside the standards and spec axes.

Its brief asks the reviewer:

- to run the tests it reasons about;
- to check stored data both ways, the new build reading what the previous build wrote and the previous build reading what the new build writes (#273's `"status":"running"`, #253's `Tap::NotNow`);
- to follow the work queued behind a job that crashes or is skipped (#274's dropped queue);
- to review again the commits made to fix review findings (#274's queue bug came from one).

Its brief also holds these two rules (#864's outside review found five bugs the pass missed):

- When a diff applies one construct to several agents or adapters, check each copy, and check that a fix to one copy reached the others (agy's late turn start, Cline's `run_commands` paths).
- For each test row added or changed by a commit that fixes review findings, and each row whose assertions have a fallback that could hide a break (an `unwrap_or`, a default, a field the row may not strip), break the behaviour it guards for a moment and show every assertion of the row can fail. A red run proves only that the row fails for one reason.

A fix brief names the construct it changes and asks for it in every adapter that has it, never fencing off "other agents" ("without changing other agents' behaviour" left agy's question notice on every running call while Cline's and Copilot's moved).

Reviewers that read code only let through 21, 10 and 5 defects on #253, #273 and #274. Check each finding against the code before fixing it (in #102's run, outside reviews found cross-component bugs both axes passed, PR #140).

## Routing

Use `$ticket-routing` when drafting tickets or launching implementers. Follow Plotkeeper's rules below for ticket classification, worktrees, and result reporting.

**Terms.**

- **Route**: a ticket's tier, its worker's effort and a one-line reason, on the **Route:** line of its `## Touches` (`ticket-authoring.md`, Ticket context): `- **Route:** medium · effort high — <reason>`.
- **Tier**: `strong`, `medium` or `cheap`, named for the ticket's difficulty, never for a model.
- **Candidate**: the harness and model used for an attempt. The draft critic has its own candidates in `scripts/agents/routing.json`.
- **Worker**: whoever implements a ticket.
- **Escalation**: moving a ticket to the next tier up.
- **Critic**: the fresh-context reviewer of a draft spec, picked from the `critic` list.
- **Veto summary**: the at most eight lines Daniel clears before `/to-tickets`.
- **Risky UI**: a UI change to the redraw model (how the page redraws, a full redraw or a keyed patch, and what survives one), layout selection (which layout, steps or panes are shown, and how the page moves between them while one is open), event-handler lifetimes across redraws, or a stored or wire type. A new condition for showing an element, fed to a mechanism that already exists, is presentational when the ticket tests the condition changing while the element is open.
- **Presentational UI**: every other UI change: copy, CSS, labels, placement, camera tweaks such as #669's zoom, and new controls over existing state, one handler on a new button included.

**The five cheap rules.** A ticket is `cheap` only when all five hold:

1. The spec or ticket settles every choice.
2. Its acceptance criteria are checkable by existing tests, or by new tests whose shape the ticket states.
3. It touches no persistence, stored types, queues, concurrency or UI.
4. It changes no laws or parts of the system map.
5. It edits about three source files at most. An expand–contract migration batch meets this rule like any other ticket.

A well-specified ticket outside the risk areas of rule 3 that misses another rule is `medium`. Presentational UI is `medium` when it meets the other conditions of a `medium` ticket; rule 3 still keeps it out of `cheap`. A ticket in any other risk area, risky UI, or with any design left open, is `strong`. File count, a new module and hand-checked trials raise the tier to `medium`, never the effort (#770).

**Effort.** Effort is `medium`, on every tier. It is `high` only when the route's reason names a risk area of rule 3, a risky-UI trigger, or an edge case the stated tests cannot check. A `cheap` ticket is therefore `medium`, since rules 2 and 3 leave it no risk to name. Effort is never `low`, so every worker reads `AGENTS.md`'s rules. `wayfinder-startup --publish` refuses a `cheap` route whose **Files** names UI (a path under `ui/` or `scripts/snap/`, or an `.html` or `.css` file) or more than three source files (not counting Markdown, paths under a `tests/` folder, `tests.rs` files and `.test.` files), and an `effort high` whose reason names none of persistence, stored, queue, concurrency, wire, redraw, layout, handler, trust boundary or untested edge case (`ticket-authoring.md`, Publish). It warns, without refusing, on a `strong` route whose reason names none of those terms and none of the words open, choice, choices, undecided or Daniel, and prints the longest blocker chain with the **Files** paths each of its edges shares.

**Re-audit of presentational UI.** After 10 `medium` UI tickets, run the audit of 2026-11-26 (#689) again with the **Route outcome** query below. When `medium` UI tickets get more confirmed review findings per ticket than `strong` UI tickets, UI goes back to `strong`. A run's report to Daniel counts the `medium` UI tickets so far.

**At spawn time.** After refreshing Reading and Touches (**Implementers** above), re-check the route by the five rules. When the ticket grew, raise its tier and say why in the run's report to Daniel; only Daniel lowers a tier. Read a route that is missing or malformed as `strong · effort high`.

**Start of a run.** Follow the active harness's pre-run checks in `ticket-routing`.

**Spawning.** Use the model and launch instructions in `ticket-routing` for the active harness on every tier, including retries and escalations. Start each worker in its own worktree from the integration branch's tip. Follow the skill's model resolution when a model is missing or unavailable.

**Escalation.** On a red check, resume the same implementer once with the check's failing tail. A second red check, or an implementer that ends with an error, escalates the ticket one tier up at the same effort: close its PR if one is open, remove its worktree and its branch, on `origin` too, and spawn the next tier's implementer in a fresh worktree from the integration branch's tip. A `strong` ticket has no tier above it: report it to Daniel and move its unmet criteria to a follow-up (**Unmet criteria** above). The implementer that fixes the final review's findings runs on `strong`, as before.

**Route outcome.** Each routed ticket's resolution comment carries one line of its own, starting exactly `Route outcome:`, with no bullet or bold. It lists each attempt's tier·effort and candidate, then its result (`pass`, `red`, `silent`, `limit`, `error`, `conflict` or `stop`), joined by `→`, and after `|` one time per worker run:

```
Route outcome: cheap·medium claude/haiku → red,red → medium·medium claude/sonnet → pass | 14m, 6m; 9m
```

List every such line, with its issue number:

```
gh api --paginate 'repos/danielrispler/plotkeeper/issues/comments?per_page=100' --jq '.[] | (.issue_url | split("/") | last) as $n | .body | split("\n")[] | select(startswith("Route outcome:")) | "#\($n) \(.)"'
```

## Merge procedure

This is for a PR into `main`; a PR into `spec-*` follows **Integration branch** above. Run it only when Daniel explicitly asks to merge a PR (`/ship-it <n>`); never on your own. `<n>` is the PR, and its branch is `<branch>`. The order protects stacked PRs: retarget before anything is deleted.

1. Wait for this PR's own CI: `gh pr checks <n> --watch` as a background task. Then wait for the runs its agent started, which that list may not show: `gh run list --branch <branch> --event workflow_dispatch --commit <head SHA>`, then `gh run watch <id> --exit-status` on each. When the PR body's `CI:` line names a run the head commit lacks, start it. The PR's Mac checks are the local runs `AGENTS.md`, "Checks", asks for. A Release PR merges only when every job is green, macOS, Windows, snap and the package's included: nothing after it checks them before the publish.
2. `gh pr merge <n> --squash`, which keeps the remote branch.
3. For each open PR based on the branch (`gh pr list --base <branch> --json number,headRefName`): `gh pr edit <m> --base main`. Then rebase it only if no active worktree holds its branch (`git worktree list` shows the branch beside each path); otherwise tell Daniel it needs a rebase. `main` has the merged PR only as one squash commit, so a plain rebase replays that PR's commits and conflicts: use `git rebase --onto main <old tip> <its branch>`, where `<old tip>` is the merged PR's last head commit (`gh pr view <n> --json headRefOid`).
4. `cargo run --bin wayfinder-startup -- --done <issue>` from the main checkout, where `<issue>` is the issue number in the branch name `issue-<issue>-<slug>`, not the PR number. It refuses while a PR still sits on the branch (`--help` lists the other refusals). A Release PR's branch, `release-vX.Y.Z`, has no issue: from the main checkout, run `git worktree remove .claude/worktrees/release-vX.Y.Z` and `git branch -D release-vX.Y.Z` instead. `--done` does not know a spec's branch either: remove `spec-<spec>-<slug>` the same way.
5. Delete the remote branch: `git push origin --delete <branch>`.
6. Watch the merge commit's runs on `main` (`gh run list --branch main --commit <sha>`, then `gh run watch` on each, as background tasks) and tell Daniel of a failing test: unless the agent started Windows on the PR, it runs first there.
7. Read the last nightly macOS result on `main` (`nightly-macos.yml`). This prints the red runs of the last commit it checked, and nothing when that commit is green. Don't read the newest run alone: a night on which `main` had not moved ends green without a macOS job, even when the commit is red.

   ```
   gh run list --workflow nightly-macos.yml --branch main --limit 100 --json headSha,conclusion,createdAt,url --jq 'map(select(.conclusion | IN("", "cancelled") | not)) | .[0].headSha as $sha | .[] | select(.headSha == $sha and .conclusion != "success") | "\(.createdAt) \(.headSha) \(.url)"'
   ```

   When it prints a run, find the failing test with `gh run view <id> --log-failed` and tell Daniel the test, the commit and the run's link. That commit is usually older than this merge. When it was the `moved` job that failed, no Mac ran: rerun it with `gh run rerun <id>`. When its `macos` job is `cancelled`, GitHub had no Mac free and nothing was tested: there is no failing test to report, and the next night tries again.

   Then see whether the check still runs at all. This prints a line when no nightly run has ended green for 3 days (a night on which `main` had not moved ends green, so a quiet `main` prints nothing):

   ```
   gh run list --workflow nightly-macos.yml --branch main --status success --limit 1 --json createdAt --jq '(.[0].createdAt // "never") as $last | select($last == "never" or now - ($last | fromdateiso8601) > 3 * 86400) | "last green nightly run: \($last)"'
   ```

   When it prints one and the run above tested nothing, tell Daniel that no Mac has checked `main` since then.
8. `git pull --ff-only` in the main checkout. When plotkeeper changed, tell Daniel to stop plotkeeper (Ctrl+C) and run `npm run start`.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

When set to `yes`, PRs run through the same labels and states as issues, using the `gh pr` equivalents:

- **Read a PR**: the PR command in **Read and list** above.
- **List external PRs for triage**: `gh pr list --state open --json number,title,body,labels,author,authorAssociation,comments`. Keep only `authorAssociation` of `CONTRIBUTOR`, `FIRST_TIME_CONTRIBUTOR` or `NONE`. Drop `OWNER`, `MEMBER` and `COLLABORATOR`.
- **Comment, label, close**: `gh pr comment`, `gh pr edit --add-label` / `--remove-label`, `gh pr close`.
