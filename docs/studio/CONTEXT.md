# Studio

The shared language for the control room: the place Daniel does all agent work and keeps his understanding of it in step. The engine's language is in the root `CONTEXT.md`.

## Language

**Control room**:
The app this effort builds: the place Daniel does all agent work. It has three layers, each usable on its own: the understanding layer, the workbench and the Falinks engine.
_Avoid_: Dashboard (one view, not the thing itself)

**Understanding layer**:
The part of the control room that keeps Daniel's understanding in step with the agents' work: the turn summaries, the session Brief and the PR briefs. It works without the workbench, for any agent session.

**Wait**:
The time Daniel waits on an agent: from his prompt until the agent ends its turn, or until his next prompt if he interrupts it. Answering a permission, a question or a plan inside it does not start a new wait.

**Card**:
Retired as a turn's or a worker's explanation (danielrispler/plotkeeper#348): a **PR brief** is the explanation now. The cards stored before stay readable and none is shown. A blocked command is another thing, see **Blocked command**.
_Avoid_: Summary (read after the work, with no question first)

**Turn**:
An agent session's work on one prompt, Daniel's or a wake-up, from its first event to the agent's end of turn. It also ends when the next turn starts after Daniel interrupts it, or when the session ends. A prompt Daniel queues during a turn starts its own turn when the running one ends.
_Avoid_: Step (one tool call inside a turn)

**Turn files**:
The files a turn's agent and its workers changed, with their added and removed lines: every file that differs between the git trees the hook recorded at the turn's start and end, less the files another session's or turn's call names (unless a call of the turn itself names them too) and the files a merge brought in (those are counted as "+N merged" in the **Evidence line**). There is no external count: a hand edit of Daniel's during the turn shows as the turn's. A running turn's end tree is taken on demand. The ended turn's trees are kept under `refs/plotkeeper/turns/` so `git gc` does not prune its hunks. An agent that reports no trees has none, by its capability `turn_trees`.

**Intention**:
The latest thing the agent wrote in its own words during a turn, such as why it is about to read an issue. It stays shown, with its age, until the agent writes again, so it covers the steps that follow it. While a turn runs, its intentions are the last line of each of its responses. When the turn ends, its final response's intention becomes that response's first line, so a footer a plugin adds is never the intention. The rail shows it only while the session is Running (boxed) or Needs you (small, as "Why it asks"); at your turn the turn's Headline says what happened, and the summary's first line never replaces the intention. A side question ("ask about this") gets these intentions as context.
_Avoid_: Reason (the retired card writer's account of a step)

**Headline**:
One sentence, at most 16 words, on what a turn did, or what it waits on: an outcome, never a narration of the steps, and for a turn that ends by asking Daniel something, the ask. The turn writer is given the turn's recorded facts and writes it; code then holds it to them. A Headline that says fixed, passes or verified with no check of the turn that ended passed (or with one that ended failed) starts with "Agent says:". A Headline with a number or id the turn's material lacks is stripped and asked for once more; stripped twice, the rail shows the final response's first line. Until the summary arrives, the Headline is that line.
_Avoid_: Intention (the agent's own words while it works)

**Turn summary**:
A Headline and up to three typed Body lines, written by one cheap writer call when the turn ends, or when Daniel opens the turn if summaries are set to write on open. A turn gets one when its final response is about 150 words or more, when it ends asking Daniel something, or when it changed files; other turns show their response as it is. The writer is given the turn's recorded facts (its files with their line counts, hunks up to a cap, each check's command, result and retries) and told not to restate them. A Body line is `why`, `reported`, `open` or `ask`, at most 20 words; `ask` stays visible in the turn body, and `open` is counted in the **Turn card** and shown when its work line opens. A `reported` line reads "Agent says". A line with a number or id the turn's material lacks is dropped; numbers in the turn's diff, line counts or check results, number words and digits in a known path always pass. A summary stored before the Headline is read with its first line as the Headline and the rest as `reported` lines; the writer is not run again on it. The same call writes the turn card's fields (spec #1062): `next`, at most three things the reply asks of Daniel or leaves for him, and `did`, at most three things the turn did, each at most 14 words, a `did` item read through the same "Agent says:" rule as the Headline; and `prompts`, at most two `agent` prompts, each backed by a `quote` of the final response checked word for word, and one `suggested`, the writer's own, with no quote, each at most 12 words. Each item obeys the number-and-id rule, and an item that breaks a rule or its limit is dropped, never cut, without asking the writer again; a list whose every item is dropped is stored as none, not as an empty list. A summary stored before these fields has none of them, which differs from an empty list.
_Avoid_: Card (retired), brief (the whole session's, kept for resuming)

**Transcript**:
Claude Code's own record of an agent session, which the control room reads for the intention, the turn's responses, the branch and the context size. When it cannot be read, the session's view falls back to its steps only.

**Phase**:
A recognisable stretch of a session's work on a ticket, such as orienting, designing, implementing, checking, or waiting on a PR's CI. A session moves through phases in a usual order.
_Avoid_: Stage, step

**Estimate**:
A range for how long the agent's remaining work will take, from the typical durations of the phases still ahead. It appears only when there is enough history for the current kind of work: 20 ended agent sessions of that kind. It is always marked as an estimate and leaves out the time that depends on Daniel; while the session needs him, it shows "depends on you" instead of a range.
_Avoid_: ETA (implies a promise)

**Kind of work**:
What an agent session's work is, named by its first prompt's slash command, else by its first skill, such as `implement` or `wayfinder`. An estimate compares a session only with sessions of the same kind.

**Base**:
The state of a worktree that the next change is measured from: its commit and its files when the previous change was taken, or when the prompt or worker began. A move of the commit that is not the agent's own work moves the base instead of adding to the change.
_Avoid_: Snapshot, checkpoint (the engine's term)

**Quiz**:
The multiple-choice question a card or a turn summary carried, with the writer's key. All of it is retired: a turn's own Quiz, the Retest a week after it, Home's learning slot and the hourly cap in danielrispler/plotkeeper#347, and the cards, their Quizzes, the check cards and the self-test in danielrispler/plotkeeper#348. The turn summary is a Headline and a Body, and the stored Quizzes, Retests and learning sections stay readable.
_Avoid_: Question (an agent's question to Daniel), Learning section (retired), Retest (retired)

**Turn writing**:
What the understanding layer writes when a turn ends or a worker returns: the turn summary, the session's name, and the Brief's Goal and Design so far, and no card. A session's pieces are written one at a time, in the order they were asked for.

**Check**:
A command of a project's check list, as run in one worktree. Its runs in a turn are one check, and its last run's result is the check's. The same command in two worktrees is two checks. [Checks](behaviour/checks.md) has the rules.

**Step ledger**:
The index of an agent session's tool calls, workers' included, kept as one row per call: its tool, files (a patch has several), command or pattern, turn, subagent, duration and result or exit code, and where in the event log its start and result lines are. It holds no output; a call's details are read from the log by those offsets.

**Evidence line**:
The line under a turn's Headline that states what the hooks and git recorded for the turn: the files it changed and each ended check's last result, such as `3 files · 2 checks passed`, with "+N merged" when a merge brought files in. It opens in place to each file with its line counts, the merged files, and each check with its status, naming its worktree when it is not the session's own; a failed check opens its exit code and the tail of its output. It has no model in it, and an agent that reports no trees has none.

**Brief**:
What Daniel reads to resume an agent session he lost track of, in **Context mode**: the Goal above its fold, the other slots inside it. Slots, not prose. **Goal** is one or two lines a model writes from Daniel's prompts, again when a new prompt of his came; it is the only part a model writes. **Decisions** lists the decision history's questions and plans with Daniel's reply, and answered rounds, in order. **Open** is computed from facts, never written: the pending question, each check whose last run failed (its worktree named when it is not the session's own), files changed with no check run since, the latest turn's `open` and `ask` lines, and unpushed work or an unmerged PR; each drops out once it is settled. **Design so far** is at most five one-line design decisions with their reasons, which a model writes from the turns' `why` lines and the summaries of the cards stored before they were retired; each cites the turn or card it came from, a click on the citation opens it in the rail, and code drops a line that cites nothing or something not in the session. A session with no `why` line and no card has none. A brief stored before the slots, as prose, shows as it is until the session's next Goal.

**Where we were**:
The banner the rail opened on when Daniel returned to a session, retired into **Context mode** (spec #967, Q40), whose "since you looked" line became the session panel's **Since you looked** timeline (spec #1019). The rail's mode is decided at the selection and kept while he reads, the mode's hold.

**Context mode**:
The story rail's mode when Daniel selects a session that does not need him, held while he reads (spec #967). The session panel shows the session's name, the **turn card** at Your turn and Idle, the session card (purpose, state, touched parts with their **behaviour lines**, Show on map and any rows below it), then the **Since you looked** timeline (specs #1019 and #1151). Pressing the card's purpose opens the Goal, his last decision and one fold, "N decided · N facts · #issue", holding the issue's title, the decisions (the decision history's questions and plans, and answered rounds), Open, Design so far and the facts, each **checked** (a turn's evidence line) or **the agent's claim** (a `reported` Body line). The header's Details reveals the kind of work, linked issue, state and estimate, plus the other turns since the read point. The latest, failed and opened turns stay visible, as do Needs you with its block and a non-default permission mode. Every session shares this choice across reloads. It absorbs **Where we were** and the folded **Brief**.
_Avoid_: Context view, status card

**Turn card**:
The block that leads the session panel (**Context mode**) at Your turn and Idle (specs #1062 and #1151). It shows the newest turn's **Headline**, "You next" (numbered for several items), a line counting what the agent did and left open, then "Full reply", reply pills and a box. The count opens to the work lists. Up to two solid pills come from the agent and one dashed ✦ pill from plotkeeper. A pill fills and focuses the box. The reply controls and status appear when the card has focus, the box has text, or there is an action in progress or a result to show. Enter uses **Send** when available. A failed send keeps the draft and its reason visible after focus leaves. Older summaries omit lists and pills they lack. A turn with no summary uses its reply's first line. None while the session runs or needs Daniel.
_Avoid_: Turn banner

**Decision mode**:
The story rail's mode while the session needs Daniel (spec #967): the docked question, plan or permission with "Why it asks", a blocked command's note with the Jump, a waiting plan's plan view and, from ticket #978, a round's planning view. The rail's mode is decided when Daniel selects the session and held while he reads, in both directions; a new ask still docks at once. A new prompt, his answer in the view, or selecting the session again decides it afresh.

**Workbench**:
The part of the control room where agent work happens: terminals, tasks and Workspaces. It works without the understanding layer.

**Task**:
One piece of agent work with its own git worktree and branch, and the terminals and agent sessions running in it.
_Avoid_: Ticket (an issue on the tracker; a ticket may become a task)

**Main checkout**:
A project's original working copy, outside any task. It appears in Workspaces and can host terminals and agent sessions, but it is not a task.

**Workspace**:
A folder where Daniel can start an agent session or a terminal: a project's main checkout or a task's worktree. The name tools like Conductor, herdr and Antigravity give the same unit. It is not the keymap's `Workspace` context, which is Zed's name for the window.
_Formerly_: Place
_Avoid_: Location

**Home** (retired):
The waiting room the page used to open on, in the centre column while no session was selected. It was retired with no setting to bring it back when the **Map view** became the page's base (spec danielrispler/plotkeeper#380, [ADR 0001](../adr/0001-retire-home.md)). What it held lives in the **Session list**: the second lines of needs-you, running and unseen rows, a header for every **Project**, the header's quiet dot and "Clear landed". Stored data that names Home, such as an old stop-rule line or a Quiz answer's `surface`, still reads.
_Avoid_: Home for the page as it is now (it is the Map view), start page, dashboard

**History**:
The view in the left panel over the **Map view** that holds the ended sessions and those **Clear landed** took off the list, newest first by their last event, opened from the session list's "History · N" link or the palette's "Show history". It holds every one of them, however old, 100 rows at a time with Show older. A switch turns it to **Hidden**, of which it says only the count. One search box finds sessions by session name, project name and branch, as a case-insensitive substring, among all of them and not only the rows shown. Clicking a row selects the session, with its story as in the list; each row has a **Hide**, and an ended session's also **Delete permanently**. A session whose file can't be opened says so in its row, which opens nothing. An ended session that starts again under its id, and a cleared one at its next prompt or start, leaves History by itself. It adds no colour.
_Avoid_: Archive

**Clear landed**:
Takes every **landed** session off the **Session list** at once and leaves it in **History**, whether or not its agent still runs, after a few seconds in which Undo writes nothing. A cleared session shows no badge, chip or toast, and comes back to the list at its next prompt or start.
_Avoid_: Hide (which takes it out of History too), delete

**Hide**:
Takes one session off the **Session list** and out of **History**, into **Hidden**, after a dialog. Its data stays on this computer, and it comes back if the session starts again, or with Unhide.
_Avoid_: Delete (nothing is erased), remove

**Hidden**:
The second view of **History**, with the sessions **Hide** took away, newest first by their last event, and a search of its own. An ended one's row has **Delete permanently** too. Each row has Unhide, which puts the session back where its state says: in **History** when it has ended or is still cleared, else in the **Session list**. No other part of the page shows a hidden session, and History's search never finds one.
_Avoid_: Archive, trash, deleted sessions

**Delete permanently**:
Erases one ended session from everything plotkeeper keeps, from its row in **History** or **Hidden**, after a dialog that says what stays: commits and branches, git's own copy of saved diffs until git cleans up, the agent's transcripts, what was sent to a provider or GitHub, and, when there are any, retired cards and files plotkeeper can't read. It cannot be undone. What can't be erased yet is named in a notice, with Retry and, when only git refs are left, Forget, after which those refs stay in the repository.
_Avoid_: Delete (alone), archive, remove (but in the dialog's promise, "Removed from plotkeeper now, and from its event log once…", which spec #1521 fixed)

**Stored session**:
A session that left the server's memory for its **Session file**, a week after its last event, once it had ended or was hidden. **History** and **Hidden** list, find and count it as any other. Its next event brings it back to memory.
_Avoid_: Archived session, unloaded session

**Session file**:
The file that holds one **Stored session** whole, `sessions/<id>.session` in the data folder: a line that sums it up, which is all a list needs, then the session. It stays when the session comes back to memory, and is written again when the session next leaves.
_Avoid_: Transcript (the agent's own file), saved state (one file with every session in memory)

**Viewing slot**:
The place in the server for the one **Stored session** Daniel has open. The session reads there as any other, but is in no list and not in the saved state, and the next selection empties the slot.
_Avoid_: Cache

**History strip**:
The commits that changed a part, newest first, in its sheet’s History fold. Show older reads another page. A press brackets the parts the commit changed on its own map when it has one, otherwise on today’s.
_Avoid_: History (alone, the view of ended and cleared sessions), timeline

**Workspaces** (retired):
Retired from the page (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). The rows under each project's sessions in its **Session list** group, the home of tasks: one row per workspace of that project, each on one line: its name, then its **upstream** and **main distance**, its uncommitted files and its number of sessions. A task's branch shows only when it differs from the task's name; the main checkout's row keeps its branch and, when its default branch is behind `origin`, carries **Pull main**'s button "Pull ↓N". Clicking a workspace offers a new session there and, for a task, Remove; tasks are created here too. The sessions themselves show only in their project's group.
_Formerly_: Places
_Avoid_: Board (an earlier plan for a view of its own, which Workspaces replaces)

**Landed**:
The state of a task whose work has shipped, so removing its worktree loses nothing: nothing uncommitted, nothing unpushed, its PR merged, and its issue closed when it has one, while none of its sessions is running or needs you. Once its PR is merged, its CI is not checked. Only tasks land, never the main checkout. The control room asks GitHub when a turn ends, when the window gains focus, or on a refresh, never on a timer. It shows as "Landed — safe to delete".
_Avoid_: Done (a turn's end), finished

**Upstream** (retired):
Retired with Workspaces (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). A workspace's branch as `origin` has it. Its distance says whether Daniel's work is pushed: commits not pushed yet and commits not pulled yet. A branch never pushed has none, and shows "not pushed".
_Avoid_: Sync, remote (alone)

**Main distance** (retired):
Retired with Workspaces (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). How far a workspace's branch is from `origin`'s default branch: the commits it adds, and the commits it is behind, which a rebase would take in. On the default branch itself, it is the upstream distance.
_Avoid_: Base (a retired card's starting point)

**Git line** (retired):
Retired from the page (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). The line in the top bar on the git state of the selected session's workspace, or the main checkout's with none: its workspace and branch, its upstream and main distance, its uncommitted files and any operation in progress. The branch shows once: for a task whose branch is its name, only the name does; the main checkout's branch always shows. The tokens that say nothing are hidden. Workspaces rows carry the same tokens.
_Avoid_: Git panel (a view of its own, which the studio does not have), status bar

**Plan usage** (retired):
Retired from the page (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). An agent's plan limits: its windows, such as the 5-hour and the weekly one, each with the share used and when it resets. A window of another length, such as the 30 days of Codex's free plan, shows as its own, named by its length. An agent with several limits, such as agy's model groups, has one group each, most used first, never merged into one and never mixed with another agent's. It is read without any credential, from what the agent itself reports. The page shows no plan usage yet: the top bar spec danielrispler/plotkeeper#380 describes (story 47) names it, but it is not built. When it is, the bar's glance shows the tightest window across every agent and group, with that agent's logo; one that cannot be read says why instead of showing an old number, and a window past its reset time is hidden.

**Pull main** (retired):
Retired with Workspaces (danielrispler/plotkeeper#335); its code is in `archive/workbench/` (#415). A fast-forward of a project's main checkout's default branch to `origin`'s, from the "Pull ↓N" button on its row in **Workspaces** or the palette's action for every project. It never merges, rebases or stashes, and never touches a task's branch. With the default branch checked out it is refused, the button disabled with the reason as its title, when a session in the main checkout is running or needs Daniel, when local main has commits `origin` lacks, or when the incoming commits would overwrite a changed file; a project with nothing to pull is skipped.
_Avoid_: Sync (see **Upstream**)

**Terminal daemon** (retired):
Retired with the Tauri app (#332); it is in `archive/terminal-daemon/` (#415). The background process that owns the workbench's terminals, so they outlive the app. The app connects to it over a socket.
_Avoid_: Server (the program that serves the page, below), multiplexer

**Server**:
The `server/` library and its `plotkeeper` program, which has no window: it holds the core state, the card store and the writer, follows the event log, writes the summaries and the PR briefs, and serves the learning layer as a page on 127.0.0.1 (one per data folder, behind a token) that Daniel opens in a browser tab. It owns no terminals: the **Terminal daemon** and the Tauri app's shell that also hosted the library are retired (#332, #415). On plotkeeper's own system map `server/` is three parts (spec #473): **Server**, **Install** (`plotkeeper install` and the hook binaries' copies) and **Map, briefs and runs** (the Map view's modules, the PR briefs and the background runs).
_Avoid_: Backend, daemon (the terminal daemon is another process)

**Switchboard**:
The server's module that leads from the page to where Daniel works (spec #873, `server/src/switchboard.rs`): **Jump**, **Open in editor** and **Send**. It starts only fixed programs (`open`, `xdg-open` on Linux, Herdr's own command, herdr-core's `hc`, the chosen editor's tool, on Windows its own `.exe`, and `ps`), with arguments it builds and never through a shell; its `git` is the runner's. It owns no terminal.
_Avoid_: Launcher, opener

**Jump**:
Going from the selected session to its terminal (spec #873): "Open in <app>" in the session's header, or the `J` key (`studio::JumpToTerminal`). In Herdr.app it shows that session's agent and brings Herdr to the front; in another terminal it brings that app to the front. Only on macOS, and only when the core knows the terminal's app by name; a jump that can't happen says why in one line, such as "Herdr isn't running".
_Avoid_: Focus, switch to terminal

**Open in editor**:
Opening a file the page names in Daniel's editor (spec #873): today a turn's file rows in the rail, each with its own "Open in editor ↗" link, which opens the file in the checkout it changed in, at its first changed line once its hunk is read. The editor is the `openFilesIn` setting's: `auto` (the default) takes the first of Zed, Cursor, VS Code and a JetBrains IDE that runs and whose command-line tool can run, else the first whose tool can run, else an installed editor's URL scheme; a forced editor is used alone. On native Windows the tool is the editor's own `.exe` (#1209). The file must lie inside a checkout of a saved project, its main checkout or one of its worktrees. One that can't open says why in one line, such as "No editor found: choose one in Settings, Open files in".
_Avoid_: Reveal, jump to file (a **Jump** goes to a terminal)

**Send**:
The **Planning view**'s main answer, "Send in Herdr", which types a **Round**'s reply into a session that runs directly in Herdr.app through herdr-core's `hc send`, with the reply as one argument so quotes and newlines arrive as written (spec #967). A guard lets it through only when the session recorded a Herdr terminal id and its agent's pid, `hc get` within 5 seconds reports that pid as the terminal's foreground, the app as `claude-code`, and the state `idle` or `done`; otherwise the button is disabled and names the reason, and the copy button sits beside it. The guard is checked when the round opens, and again by the send itself, and `hc send` gets 65 seconds, above its wait for a draft of Daniel's. A send records the round answered on the page the moment it succeeds; a refusal or a failure leaves it open. Where Send can't type — outside Herdr, or with the guard refusing — the copy button reads "Copy & Jump" when the Jump knows the session's terminal, else "Copy reply" with the Jump's one-line reason; either copies the same reply, and a prompt pasted from it records the form's answers.
The **Turn card**'s box sends the same way (ticket #1069): Enter, or its "Send in Herdr", types the box's text with the generic `send` past the same guard, asked once per ended turn, after marking the session seen; no round is recorded. A sent prompt empties the box, and a failed one keeps it and says why. Where Send can't type, the box has Copy & Jump or Copy reply, copying its text, and Enter only says why, so it never copies or jumps on its own.

**Wiring**:
plotkeeper putting its hooks into an agent, such as Claude Code or Codex, only with the user's consent. Each agent found is wired, declined or not yet asked: a start in a terminal asks only about the agents not yet asked, a start with no terminal never asks or wires, `plotkeeper install` in a terminal asks about every agent found, with no terminal or with `--yes` it wires each one found that is not declined, and with names it wires those alone. `plotkeeper uninstall` unwires them all and forgets the answers; with names it unwires those alone and declines them. The user reads "connect" and "disconnect" for it.
_Avoid_: Setup, registering

**Pane** (retired):
Retired with the terminal (danielrispler/plotkeeper#335); its code is in `archive/` (#415). The window's view of one terminal of the terminal daemon. Up to two panes show at a time, when the terminal column is split; the others keep running hidden.
_Avoid_: Tab

**Terminal panel** (retired):
Retired with the terminal (danielrispler/plotkeeper#335); its code is in `archive/` (#415). A band under the terminal column that holds a plain login shell in the folder of the session shown, or the main checkout's with none, like the terminal panel of VS Code or Zed. One key shows and hides it. It sits under the pane, or under both panes of a split, at most 40 % of the column's height; it never spans the list or the rail. Each folder has one panel shell, kept by the **Terminal daemon**, so it survives restarts and keeps its scrollback when Daniel switches away and back.
_Avoid_: Bottom terminal, console

**Palette**:
The picker over every action of the window, each shown with its key, built from `keymap.json`, so it is also the list of keys. ⌘⇧P opens it. A new view or menu becomes an action in the palette, not a button in the top bar.
_Avoid_: Command menu, help

**Draft**:
What Daniel has typed into a session's prompt and not sent yet, as the studio follows his keys. The studio types into a terminal only once he has no draft there and has stopped typing for 3 seconds.

**First map**:
plotkeeper building a repository's first system map: a free scan, whose map shows at once with the agents at work on it (spec #1556), optional changes to its parts, then on **Explain my map** agents that name and describe the parts and reviewers that check them (spec #753, #1268). At Ready it saves itself as a **Personal map**, with no press to accept it.

**Part budget**:
What the free scan spends cutting a repository into parts (#1403): split up to a target of 15 parts by size, keeping an example folder whole, gather the one-file folders above it, never pass a ceiling of 28. Its units are the declared boundaries, each top-level folder's code and the root's code.

**Declared boundary**:
A part a workspace manifest, a Go `main` folder or a .NET project's folder declares: each keeps a part, splits only after other folders of similar size (it counts half its size), and gathers last.

**Remainder**:
A part made of what is left in a folder after its subfolders took parts; it keeps the folder's name ("chery-graph").

**Map draft**:
First map's build before it is saved: kept by plotkeeper in its data folder, never in the repository. Ready saves it as a **Personal map** and deletes it; Stop saves the parts written so far, or leaves nothing when none landed. A map that appears in the project meanwhile wins, and the build ends unsaved.

**Organic layout**:
The deterministic layout of a map with no saved positions: the free scan, the build, a first visit and **Arrange map** (#1362). It places zones and loose items by their links, each zone's parts in staggered rows, at the largest scale the canvas allows.
_Avoid_: Auto-layout, force layout

**Row packer**:
The **Organic layout**'s fallback for a map with no zones whose link-aware layout would draw writing captions below 12 px: standard plates in staggered rows in the map's order, actors and resized plates then placed beside their links (#1364).

**Build strip**:
The one line in the map head while First map builds: "Reading your code", then "Explore now · 6 of 16 described", then "Explore now · checking in the background", with a thin progress bar, the time left, **Details** and **Stop** (#1366, #1471).
_Avoid_: Progress bar (one piece of it)

**Described**:
A part of a Map draft whose own purpose has landed in place of the skeleton's "Not yet described.", whatever its check says. The **Build strip** counts these parts, and their plates take the live map's look (#1471). A part its writer left out, or whose writer failed, is not described.
_Avoid_: Written (its group's writer has answered, perhaps without this part), checked, ready

**Floating panel**:
The glass panel **Details** opens on the right of the map during a build, over the canvas, with the groups, their failures and Retry, and the parts' fields (#1366). Opening or closing it leaves the canvas where it is.
_Avoid_: Sidebar, drawer

**Semantic zoom**:
The map showing more or less text by the camera's scale, never by redrawing its layout (#1365): captions from 12/14 scale, short text from 12/12.5, and below that the **Overview**.

**Overview**:
The map below the ordinary caption scale: titles, links and live signals only, in bands that change at 65% and 50%, and a last one where each name keeps one line: below 33%, or below 40% while a zone is open.
_Avoid_: Minimap (a second, small map)

**Unsaved edit**:
A First map field edit the map could not take, kept in the browser for its project with its reason, under "N edits not saved · Review", with Copy, Try again and Dismiss (#1367). Try again applies it only while its part keeps its id and paths and the edited field still holds its starting value. A rename blocks only an edit to the name.
_Avoid_: Draft (Daniel's unsent prompt), lost edit

**Personal map**:
A map that is its user's alone: `plotkeeper/system-map.json` inside the repository's Git folder, where no commit, branch or tool meets it, and every linked worktree shows it (ADR 0006). Every new map is Personal, whether First map or the user's own agent wrote it. One that an earlier version kept among the project's files moves there when its project is opened. It shows before a team's map until the user chooses that one. Its parts drift when their code changes, and later commits can show thin **Fog** on its Core parts. The head says “Only you see this map”. plotkeeper keeps a backup in its data folder for **Restore your map**.
_Avoid_: Local map, private map, uncommitted map (a map Git sees but no commit holds)

**Shared map**:
The team's map: one the repository tracks, or one written into the checkout to be committed. A **Personal map** becomes Shared only at **Share with the team**, which writes it into the checkout or opens a draft PR with it, and offers the agent file's line and the CI check unticked. Until a commit holds it, or once its PR closes unmerged, **Make it Personal again** takes it back.
_Avoid_: Public map, committed map (one written and not yet committed is Shared too)

**Not verified**:
The quiet mark on a live part whose text the build left in doubt: a reviewer flag still open when it was saved, a check that did not finish before Stop saved it, or a purpose shortened to fit. **Keep this text** or an edit of the purpose clears it, and Update map rewrites it. Not the same as a **Drifted part**, whose code moved since its text was written.
_Avoid_: Unverified part, flagged part

**Law draft**:
The laws plotkeeper drafted for a map’s parts and links, which wait on the page until Daniel keeps or drops each. Drafting them pushes nothing. Keeping a law adds it on trust to the map it was drafted on, at once on a **Personal map** or a map in the checkout. On a map from the default branch a law arrives only in a draft PR, which opens at a press of its own, **Open a draft PR**. A _fill_ is one drafting of laws, for one part or for a whole accepted map, by one writer per group of parts; the page never says the word.

**Loose files**:
Tracked files that no part owns and no ignored folder holds. The map check refuses a map that leaves any, so each one gets a part or goes off the map.
_Avoid_: Unowned files, files in no part

**Drifted part**:
A part whose files changed or which gained or lost files since its text was last written or checked, which a light edit made or reshaped, or whose text has an open flag. Update map flags an item when a check finds its claim unsupported. The flag stays open until a check supports the text now shown or the item is removed. Undoing or editing supported text reopens it. Not the same as a **Staleness band**, which measures Daniel's engagement, not the code.
_Avoid_: Stale part, outdated part

**Presence file**:
The empty file `present` in the studio's data folder, kept while the window is focused, so Claude Code's Remote Control skips a phone push Daniel would see on screen. Blur, quit and the app's start delete it, and the terminal daemon deletes it when the app's connection drops, unless it dropped the app for falling behind.

**Studio log**:
The studio's own diagnostics: its errors, warnings and panics, one line each with a local time and a level, in `~/Library/Logs/dev.falinks.studio/`. Not the event log, which holds the agents' hook events.

**Decision**:
A question, plan or permission Daniel answered, an answered **Round**, or a blocked command he answered on its old card (before #572), with his answer and where he gave it: on the card, on the page, or in the terminal. A session's decisions, newest first, are its decision history; its plans are read in the plan view, the latest from the rail header's "Plan" and the others under "Earlier plans" (#901). Answered rounds join the decisions **Context mode** lists, oldest first; one kept raw is one line, its reply as typed. A plan sent back is "Sent back".
_Avoid_: Verdict (only a plan's or a permission's allow or deny)

**Blocked command**:
A Bash command an agent session tried in auto mode that auto mode blocked. Daniel handles it in his IDE or agent the regular way; plotkeeper shows no card for it (#572). Until the session moves on (the blocked agent's next call, his next prompt, or a subagent's end) the session needs you and its row names the blocked command.
_Avoid_: Denied command (a command Daniel declined)

**Risk note**:
The card writer's one line on what a blocked command would do if allowed, led by its risk level (None, Low, Medium, High, Very high or Not sure); written from the command and its folder alone, never the agent's words; advice, the choice stays Daniel's. Since the card went (#572) none is asked for, and the decision history shows those kept. The classifier's label keeps its wording, "the rule that blocked it".
_Avoid_: Verdict, rating (a risk note judges nothing: it describes)

**Identity**:
The name an agent session gets from its work: its issue, its PR and its worktree, such as "danielrispler/Falinks#480 · PR danielrispler/Falinks#490 · agent-a1b2". A name Daniel gives it replaces it.

**Session name**:
What the page calls an agent session, everywhere: the name Daniel gave it, else its prompt name, else the first words of his first prompt (up to 40 characters, cut at a word), else its identity, else its folder. The prompt name is a few words a writer call makes from Daniel's first prompt, so wake-ups never name a session; when he cancels that prompt's turn before any call, his next prompt names it again. With summaries off there is no prompt name, and the first words stand. Both keep the identity's issue in front, such as "#37 · One event internal".
_Avoid_: Title

**Context size**:
How many tokens an agent session's context holds: the input tokens of its latest model call, cached ones included, shown in its row as "85k". Claude Code's and agy's are read from their transcripts (agy's the latest `PLANNER_RESPONSE`'s `input_tokens + cache_read_tokens`, #858); Codex's from a `Stop`, which reads its rollout's latest `token_count` (#856); Qwen Code's from its `Stop` (#857); OpenCode's from its turn's end (#719); Cline's from its latest model request's metrics (#859). The control room knows no window size, so it shows no share of it.

**Context share** (retired):
Retired with the status line snapshots that measured it (#416); its code is in `archive/`. How much of its context window an agent session used, as a percentage, from the session's status line snapshot: its tokens, its window size, and Claude Code's own percent used and left. Only sessions the desktop app started saved a snapshot.

**Context warning** (retired):
Retired with the context share (#416); its code is in `archive/ui/`. A neutral note when a session's context share passed a threshold Daniel set, 30% by default, once per crossing.

**On screen**:
An agent session that is selected in a focused window. A finished turn on screen raises no note or sound. It is not the same as seen: a turn is seen only when the story rail shows it.

**Needs you**:
The state of an agent session that is blocked on Daniel: waiting for his permission, on a command auto mode blocked until the session moves on, his answer to a question tool, his approval of a plan, an MCP request for input, or the questions in a planning or triage turn's reply that plotkeeper extracted as a **Round**. A reply that ends with a question in its text blocks nothing, so it is your turn, except in a planning or triage session whose questions plotkeeper extracted: those hold it here until the next prompt, a wake-up's included, or a newer round. The round's block opens only while its turn is the session's latest and has ended, and a replay rebuilds it from the log. It is known only from the agent saying it asks, never guessed from a pause. A Claude Code plan or question can be answered from the page whenever plotkeeper runs, while the terminal's own dialog stays open; another tool's permission only while the page shows its session.
_Avoid_: Stuck (a session that is not progressing, which is a different state)

**Plan view**:
A Claude Code plan the answer hook waits on, read in the left panel in place of the story: a column of step numbers, one step at a time broken into sections (what changes, what changes how it works, what it runs, checks, its files by part, the laws on those parts), and a decision bar with the terminal's three answers. Its steps come from the plan's Markdown by fixed rules, with no model. "Back to the story" leaves it; the dock then holds one row that opens it again.
_Avoid_: Plan card (the dock's card it replaced), plan usage (retired, an agent's limits)

**Planning view**:
Where Daniel answers a **Round**, in the **Plan view**'s place when no plan waits (spec #967; ticket #978): the stepper has one number per question, the agent's label without its `Q`, or the question's position when it has no label; each step holds the question and one row per option, and the bar below answers the whole round. A row has a dot, the writer's short name and hint, a "recommended" pill on the option the agent recommends, and a **+** opening the option's trade-off in the agent's words; "write my own", "skip" and "why?", which opens the agent's whole message, sit under the rows. The recommendation is pre-selected, drawn apart from an option Daniel picked or confirmed, and a step's number is ringed once its answer is no longer the untouched default. There is no review step. A round being read shows the agent's message split by its headings, folded, with the last section that asks a question open; a failed or partial round says what is missing and leaves those parts for the terminal. "Back to the story" leaves it, and the dock keeps one row, "N questions waiting: open the planning view". An answered or closed round stays readable, each step its answer and the bar one line.
_Avoid_: Round view, question card (the docked `AskUserQuestion` card)

**Round**:
The questions a planning or triage turn's reply asks Daniel, which the summaries writer extracts at the turn's end, quoting every question, recommendation, option and the part of the reply a question builds on (its context, #1054), and giving each option a short name and hint (spec #967). Code checks each quote: a failed option or context is dropped, while a failed question or recommendation marks its question for the terminal and turns "Accept all" off. A question the agent made no recommendation on offers "Ask for a recommendation", a short follow-up prompt sent or copied the way the reply is, which leaves the round open (it is not Daniel's answer). The understanding layer keeps each round per session, after the session ends too, with its status (extracting, failed, open, answered or closed), its questions and its answer's source: the page's form, a prompt read by the terminal's rules, or a prompt kept raw. A round with at least one question that survives the check makes its session **Needs you**, through a line in the event log; one with none is closed and logs nothing. Daniel's next prompt answers an open round, from the reply the page copied or the terminal's rules, and one they can't read is kept raw and closes it; a newer round closes it unanswered. A wake-up leaves it open, and the turn the wake-up opened joins it (spec #998): that turn's round carries its questions and adds the turn's new ones, and the older round is closed as joined. The **Planning view** is where he answers it, with **Send** or a copy, and an optional notes box on the bar that goes after the answers in the reply (#1052); "why?" on a step opens the agent's message with that question's section unfolded; answered rounds join **Context mode**'s decisions.
_Avoid_: Form (the page's answers to a round), Quiz (retired)

**Planned part**:
A part named by the open plan: a part that holds one of its steps' files. While the plan view shows, the map lights the current step's planned parts with the PR brief's ring, outlines the plan's other planned parts dashed, and dims every other plate; each planned part carries the numbers of the steps that touch it.
_Avoid_: Predicted part (pre-flight's guess before work starts)

**Running**:
The state of an agent session in a turn: from Daniel's prompt until the agent ends its turn or the session ends. A session whose turn ended at its agent's usage limit, and whose agent goes on alone once that resets, stays in it, and the page calls it "Waiting for the limit to reset" (#1672).

**Your turn**:
The state of an agent session that finished its turn with nothing blocked on Daniel, even when its reply asks him something, or that started and has had no prompt yet. A planning or triage turn whose questions plotkeeper extracted as a **Round** is the exception: it is **Needs you**. Unlike needs you, it does not interrupt him: reaching it off screen raises a note that fades and a soft sound, never colour.
_Avoid_: Done (the turn ended, not the task)

**Unseen**:
A your-turn agent session whose last ended turn Daniel has not seen; going idle keeps the mark. A turn is seen on an act of Daniel's, the **read point**'s: an answer, reaching **Timeline mode**'s last turn, or about 5 seconds with the panel on screen in a focused window while he interacts with it; selecting the session is not one, and a window left open in an empty room does not count, nor does focus mode, a closed overlay or the skills browser over the rail. The row shows a filled dot and a bold name, and the strip the filled dot; "Mark unseen" in the rail's menu brings it back until he selects the session again. It is the cue for "finished, not seen", and it survives a restart.
_Avoid_: Unread, new, done until seen

**Idle**:
The state of an agent session left at your turn with no events for 2 hours or more, or, with no process to watch (no pid), in a turn or waiting on you as well. Its next event brings it back. With no pid it ends after 24 hours with no events (see **Ended**).

**Ended**:
The state of an agent session from its own end event until it starts again under its id. The control room never guesses that a session is gone, except one that has no pid to watch: after 24 hours with no events it ends with the reason `stale`, and its next event brings it back.

**Agent session**:
One worker runtime session running one agent on a task, such as a Claude Code session in a terminal. The unit the control room watches. Claude Code and agy sessions are followed fully, from their hooks and transcripts; Codex, Qwen Code, Cursor, Copilot, OpenCode and Cline sessions from their hooks (OpenCode's and Cline's, their plugins), with Copilot's transcript read only for a turn's reply and Codex's only for how a turn ended and for which subagents started and how they ended (sessions, turns, prompts and calls; every agent's turns have trees); each as far as its **agent adapter**'s **capabilities** reach.
_Avoid_: Run (alone)

**Agent adapter**:
The part of the core that turns one agent's hook lines and transcript into the studio's events. Claude Code, agy, Codex, Qwen Code, Copilot, Cursor, OpenCode and Cline each have one.

**Capability**:
What an agent adapter can report, such as a question that waits on Daniel, a permission mode, a subagent's last message or how full the session's context is. It decides what its sessions' views show: a part of the view hides when the adapter cannot report it, never by the agent's name.

**Subagent**:
An agent that an agent session, or another subagent, spawned to do part of its work, such as a Claude Code `Agent` call. It runs inside its session, not as a session of its own, and it is either a worker or a helper.
_Avoid_: Task (the workbench's unit of work)

**Worker**:
A subagent spawned with its own git worktree, or one that changes files. A helper becomes a worker at its first change. Its home is its own worktree: the one it was spawned isolated in, or the first worktree its commands name that is not its session's. Daniel follows a worker like a session, with its own brief. A finished worker folds into its parent's line as a helper does, and its session's rail keeps it in the subagent history. A worker is not a task.

**Helper**:
A subagent that is not a worker, such as a review or a search. It shows as one line under the agent that spawned it.

**Wake-up**:
A prompt that Claude Code sends, not Daniel, to wake an agent when a subagent or a background command it started returns. It names the returning task's id in markup. OpenCode's wake-up is a turn its plugin sees start with no prompt, named after every subagent whose result the turn took ("workers A and B returned"), or "background job returned" when it took none (#779). It never counts as Daniel's prompt: the turn it opens, also when it was queued, is marked as a wake-up's, and the rail labels it "Woken by" with the returning task ("worker <name> returned"), never "You asked" (#675). A turn recorded before that mark reads as Daniel's.

**Session list**:
The list at the page's right, beside the **Map view**: every live agent session, one row each, in one group per **Project**. Every saved project keeps its header, even with no live session: those groups come after the ones with sessions, as their header only. A saved project that is gone or temporary has a header only while it has a live session. A header's name is the project switcher: a press always shows that project's map, the shown project's included, and a chevron before the name, on a project with live sessions only, folds and unfolds its group (named "Sessions of <project>", with `aria-expanded`); for a project with no live session, its "⋯" holds Remove project. It shows the project's name, even folded its most urgent state (needs you over running), and the project's quiet dot, drawn as the map's mist, which lights for a broken law or a PR brief waiting, its hover naming which. Inside it the sessions are by state (needs you, running, your turn, then idle sessions collapsed last). A session belongs, for its whole life, to the project it started in: the git repository of the first folder it got (its main checkout, for a task's worktree), else that folder when it is not in git, set once by the core, so a `cd` never moves it ([sessions](behaviour/sessions.md), "A session's project"). A project with no live session whose map is inactive has a plain-weight, faint name at rest. A session row carries a token for its workspace and branch (the main checkout's branch, or the task's name and branch), with no project badge. A project with no name is named `~`. Ended, cleared and hidden sessions are not in it: a "History · N" link at its end opens **History**. A row is one line, its name then its state's shape: a yellow "!" bubble when it needs you (the only colour), a spinner while running, a dot at your turn (filled, with a bold name, while **unseen**), a ring when idle or ended, a check mark instead when its task is **landed**. At rest, selected and unseen sessions have bright names. Other session names use plain-weight muted text and brighten on hover or keyboard focus. A live session whose PR has a **PR brief** waiting adds a quiet mark in the map's mist beside its row, its hover "PR #N · brief waiting", whose press opens that brief. Only a needs-you, running or unseen row adds a second line, muted, one line cut with an ellipsis: its question's first line, its **Intention** (else its current step), or its last turn's **Headline**. Hovering a row makes it the **Spotlit session**. A quiet "Clear landed" at the list's end, shown only while a landed session shows, hides every landed row with an Undo for a few seconds, then leaves them in **History**. Running subagents nest under the agent that spawned them. When the window is narrow, or `[` folds the list in a wide window, the list is a **strip** of the same shapes, each with a short label from the session's name, distinct between sessions; hovering or pressing it opens the list over the map. `[` again brings the full list back; the fold is not saved. The top bar's needs-you chip counts the sessions that need Daniel; the top bar has no unseen chip, since the list's unseen rows say it. A finished subagent leaves the list and counts in its parent's "N done"; a failed one stays until Daniel opens it. Each row leads with its agent's logo, in one muted colour so "Needs you" stays the only colour, in every state and beside the running spinner, not instead of it; the same logo leads a row in History, and the session's header in its story. A plain terminal shows a terminal glyph. The strip, a project's header and a subagent's row carry no logo. Hovering the header's logo shows the model running the session with its agent ("Claude · Opus 5.5", "agy · Flash high"), and for an agent that reports no context size, such as Cursor or Copilot, a note saying so, so a missing size reads as expected. Only Daniel's own actions change the session he looks at: a click or key on a row, which opens its story in the left panel and shows its project's map, or a click on the list's empty space, a second click on the same row or Esc, which close the panel and leave the bare map.

**Story rail**:
The column on the window's left that tells the selected session's or subagent's story, drawn from recorded facts. The header leads with the session name and its actions. In **Context mode**, Details reveals the secondary metadata, and the session panel tells the story below the header. The turn feed described here belongs to Decision mode and a subagent's view. Below it the newest turn is shown in full, now by state: while running, what Daniel asked and what has happened so far; at your turn or idle, its **Headline** and Body lines; when the session needs him, the open question first. A turn's block is its prompt in one line, its Headline and **Body**, the **Evidence line** under it, its cards, the subagents and checks it ran, and its full response, folded. Earlier turns are folded, newest first, each to one line that opens in place. The decision history stays folded under the feed. The "Ask" mark sits on anchors (a file, a check, a subagent, a Headline) and opens the question about that fact. Below 1007 px the rail is an overlay: a spine at the window's left edge opens it, and it slides away when the pointer leaves.

**Focus mode**:
The window with the session list and the story rail folded, so the terminal takes the window. One key, rebindable in the keymap, enters it and the same key leaves it. Only two other things leave it: pressing the toast to jump to its session, and the next-needs-you key. Nothing else changes the layout, so the terminal's size never moves under Daniel's typing. While in it, a session that newly needs you shows a toast over the map's top-right corner, in the region named Notifications, instead; while the map's side area (the not placed line, the part's sheet) shows, the toast stands against its left edge instead, so it covers neither.
_Avoid_: Zen mode, full screen (the macOS window state)

**Map view**:
The page's base: one project's system map, filling the page under the top bar beside the **Session list**. The page opens on the project last viewed, else the first; the list's project headers switch it, and selecting a session shows its project's map: the project it started in, the one the list groups it under. Everything else opens in one left panel that floats over it (a session's story, History, a turn's diff, widened, a worker's log, or Settings), as the part's sheet does on the right; neither darkens the map, and only a PR brief dims it. Dragging its background pans it and the wheel or a pinch zooms it, `0` or the Fit button in its head fits it. Each project opens with its saved camera or fits on the first visit. Its personal layout can be moved, resized and arranged. Esc closes an open menu or an inline box first, then peels, in order: an open drawer, a scrubbed commit (back to now), the part's sheet, then the left panel, the overlay holding the keyboard's focus first; on the bare map it does nothing. `studio::ShowMap`, "back to the map", closes the panel (a keymap's old `studio::GoHome` is read as it). A fresh install shows one calm line in its place, a project with no map the prompt to draft one, and a project whose folder is gone says so with Remove project. Its **Ready for review** tray lists the PRs of the project that are open and not drafts; it is hidden while the left panel is open.
_Avoid_: Architecture view, graph view

**Map selection**:
A temporary set of items marked to move together in the **Map view**. Its scope is the top level (Parts outside Zones, Zones and outside actors) or Parts within one open **Zone**. Zone membership comes from the system map.

**Left panel**:
The one card that floats over the **Map view**'s left side (#385), in the part sheet's glass, never darkening the map: it holds a session's story, **History**, a turn's diff (widened to at most 780 px), a worker's log, or Settings, one at a time. Closing a panel that shows a session (its story, its diff or a worker's log) leaves the bare map with no session selected; `]` closes and opens the selected session's story and keeps it selected. Below 1007 px only one of it and the part's sheet is open. Esc closes it last of the map's layers.
_Avoid_: Sidebar, centre column (retired with Home, #386)

**PR brief**:
The stepped plain-language explanation of one pull request on the system map, written when Daniel asks for it, or, in a project he turned automatic briefs on for, when the PR becomes **Ready for review**, and kept waiting. A PR that would fog at most two parts is told as a single story; a bigger one in two to four **chapters**. It ends with at most one prediction (the check) when the change alters a flow or adds a tagged test. Distinct from **Brief** (the session-resume brief in the story rail). Daniel opens it through its **PR panel**.
_Avoid_: Brief (alone — that is the session-resume brief), lesson

**Past PR story**:
A **PR brief** written after its PR merged, only when asked. It tells the landed commit’s changes on today’s **System map**. The **PR panel** gets the **Run cost** estimate before a write. A story based on the commit and diff alone can be written again with the PR description.
_Avoid_: Recap, retro

**Merged PR to try**:
The one merged PR the tray offers in a project with a map and no story yet, so Daniel can see what a story is before a PR of his is open. plotkeeper picks it from local Git, with no model and no `gh`; opening it writes nothing. The tray heads it "Try it on a PR you may know", or, under open PRs, "Or merged:". It goes once any story is stored or Daniel dismisses it.
_Avoid_: Sample PR, demo, suggested PR

**Explain PRs automatically**:
A project's answer to whether plotkeeper may explain its PRs without asking. **On**: a **PR brief** is written when a PR is **Ready for review**, after its pushes and on opening it, and a **Map text review** follows a brief. **Off**: only when Daniel presses **Explain this PR**. **Not asked**: as off, and the **PR panel** asks, with **Explain PRs automatically** and **Not now**. A yes holds for the providers it named: once another program writes the explanations, the project is as off and is asked again. The switch in **Settings** changes it.
_Avoid_: Consent, auto mode, opt-in

**PR panel**:
The whole of one pull request, open or merged, in the left panel beside the map: its title, number, branch and head, What's new since you read, its **Chapter**s with read marks and Continue reading, Map changes with Ratify, the decisions, **Also touched** and All files. The landed commit identifies a merged PR even when two PRs share a number. Every way into a **PR brief** opens it (the tray's row, the rail's row, the session row's mark, the history strip’s Open PR, a This week PR heading, a part sheet’s chapter), and a chapter plays on the map beside it. Distinct from a brief's overview steps.
_Avoid_: Overview (a brief's own first steps), review mode

**Chapter**:
One behaviour of a chaptered **PR brief**, the kind Daniel would name ("Fog", "Broken laws"), told in three or four steps. It lights every part its behaviour crosses. The landed commit’s fog leaves a part once every chapter lighting it is read.
_Avoid_: Section, step (a step is one line of a chapter)

**Read point**:
How many of a session's turns Daniel has seen (spec #1019). The list's **Unseen** dot and the session panel's **Since you looked** both read it. It moves only on an act of his: an answer from the page (the dock's included), reaching **Timeline mode**'s last turn, or about 5 seconds of the panel on screen in a focused window while he interacts with it; each moves it over the turns that have ended, in any state, never over one still running. Selecting a session, or a glance, never moves it. The panel's snapshot keeps the read point as it was when he selected the session, so what he is reading doesn't change under him. It is stored by when the last turn he has seen started, not as a number (#1528).
_Avoid_: Seen mark, last read

**Ruled-out note**:
A path a session considered and rejected, with its reason and a verbatim quote, kept per part (spec #1134). At the end of a turn that gets a summary, answered a round or a decision, or was woken by a subagent's hand-back, one more call of the summaries writer distils the turn's notes; code keeps a note only when its quote is found word for word in the text it names, and fills Daniel's side from his prompt or the stored round or decision. Tagged **You said** (Daniel rejected it or set the constraint) or **Agent said** (the agent rejected it in its own text, unverified). A note sits on at most two parts and outlives the event log's prune. The part sheet's fold is **Ruled out**.
_Avoid_: Decision (taken: a question, plan or permission Daniel answered), rationale, dead end

**Behaviour line**:
One line, written for a part of the program a session changed, saying what that part does differently now (present tense, about 14 words, no file names), not what the agent did. A writer call writes it when the session reaches Your turn (or, with summaries written on open, when Daniel opens it), from the part's changed files' hunks in the turns no stored line covers yet; it is kept with the last turn it covers, and a later turn that changes the part makes it stale ("(earlier)"). Until it is written, the part row shows its changed files in italics. Its row's `[why?]` answers why the session went into the part.
_Avoid_: Part summary, description

**Ready for review**:
A pull request that is open and not a draft. The shell learns it from `gh pr view` at a turn's end, and at window focus and the Map view's opening within one per-repository cooldown; never on a timer. The Map view's "Ready for review" tray lists these PRs.
_Avoid_: Open PR (a draft is open too), review requested

**Ratify**:
To accept or overturn a change a PR made to the system map or a law, or a decision declared in it, offered in the **PR brief**. A **Past PR story** offers it only when some part still has unread changes from that commit at opening. A map change nobody has decided on is **not yet ratified**; it is in effect all the same, since ratifying never blocks. Overturning copies a prompt that quotes the item to the clipboard, for Daniel to paste into his agent.
_Avoid_: Approve (that is the PR review), sign off

**Map diff**:
The merged before/after picture of the system map in a **PR brief**: today's map of the default branch with what the PR added on it (a part says "New") and what it removed kept as a hollow, dashed ghost ("Gone"), a part whose own name, purpose or caption changed saying "Edited", new links bright and removed ones dashed. The brief plays on it from open to close; a PR that changed nothing on the map has none.
_Avoid_: Before/after (two pictures), history (the scrub)

**Link evidence**:
The import sites (file and line) behind an `import` link a PR adds, shown on its **Ratify** item: read from the PR's head when the brief is written and stored with the brief, never extracted live. Each site opens its code at that head.
_Avoid_: Evidence line (that is a turn's line in the rail, of files and checks)

**Part catch-up**:
One story, in the **PR brief**'s reader and shape (a single story of a few steps), of everything that landed in one fogged part since Daniel last caught up: every PR and direct push in its **Fog**, ordered by behaviour. Below the part's name and purpose, the catch-up card shows how many changes landed, the ready catch-up's title and its quiet "Must stay true" line when available. The primary **Catch up** button comes before **Mark as caught up**. Details lists the unread changes, and the gist appears after **Explain-back**. Pressing Catch up writes it if the current story is missing, and it is read while it is written: code's own pages at once, then each step as it comes. Reading it to the end clears the changes it covers and records learning on the part. The PR briefs remain available. After more fog landed, until a newer one is stored, the sheet offers the one stored for the earlier fog list, "Read the one you have", when every entry it covers is still fogged; reading it to the end clears only those entries.
_Avoid_: Catch-up (alone — the setting that writes briefs at start is the brief backfill), summary

**Refresher**:
The current map’s flows through a part, hop by hop, offered beside **Caught up**. The sheet already shows the part’s purpose, held items, laws and links. The page draws the Refresher from the map. Seeing its last row records learning and resets the **Staleness band** clock.
_Avoid_: Recap, summary, catch-up (a **Part catch-up** tells what changed)

**Staleness band**:
A muted mark along the foot of a Core part Daniel has learned. The mark gets firmer after 3, 6 and 12 weeks since his last completed brief chapter, **Part catch-up** or **Refresher** on the part. After merge, a chapter counts only on lit parts still holding unread changes from that landing. Previously stored `know` activity also counts. Parts Daniel has never learned have no band. **Mark as caught up** clears **Fog** and leaves the learning clock alone.
_Avoid_: Stale fog, age (**Fog** is what changed unseen; a band is what went unvisited)

**Gist**:
One plain sentence the writer adds to each chapter of a **PR brief** that lights a Core part, and to each **Part catch-up**: the story's whole point, as Daniel could say it back. It is checked by code and by the **Claim check** like every other item, and shown only after **Explain-back**.
_Avoid_: Summary, tl;dr, takeaway

**Explain-back**:
The optional one-line field in the end-of-story bar of a Core part's story: Daniel says the story back, then sees its **Gist** under his line and marks himself got it, partly or missed. It measures his understanding and is never shown as a number.
_Avoid_: Quiz, test, recall score

**Claim check**:
The second sandboxed call that checks each claim of a **PR brief** against the same facts the writer had. An item still flagged after one rewrite carries the mark **not confirmed from the facts**.
_Avoid_: Fact check, verification

**Partial facts**:
The mark on a **PR brief** written from less than its full facts: its diff was cut, the **Claim check** did not run, or a language in it has no extractor. One mark with a count, opening to one line per missing fact. A **Past PR story** also keeps why it had only the commit and diff when the PR description was unavailable.
_Avoid_: Partial checks (a **Check** is a command run in a worktree), not the full picture

**Also touched**:
The end of a **PR brief**'s last chapter: the files the PR changed that no chapter tells, in groups by kind (No part, Tests, Config/build, Docs, Ignored, Other), each with its counts, its files and a See the code of only them. A test file names the laws its `@law:` tags name.
_Avoid_: Other changes, the rest of the diff

**Since you looked**:
The session panel's timeline (spec #1019), under the card: one row per turn after the **read point**, newest first, wake-ups folded under the turn they followed, each row's line the writer's headline, with "▸ N earlier turns" below. Its header keeps the full count with Details closed. The latest turn, already opened turns and turns with failed checks stay visible. Details shows the remaining rows since the read point. The header's ▶ enters **Timeline mode**. **Since you read** is the corresponding term for a PR brief.
_Avoid_: What's new (a PR brief's), unread

**Timeline mode**:
The Map view's mode that shows one session at a moment of its past (spec #1085), entered from ▶ or History, left with Esc or Exit. The session panel shows the turn it is at as one card, the turn before and after as one row each; a banner says where it is, a strip along the map's foot lays the session's turns and subagents out on a clock, and the map shows only that moment, the turn's parts marked ✓ or ✗. Entering starts at the first unseen turn, else the latest; reaching the last turn moves the **read point**, earlier turns never do. It replaced Replay (#1087).
_Avoid_: Replay, play (a **PR brief**'s chapters play, in the brief player), scrub (a past commit's map)

**Since you read**:
The short story of what a push changed since Daniel read a **PR brief** in full, written from the diff between the head he read and the new one. The PR panel lists it first, as What's new, before the full brief's chapters; reading it to its end carries his read over to the new head.
_Avoid_: Delta brief, update, changelog

**Stale base**:
What the default branch changed, since an open PR's merge base, that bears on the parts its **PR brief** lights: their files, the map's laws, links, flows and paths at them, and root build manifests. The brief shows it as one line under its head; the brief itself still reads the older base.
_Avoid_: Out of date, behind main (a PR's branch count), stale brief (a brief of an older head)

**Background run**:
A headless agent run with scoped tools that plotkeeper starts on Daniel's click, inside Claude Code's OS sandbox, queued one at a time per project and cancellable from the map. It is not a session and has no terminal. The **Map text review** starts without a click for a PR by Daniel's own login that changes map text, in a project he turned automatic briefs on for, and its folder holds a PR's head, though its prompt holds none of the PR's text. [Background runs](behaviour/background-runs.md) has the rules.
_Avoid_: Session, job, a check sent to the background (a check an agent backgrounds inside its own session)

**Map text review**:
The read-only **Background run** that checks the map text a PR added or changed (parts' names, purposes and captions, held items, link reasons and law texts) against the PR's code, and keeps a verdict per item. It starts on **Review map text**, when Law draft opens a PR, or, in a project he turned automatic briefs on for, when a brief is stored for Daniel’s own PR that changed map text, and it checks the still-true text of touched parts in the same run. Ratify shows its flags. On merge, overturned and undecided flags from the last reviewed head join the project’s flags. A supporting verdict on changed text closes its flag when that text lands. Distinct from the **Claim check**, which checks a **PR brief** against its facts.
_Avoid_: Map lint, map check (the check of ownership, imports and laws), fact check

**Run cost**:
What a **Background run** takes: its API price, and for a subscriber the share of the plan's 5-hour and weekly limits it is estimated to use. It shows twice: as an estimate before the click, a range ("about 1-3% of the 5-hour window") from the last 20 recorded runs of the kind on the model the run will use, or from the calibration trials' figures for that model while fewer than 3 are recorded (Update map's comes from its own earlier runs alone, the first one on, and its line or hover says so while there is none, unless the plan is not known); and as the actual cost after it, where the run's result shows and on its row in the Background runs list, with the last 7 days' total, all projects, on the list's head. Before the click a subscriber reads "Uses your Claude subscription", with the share on hover and focus only, an API-key user the estimated dollars, and a plan not known "Uses your Claude Code login" with no dollars; without Claude Code there is no estimate (#1673). After it, a subscriber sees the share (weekly only on Ultra), an API-key user dollars, and a plan not known dollars labelled "API price". A share rests on a factor the trial measured on one plan, so it always says "about" and its hover names the date; the factor is no plan size, which Anthropic does not publish. It brings back one reading of the retired **Plan usage** (the subscription's two windows), for runs only: plotkeeper reads the plan's numbers to turn a run's price into a share, and shows no plan limit of its own. [Background runs](behaviour/background-runs.md#cost) has the rules.
_Avoid_: Estimate (a session's remaining-time range, only a run's cost before its click is an estimate of a cost), usage (except for the line beside a run button, "Uses your…"), quota

**Micro-world**:
A small interactive page, built by a **Background run** from the project's real code, that lets Daniel play with one mechanism: a flow of a part's **Refresher**, or the parts a step of a **PR brief** lights. plotkeeper checks the page before keeping it and shows it walled off from everything else it serves.
_Avoid_: Demo, simulation, explainer (an explainer is the dsh-visual page of a diff)

**Guard with a law**:
The offer at the end of the **PR brief** of a bug fix that neither adds nor changes a test tied to a **Law**: back a law on trust of a part the PR touched, or add a new law, so a check keeps the bug from coming back. It shows only when the project's map already has a law or the PR has a patch for a new law it started; the Draft laws button on a part's sheet (**Law draft**) is the way to a first law. Either starts a back a law **Background run**, and Daniel sees its test only once plotkeeper has proved it fails when the law is broken.
_Avoid_: Regression test (alone), incident drill (deferred)

**Pre-flight**:
Before work starts, the parts of the **System map** it will likely cross, framed on the map as *predicted*: from an open issue or one or two lines (named by the no-tools writer) or picked by hand. A **PR brief** of a PR that closes the pre-flighted issue, or a ticket under it, says what was expected against what the PR touched. [The system map](behaviour/map.md) has the rules.
_Avoid_: Plan, forecast, estimate (an **Estimate** is of a task's size)

**Seen**:
In the viewport (intersecting visibly, not merely built in the DOM), in a visible and focused window, with the view that holds it open. Used for PR brief rows and stop-rule counts.
_Avoid_: Shown (when it meant DOM-built), rendered

**System map**:
A project's own plain-language description of its system, kept in its repository as `system-map.json`: its parts, outside actors, links, ignored paths, laws and, optionally, flows. [The system map](behaviour/map.md) has the rules.
_Avoid_: Architecture diagram, model

**Part**:
One of 6 to 15 named pieces of a system on its system map, owning a set of file paths. Its id survives a rename.
_Avoid_: Module, component, crate (a part may hold several, or sit inside one)

**Zone**:
A named group of parts on the system map, drawn closed (one plate) or open (a frame with its parts), opened and folded by its corner button. It owns no files and has no tier and no laws of its own; its sheet shows its parts' laws and fog. A part names its zone by id.
_Avoid_: Group (already names the imports report's groups and First map's writer groups), Zoom (the camera's word only)

**Outside actor**:
A named thing the system talks to that owns no files in its repository, such as the agents, the writer or GitHub.

**Purpose**:
A part's job on the system map, in one or two sentences of at most 240 characters; the detail goes into its held items or the area's doc.
_Avoid_: Description (version 1's field, which a conversion makes the purpose)

**Held item**:
A named thing a part holds, in one sentence of at most 140 characters, with its key files when it has any; a part holds at most eight.

**Link**:
A declared connection on the system map between two parts, or between a part and an outside actor. Each has a **link kind**, and every kind but `import` a reason.
_Avoid_: Edge (a computed edge)

**Link kind**:
What joins a link's ends: `import`, a code dependency the extractors can prove, or one of the run-time kinds no extractor sees, `http`, `spawn` and `file`.

**Run-time link**:
A **link** of a kind no extractor sees: `http`, `spawn` or `file`. Each carries a reason, which `import` links do not. Drafting new ones is a later spec's (danielrispler/plotkeeper#935).
_Avoid_: Link reason (the text a run-time link carries), dynamic link

**Read part**:
A part at least one of whose files a named extractor reads. The link check compares links with computed edges only between read parts.

**Proven import link**:
An `import` link between two read parts, which a computed edge runs its way. An **unproven** one has an end that is not a read part, such as a part in a language no extractor reads, or runs from a part that owns an **Unsure file** to a part that owns one of its candidates, and passes the check, counted apart.

**Computed edge**:
A dependency between two parts that an extractor read from the code. It is a hint, never drawn; the links are what the map shows.

**Extractor**:
A reader of one language's code, or of one kind of build manifest, that tells the map which tracked file depends on which. A map names the ones it uses in `extractors`, such as `rust-modules` or `typescript-imports`.
_Avoid_: Adapter (an **Agent adapter**)

**Unsure file**:
A file an extractor reads but cannot resolve with certainty: an import in it could name more than one target.

**Flow**:
A named path of behaviour across the system, as ordered hops along links, each with one plain sentence.

**Law**:
Something that must stay true, in one plain sentence, attached to a part, a link or a flow. It is backed by a check when a tagged test stands behind it, and on trust when none does.
_Avoid_: Invariant, rule

**Loosening**:
A change to the system map in a PR that clears a problem the map check finds in that PR's code against the default branch's map: a law removed or moved from `check` to `trust`, a link added for an import in a file that already existed, paths moved over files that already existed, a file added to `ignored`, or an extractor dropped. A new file placed by the map is not a loosening. `plotkeeper map check --base` notes each one and never fails on it.
_Avoid_: fitted map, map override

**CI on the default branch**:
The latest finished run, on a project's default branch, of the CI job that runs its law tests. The studio asks GitHub for it, never on a timer. It is not a check: a check is run in a worktree.
_Avoid_: Check (a command run in one worktree), main's build

**Broken law**:
A law backed by a check whose tagged test failed in the latest CI on the default branch, read from the run's failing tests and their files. It marks the law's part, without naming the law, and is a loud colour, as Needs you is, and, on the map, the agents where they work, whose colours are never those of Needs you. A red run whose law tests failed in no tagged file, or never ran, is no broken law.

**Tier**:
How much of a part Daniel wants in his head: Core, Interface-only or Black box. The system map holds each part's default; his own choice is his state, outside the repository.

**Fog**:
A cool mist on a part with changes Daniel has yet to catch up on. It follows the local default branch when it contains the fetched default tip, and otherwise follows `origin`’s default branch. With no `origin/HEAD`, it follows the local default branch. Commits without readable maps are placed by path on the measured map as thin mist, including on a **Personal map**. With readable maps, changes to laws, links, flows or ownership can earn thick mist. Core shows both strengths, Interface-only shows thick, and Black box shows neither.
_Avoid_: Stale, unread, debt

**Next to read**:
The misted part the server ranks first by thick mist, then most unread changed lines, most distinct dependent parts and alphabetical part ID. Its plate carries full-strength **Fog** and a bright rim, and its mist slowly fades and brightens when motion is enabled. A closed zone carries that mark for the part inside it. **Start with** uses the same pick and reason while there is mist, and returns to this week’s starting part when it clears.

**Footprint**:
Every **Part** a session's **Turn**s of the last 7 days changed, its **Worker**s' files included, drawn on the **Map view** as corner brackets just outside each plate: firm for the parts of its **Now** turns (with a Running session's edit in flight), faint for its other turns'. A turn counts when its end, or its start if it never ended, is within 7 days, whatever files it still holds; files owned by no part and ignored files mark nothing. Only the **Spotlit session**'s footprint shows, one at a time.
_Avoid_: Trail, history (**History** holds the ended and cleared sessions)

**Avatar**:
One agent at work, on the **Part** where it works: a round disc with its agent's logo at the plate's top right corner, on the live map, the free map and the **Map draft**. A marked session's own agent has one (Running, Needs you, or Your turn or Idle while unseen), and so has each running subagent of any session, a smaller one; never an Ended one. An agent stands on the part of the file it last touched. Its look says its state: reading, editing, needs you or finished. Up to three stand in a row, each keeping its seat, and the others wait in a count, "+3", which opens the list of everybody there. When it moves to another part it travels there, along the drawn line when there is one (#1565). Pressing it opens the session's story, or the subagent's log. It replaced the count of sessions on a part (#1563).
_Avoid_: Session badge, agent chip (both retired), mark, pin

**File pixel**:
A small square on a **Part**'s lower edge for one file of it that an agent on the map changed in its **Now** turns, in the colour of the agent that changed it last. It stays when that agent goes on to another part, dims to half once the agent is finished, and goes with it.
_Avoid_: Dot, commit mark (a commit's changes are **This week**'s brackets)

**Not placed line**:
The one line beside the **Map view** for the sessions that need Daniel while the agent that needs them stands on no **Part**, "N need you · not on the map" (#694). Pressing it opens the story of the next such session after the open one, wrapping. It shows nothing for the other unplaced sessions, which the **Session list** already marks, and it is not a list.
_Avoid_: Not placed list (retired)

**Now**:
A session's latest **Turn** and every turn of it within the 7-day cut whose spawned subagents still run; the **Map view** reads it for the **Footprint**'s firm brackets and the **File pixel**s. A turn that spawned a running subagent counts all of its files, a finished sibling's included, whether or not it is the latest; once its last subagent finishes it drops back to past unless it is the latest. A subagent with no event for 2 hours, or whose spawning turn is unknown or older than the cut, does not count.
_Avoid_: Current turn

**Spotlit session**:
The session the **Map view** turns to, with its **Footprint**: the one whose row in the **Session list**, **History** or a part's agent list, or whose **Avatar**, the pointer or the keyboard's focus is on, else the one open in the **Left panel**; none while a **PR brief** plays or a past commit shows. While it is pointed at, not only open, its **Avatar**s stay lit under a tag with its name and state and the other agents dim. A hover ends when the pointer leaves it, and also when the row or the avatar leaves the page or its session leaves the shown project.
_Avoid_: Focused session (**Focus mode** is the layout), isolated session (isolation means a Worker's worktree)

**plotkeeper**:
The project and its repository (`danielrispler/plotkeeper`). The app it builds is named Studio; the program that serves its page without the app is `plotkeeper` (see **Server**).

**Falinks run**:
Several agent sessions coordinated by the Falinks engine on one repository.

**Data source**:
A place the control room learns about agent sessions from, such as a worker runtime, Git, GitHub or the Falinks engine. The control room works fully without the Falinks engine as a data source.

**Project**:
A repository on plotkeeper's saved project list: added the first time a session starts in it (its **Main checkout**, the session's project), kept after its sessions end or are hidden, and removed only by Remove project (a folder inside a repository that an earlier build saved is replaced by the repository at start-up). A folder under the system's temporary folders (`/tmp`, `/var/folders`, and their `/private` paths) is temporary and never added; one saved earlier stays saved, marked temporary. A project whose folder was moved or deleted is gone: it stays saved, says so, and can still be removed. The session list hides a gone or temporary project while it has no live session, and a gone one comes back when its folder does.
_Avoid_: Workspace (a checkout inside a project), repository list (it is plotkeeper's own list)

**Settings**:
Daniel's choices for the studio, kept in `settings.json` in its data folder, in Zed's format: zoom, the terminal's font size, the summary writer with its model and effort (`summaries`), the OpenAI-compatible API's base URL (`summaries.base_url`), the brief backfill's window (`briefBackfill`), the PR brief writer's model (`prBriefs.model`) and, per project, whether its PRs may be explained without asking (`prBriefs.projects`, else `prBriefs.auto`). The page sets the writer's, the editor Open in editor uses, and the shown project's answer to automatic explanations (the Switchboard section): its writer section (`ui/writers.ts`, in the Settings panel the top bar's gear opens) saves the writer, model and effort once its Test passes, and the base URL; it also takes the Anthropic and OpenAI-compatible API keys, which are kept in the macOS Keychain, the Secret Service on Linux, or the Windows Credential Manager, never in `settings.json`. Daniel edits the rest in the files, in his editor. "Settings files" means `settings.json` and `keymap.json` together: the studio reloads either when saved, and a file that does not parse is reported while its last good version stays in effect.
_Avoid_: Preferences, config

**Sounds**:
The `sounds` setting, on by default: a sound when a session newly needs Daniel, and when a turn ends off screen. A needs-you sounds with its toast, at once; unfocused, the sound plays with the notification. A session on screen makes none.
_Avoid_: Alerts, chimes

**Keymap**:
Daniel's shortcuts for the studio, kept in `keymap.json` beside the settings, in Zed's format: keystrokes bound to actions, by context.
_Avoid_: Keybindings, shortcuts file

**Explanation language**:
The human language of briefs and questions: English for now, no longer Hebrew (danielrispler/Falinks#463), in plain words at Daniel's level. Code terms are in backticks.

**Prior art**:
How the benchmark tools already solve a standard shell or workspace problem, such as sidebar hierarchy, worktree navigation, branch switching or history. The benchmark tools are herdr, cmux, Workmux, AgentsRoom, T3 Code and Cursor's parallel background agents, with Zed second for editor chrome. The studio copies their proven pattern for these decisions and keeps its own design for the understanding layer. Prior-art notes live in `docs/studio/research/`.
_Avoid_: Competitor analysis (the point is proven patterns to adopt, not a market comparison)
