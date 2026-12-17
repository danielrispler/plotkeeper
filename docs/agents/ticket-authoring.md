# Issue tracker: ticket authoring

Read this file before you create, edit or resolve an issue. For lookups, claims and Wayfinder startup, read `docs/agents/issue-tracker.md`.

## Write commands

- **Create an issue**: `gh issue create --title "..." --body-file <path>`
- **Comment on an issue**: `gh issue comment <number> --body-file <path>`
- **Edit an issue body**: `gh issue edit <number> --body-file <path>`
- **Apply or remove labels**: `gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- **Close**: `gh issue close <number> --comment "$(cat <path>)"`. `gh issue close` has no `--body-file`, so read the comment from the file.

Route every issue or comment body through a file. Write the body to a scratchpad file, change it with the Edit tool, and publish it from the file. Do not post a body inline or rewrite it with a script: inline bodies break on shell quoting, and scripted string replacement fails on stale text.

## When a skill says "publish to the issue tracker"

Before you publish a labelled issue, run the preflight in `docs/agents/triage-labels.md`. Then create a GitHub issue.

### Repository-specific `to-spec` confirmation

Synthesize the complete draft independently from the settled conversation and repo evidence. Before publication, confirm the proposed testing seams with one focused question unless they were already explicitly agreed in the current conversation. Show the proposed checks and their limits, and wait for the answer before publishing. This confirmation concerns testing seams; preserve the settled design rather than reopening a design interview. The installed skill remains unchanged.

### Repository-specific `to-tickets`

The installed skill remains unchanged. Where it and this file differ, follow this file:

- **Template.** A ticket has `## Parent`, `## What to build`, `## Acceptance criteria`, `## Reading` and `## Touches` (**Ticket context** below). File paths go in Reading and Touches, where the skill's template has none.
- **Edges.** Link each ticket to its spec as a sub-issue and add its blockers as native dependencies (**Wayfinder tracker operations** below), in place of the skill's `## Blocked by` section. A ticket waits only for what it uses, whatever its place in the build order. In the breakdown table each blocker carries its reason, `file: <path>` (the two tickets share that **Files** path) or `uses: <what>`; an edge with neither is removed. When the reason is `file:` and the edge is on the longest chain, which `--publish` prints, first try moving the shared piece into the other ticket. In #753's breakdown a guard sat in the ticket before the one that rewrote its code, and its edge put that ticket on the longest chain; another ticket waited on one it used nothing from (#770).
- **Checks that need CI.** A ticket whose check needs CI, such as a new CI job or tests only another platform runs, runs as its own non-draft PR before `/implement-spec` (Windows needs no PR: `gh workflow run windows.yml --ref <branch>`), since the integration PR stays a draft and `studio.yml` skips drafts (`issue-tracker.md`, Claim). In spec #510's first breakdown, the ticket adding a Linux job was to post its failures from inside the run, and four tickets waited on it for Linux CI.
- **Breakdown critic.** After drafting the breakdown and before showing it to Daniel, run one round of a fresh-context critic on it, picked as the spec critic is (`learning.md`, "Critic and veto gate"): write the spec, then the breakdown with each ticket's route, blockers and **Files**, to one file, and run `node scripts/agents/delegate.mjs pick critic --breakdown <file>` from the repository's root. It runs Gemini, or names Opus at `high` and prints its prompt for a fresh subagent. Its brief points it at **Routing** in `issue-tracker.md` and these `to-tickets` rules, and asks for routes that break the five cheap rules or the effort rule, Risk isolation cuts that route nothing lower, checks that need CI, places the breakdown departs from the spec's plan, and choices left open that are Daniel's. Fix the valid findings, then show Daniel the fixed breakdown with one line per finding, fixed or rejected and why. The critic does not run again on the fixes. After fixing, re-route every ticket a fix touched by the five cheap rules and the effort rule: in #753's breakdown a fix settled a ticket's open rules and its route stayed `strong` (#770). In #720's breakdown Daniel caught two tickets both `strong·high` after a Risk isolation cut, and #510 left a ticket's choices open at `medium`.
- **Coverage.** List each Testing Decisions item and each doc of the spec with the ticket that owns it, and check that ticket's **Files** names the item's file, such as `scripts/snap/fixtures-map.ts` for a snap fixture. A missing path also hides an overlap from `--publish`. In #753's breakdown two tickets left out the snap fixtures the spec asked for (#770).
- **Agreed breakdown.** Show each ticket's route in the breakdown, so Daniel approves routes with the granularity. When Daniel approved the ticket list, its edges and its routes in the current conversation, publish it; the skill's quiz is for a breakdown he has not seen.
- **Risk isolation.** Slice by risk as well as by layer. When a small part of a ticket carries its risk (a stored or wire type, persistence, a queue, concurrency, the redraw model) and the rest is routine, move that part into a ticket that is `strong` anyway, or cut it into one ticket of its own that the rest is blocked by, so the rest routes lower (`issue-tracker.md`, Routing). Cut only when all of these hold: the rest is about three source files or more besides tests and docs; the risky ticket writes out the seam the rest reads (the wire fields, the stored shape); and each ticket stays verifiable by its own tests. Otherwise keep one ticket at the higher tier. A refactor of existing code that the spec names and existing tests cover becomes its own ticket when it routes lower or unblocks parallel work, as #753's one-file refactor of `map_review.rs` could have (#770). This is an exception to the skill's vertical slices, like its wide refactors.
- **Route draft.** For the next five specs, on publishing, comment once on the spec with one line per published ticket, starting exactly `Route draft:`: the ticket, its first drafted route, its published route, and what changed it, or `unchanged`. For example `Route draft: #702 strong·high → medium·medium — Daniel: the server half moved to #701`. After the fifth spec, compare the drafts with their `Route outcome:` lines and decide whether to keep this rule. The **Route outcome** query in `issue-tracker.md`, matching `Route draft:`, lists them.
- **Shared docs.** A file that most tickets of a spec would edit, such as `README.md`, goes to one closing ticket blocked by the tickets it describes, so parallel implementers never meet in it.
- **Behaviour docs.** A ticket that changes behaviour updates that area's doc under `docs/studio/behaviour/` (or `plugin.md`, `settings.md`) and names it in Touches, not `README.md`.
- **Labels.** `ready-for-agent`; `needs-triage` for a ticket that holds a choice of Daniel's.
- **Publish.** Write each ticket's body to its own Markdown file in one scratchpad folder, with a manifest, `tickets.json`, beside them. Then run `cargo run --bin wayfinder-startup -- --publish <folder>` in place of `gh` calls by hand. The manifest names the spec and, for each ticket, its body file, title, labels and the files of the tickets that block it (`blocked_by` may be left out):

  ```json
  {"parent": 102, "tickets": [
    {"file": "01-rail.md", "title": "Studio: ...", "labels": ["ready-for-agent"]},
    {"file": "02-cards.md", "title": "Studio: ...", "labels": ["ready-for-agent"], "blocked_by": ["01-rail.md"]}
  ]}
  ```

  The run first checks that the spec is open, every body for `## Reading` and `## Touches` with its **Files**, **Session** and **Route** lines (a Route line not shaped `<tier> · effort <effort> — <reason>` with a reason, a tier other than `strong`, `medium` or `cheap`, an effort other than `medium` or `high`, a `cheap` route whose **Files** names a path under `ui/` or `scripts/snap/` or an `.html` or `.css` file, an `effort high` whose reason names none of persistence, stored, queue, concurrency, wire, redraw, layout, handler, trust boundary or untested edge case, or a `cheap` route whose **Files** names more than three source files, not counting Markdown, paths under a `tests/` folder, `tests.rs` files and `.test.` files, is refused), every body for a global install to run (`cargo install`, `npm install -g` or `npm i -g`, or with `--global`, `brew install`, `rustup component add`: auto mode blocks it mid-run, so hand Daniel the install before `/implement-spec` starts), every pair of tickets whose **Files** name the same path, or a folder and a path under it, with no blocker path between them in either direction (Markdown and `system-map.json` are left out; **Shared docs** covers those), every label against the repository, and every blocker for a file of the manifest and for cycles. Any problem stops it before an issue exists, naming the file. Before writing, it warns on stderr, never refusing, on a `strong` route whose reason names none of those risk terms and none of the words open, choice, choices, undecided or Daniel, and prints the longest blocker chain, marking each edge on it with the **Files** paths its two tickets share (**Edges** above). Then it creates the issues blockers first, links each to the spec as a sub-issue and adds its blocked-by edges (**Wayfinder tracker operations** below), and prints one row per ticket: its file, issue number and blockers. It records each write in `<folder>/published.json`, so after a failure, fix the cause and run it again: it does only what is missing.

## Spec and ticket constraints

- **Sourcing.** Each number, code reference and decision claim that a decision, scope or estimate depends on cites its source: a `path:line` at a named commit SHA, a comment permalink, or a command that reproduces the number. A decision claim links the resolution comment, not a bare issue number. A decision recorded in a spec body has no resolution comment; cite that spec's section by name instead (e.g. "#45, Out of Scope"). Prose reasoning and background figures that no decision rests on need no citation.
- **Session logs, retros only.** A retro may cite a session log as `<session-id> L<line>`. Logs live only on the maintainer's machine, so quote or summarise the cited content inline. Other specs cite durable sources only.
- **Nested agents.** A ticket that launches nested agents (`claude -p`, Codex) still runs in auto mode. Its nested runs arrive as blocked commands: the agent stops at each one and guides Daniel through it, then carries on (`issue-tracker.md`, Claim). Say in the ticket which commands will need him.

## Ticket context

Resolve meaningful tickets when their agreed work and verification are complete. Follow `docs/agents/learning.md` for the optional explanation suggestion; explanation and readiness confirmation are not closure prerequisites.

Every new Wayfinder ticket must include `## Reading` before linking it to the map. List relevant current decision resolutions and research artifacts by name, with one short reason per link. Use comment permalinks for specific resolutions. When no prior material applies, write `None — no prior decisions or research required.` Reading links are a starting set, not a limit on investigation; preserve the ticket's question, scope and stop condition.

Every new ticket must also include `## Touches`, so parallel planning can spot conflicts without reading the code. List three things, one line each:

- **Files:** the main files or modules it edits, each in backticks. This is a best-effort planning hint, not a scope limit. Write `new` right before a path the ticket creates (a new `core/src/ledger.rs`): `wayfinder-startup` warns about any other path of a claimed or ready ticket that is not in the checkout.
- **Session:** `auto mode`. Every ticket runs in auto mode; a ticket that launches nested agents adds `, with blocked commands` (see **Nested agents** above).
- **Route:** `<tier> · effort <medium|high> — <reason>`, for example `- **Route:** cheap · effort medium — renames one wire field in three tests, no stored type`. `/to-tickets` drafts the tier by the five cheap rules and the effort by the effort rule, both in `issue-tracker.md`, Routing: `medium` unless the reason names a risk.

Add or refresh `## Touches` alongside `## Reading` before starting an existing ticket.

A criterion that asks for a screenshot asks for it saved under `local-evidence/<batch>/screenshots/` and listed by path in the PR. Agents cannot attach images to a PR.

Before starting an existing ticket, add or refresh its reading section. When resolving, reopening or changing a decision, refresh reading links on affected open tickets and on tickets entering the frontier; replace superseded pointers without copying the decision detail. When a ticket depends on a repository rule, link the rule's doc section rather than restating it, so a rule change leaves the ticket current. Ticket creation and resolution are complete only after these context updates. Backfill the currently eligible tickets first; other existing tickets are updated as their prerequisites settle or before work begins.

## Wayfinder tracker operations

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body. `gh issue create --label wayfinder:map`.
- **Child ticket**: an issue linked to the map as a GitHub sub-issue (`gh api` on the sub-issues endpoint). Where sub-issues aren't enabled, add the child to a task list in the map body and put `Part of #<map>` at the top of the child body. Labels: `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once claimed, the ticket is assigned to the driving dev.
- **Blocking**: GitHub's **native issue dependencies**, the canonical, UI-visible representation. Add an edge with `gh api --method POST repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by -F issue_id=<blocker-db-id>`, where `<blocker-db-id>` is the blocker's numeric **database id** (`gh api repos/<owner>/<repo>/issues/<n> --jq .id`, _not_ the `#number` or `node_id`). GitHub reports `issue_dependencies_summary.blocked_by` (open blockers only, the live gate). Where dependencies aren't available, fall back to a `Blocked by: #<n>, #<n>` line at the top of the child body. A ticket is unblocked when every blocker is closed.
- **Resolve**: `gh issue comment <n> --body-file <path>`, then `gh issue close <n>`, then append a context pointer (gist + link) to the map's Decisions-so-far.
