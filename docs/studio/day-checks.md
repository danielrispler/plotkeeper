# Daniel's day of checks

Every by-hand check that is left, in one list, in the order Daniel meets them during one normal working day in the studio. It merges the round 5 checks (danielrispler/Falinks#517), the round 6 checks (danielrispler/Falinks#565), danielrispler/Falinks#521's live check, the real model calls (`real-calls.sh`), danielrispler/Falinks#578's evidence and the test-day note for danielrispler/Falinks#471 and danielrispler/Falinks#321. A ticket that adds a by-hand check adds it here, at the point in the day where it happens.

Tick a box when the check holds. When one fails, note it under the item and report it on its ticket. The day ends with one note on danielrispler/Falinks#599 (section 6).

Two tickets share the list. danielrispler/Falinks#598 runs every check that can be staged, in a guided session before the day; danielrispler/Falinks#599 is the day of use and takes the rest. Each section names its ticket.

The day itself is danielrispler/Falinks#321's test ([resolution, "Done when"](https://github.com/danielrispler/Falinks/issues/321#issuecomment-6493004697)): one normal day on Falinks that includes coding, with no other terminal app open. An editor's built-in terminal counts as one.

## 1. Before work: build, upgrade, real calls (danielrispler/Falinks#598)

### Build the new app

In any terminal, for the last time today:

```sh
cd /Users/danielrispler/work/Falinks
git switch main && git pull --ff-only
npm ci
npm start
```

`npm start` builds `Studio.app` and `plotkeeper-hook`, then opens the app. Quit the old app first if one runs. From now on, work only in the studio's terminals.

- [ ] **danielrispler/Falinks#555:** if the app offers a daemon upgrade, accept it. Every terminal revives.

  2026-11-11 (danielrispler/Falinks#598): no upgrade was offered. `PROTOCOL` is still 1, so the Nov 6 daemon (from before danielrispler/Falinks#555) kept running, and its folder and socket stayed `rwxr-xr-x`. Its fixes apply only once a new daemon starts (danielrispler/Falinks#601). On 2026-11-12 Daniel killed it by hand; the app started daemon 7414, revived all 4 terminals (3 `claude --resume <id>`, 1 login shell), and the folder and socket are now `drwx------` and `srw-------`.
- [x] **danielrispler/Falinks#555:** the data folder is `drwx------` and the socket `srw-------`:

  ```sh
  ls -la ~/Library/Application\ Support/plotkeeper/
  ```

- [x] **danielrispler/Falinks#466:** the bundle places and signs `Contents/MacOS/studio-terminal-daemon`:

  ```sh
  codesign --verify --verbose /Users/danielrispler/work/plotkeeper/target/release/bundle/macos/Studio.app/Contents/MacOS/studio-terminal-daemon
  ```

- [ ] **danielrispler/Falinks#464:** a rebuild that brings no daemon upgrade leaves the daemon running: its pid is the same before and after `npm start`.

### Start the real model calls

In a studio terminal, outside auto mode:

```sh
cd /Users/danielrispler/work/Falinks
archive/real-calls.sh
```

It writes every output to a new `local-evidence/2026-11-09-round-5/real-calls-<time>/` folder, with its own terminal output in `run.log`. It runs on Daniel's subscription and takes a few minutes; carry on while it runs. It also rebuilds the `StudioRepro` app for danielrispler/Falinks#543 and quits, kills and crashes it. Dismiss the "quit unexpectedly" dialog if it shows; the live app is never touched.

Check the results when it ends:

- [x] **danielrispler/Falinks#518:** `518-real-card.txt` carries no plugin footer; the script greps for one and says so in `run.log`.
- [x] **danielrispler/Falinks#583, the quiz before and after:** compare the new `526-summaries.md` with the earlier run's `local-evidence/2026-11-09-round-5/real-calls-20261110-153629/526-summaries.md`.
  - An orchestration turn (a merge, or an `/implement-spec` status) gets no learning section.
  - The other turns' questions ask why or how something works, and no answer is guessable by its length.
  - A guessable key is asked once more (**Calls:** 2). A second guessable reply shows as "**No learning section.**" under a "**Logged:**" line naming it. A turn with nothing to teach shows "**No learning section.**" with no logged line.
  - Weak questions are the trigger to try a larger model, which reopens danielrispler/Falinks#526's decision 14 (Daniel's call).

  2026-11-11 (danielrispler/Falinks#598), `real-calls-20261111-182912`: the two status turns got no learning section and no logged line; the one question asks why, with balanced options. Daniel: good enough, decision 14 stays. The main idea above the question gives its answer away: danielrispler/Falinks#600. Not covered by this run: a retry (**Calls:** 2), a **Logged:** line, an `/implement-spec` turn.
- [x] **danielrispler/Falinks#526:** judge the summaries, and record their time and cost on danielrispler/Falinks#526. 2026-11-11: pass; [time and cost](https://github.com/danielrispler/Falinks/issues/526#issuecomment-6822741182).

### danielrispler/Falinks#521: the status line wrapper

- [x] Start a session in the studio. Find its `claude` process and check `--settings` wins over `~/.claude/settings.json`:

  ```sh
  pgrep -fl 'claude' | grep -v grep
  ps -o args= -p <claude pid>
  ```

  The arguments show `--settings` with `workbench/statusline.sh` (archived in #416). The session's usage file updates after a turn:

  ```sh
  ls -l ~/Library/Application\ Support/plotkeeper/usage/
  ```

  The status line looks the same as before, padding included. If `--settings` does not win, stop and report on danielrispler/Falinks#521: that reopens its decision 5.
- [x] Then, with Daniel's approval, remove the danielrispler/Falinks#481 line from `~/.claude/statusline-command.sh`. It is the line copied from `workbench/statusline-usage.sh` (archived in #416), line 4, after `input=$(cat)`. Check the top bar's usage still updates from a studio-started session, and that it matches `/usage`.

  2026-11-11 (danielrispler/Falinks#598): line removed; the usage file still updates per turn. The week matched `/usage` exactly. The 5 hours read 5 % in the top bar against 7 % in `/usage`: the top bar shows the last status-line snapshot (6 % at 18:40), which lags `/usage` between turns, as danielrispler/Falinks#481 designed.

## 2. First look at the new window (danielrispler/Falinks#598)

Before opening any work, with the app maximised on the laptop screen.

- [x] **danielrispler/Falinks#566:** the window reads calmer: sections are told apart by fill, not lines, and the terminal reads as the main thing. Only "needs you" is in colour.
- [x] **danielrispler/Falinks#566:** the native title bar is gone. The traffic lights sit at the top bar's start and do not cover anything; dragging the top bar moves the window, and double-clicking it zooms it.
- [x] **danielrispler/Falinks#566:** every button reacts to hover and press. Tabbing to a button or field shows a grey ring, never macOS blue. Scrollbars in the list and the rail are thin.
- [x] **danielrispler/Falinks#573:** maximised, with one terminal, the list shows in full, the rail stays on screen, and the terminal has at least 100 columns (hover its header, with nothing selected, for the grid size).
- [x] **danielrispler/Falinks#573:** narrow the window slowly. The list folds to its strip first, then the rail narrows, then the terminal loses columns, and only last does the rail become an overlay. In the overlay, the top bar shows the selected session's state, and its open question when it needs you.
- [x] **danielrispler/Falinks#572:** at strip width, no two strip labels read the same. Hovering the strip opens the list over the terminal; the terminal does not move or resize.

  2026-11-12 (danielrispler/Falinks#598): 14 and 15 pass, but Daniel finds the narrow layout ugly, wants the rail overlay to open on hover like the list's strip, and finds the rail too full of text to read. Follow-up: grilling danielrispler/Falinks#603.
- [ ] **danielrispler/Falinks#524:** saving `settings.json` changes zoom and font size live. ⌘=, ⌘- and ⌘0 reach the window and are not taken by a menu.

  2026-11-12 (danielrispler/Falinks#598): **failed.** ⌘, opened nothing (no `settings.json` was created), and ⌘=, ⌘- and ⌘0 did not zoom. Cause not found yet. The palette's "Zoom in" and settings actions work, so it is the keys. ⌘, worked on 2026-11-12 (§3, danielrispler/Falinks#575).

## 3. Morning: start the day's sessions (danielrispler/Falinks#599, except where a section names danielrispler/Falinks#598)

Open the sessions for the day's work: at least two in parallel, one in a task worktree, and one in auto mode.

### Starting and switching (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#575:** ⌘N opens the new-session picker. It only starts sessions: no Remove buttons and no branch-name field (danielrispler/Falinks#576).
- [ ] **danielrispler/Falinks#570:** the picker opens with its rows; no "Reading worktrees…" box flashes first.
- [ ] **danielrispler/Falinks#567:** start a session from the picker. Until Claude Code reports its start, the rail shows no other session; then the rail and the list select the new one.
- [ ] **danielrispler/Falinks#541:** in the picker, "Auto mode" is unticked. Tick it and start a session: it runs in auto mode (its footer says so), and after its first prompt the rail's line reads "Running auto mode …". No bypass option is offered anywhere. A session started without the tick shows no mode.
- [ ] **danielrispler/Falinks#567:** with 3 sessions running, switch between them by clicking rows, then by Tab and Enter on the rows. The terminal, its title bar and the rail never show two different sessions at once, and the rail never draws an in-between layout.
- [ ] **danielrispler/Falinks#570:** switching feels immediate. The row shows selected (a fill and an edge bar) as the mouse goes down, before the rail and the terminal follow. After a switch, the terminal shows at once at its size and scroll position, with no second or third position.
- [ ] **danielrispler/Falinks#570:** Tab to a row, or select text in a row, and wait for a few updates: the focus ring and the selection stay.
- [ ] **danielrispler/Falinks#565 (6a fix):** press a row, then start a new session before the row's reply lands: the new session's pane stays.
- [ ] **danielrispler/Falinks#565 (6a fix):** with a session selected, the terminal has no empty strip above it. With nothing selected, the header shows the title.

### One row per conversation (danielrispler/Falinks#598)

- [ ] **danielrispler/Falinks#562:** open a new Claude terminal, run `claude`, and pick an earlier session with `/resume`. Do it twice. The list shows that session as one row, with its history, and no extra "Falinks" row with "No step yet". Open `/resume` once more and back out with Esc: no new row appears. A session you switch to shows as a row once you send it a prompt.
- [ ] **danielrispler/Falinks#565 (6a fix):** in a session the studio started, `/resume` another: the resumed session stays selected in the list and the rail, and its pane stays.
- [ ] **danielrispler/Falinks#567:** select a session that runs in another terminal (started outside the studio, for example in Zed's terminal before the day began). The terminal's place says "Runs in another terminal. Open here resumes it." with "Open here", not a login shell. "Open here" resumes it in a new pane, and the rail stays on it.
- [ ] **danielrispler/Falinks#474:** a live `/clear` in a studio terminal keeps one row, with its name. "Open" afterwards resumes the new conversation. **danielrispler/Falinks#472:** after the `/clear`, at most one spurious "Steps only" mark shows, for one poll.
- [ ] **danielrispler/Falinks#469:** close a running session. No process of its group is left (the daemon's `list` and `ps`), and its row ends.
- [ ] **danielrispler/Falinks#469:** rename a session, then quit and reopen the app: it keeps its name.

### Rows, facts and the rail at a glance (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#572:** each row is one line: a running session shows a turning spinner, your turn a dot, idle and ended a ring. Only running and needs-you rows have a second, muted line. Hovering a row names its state in words.
- [ ] **danielrispler/Falinks#571:** with a session selected, its name shows only on its row, not in the top bar or the terminal's header. In the strip, hovering its button names it.
- [ ] **danielrispler/Falinks#571:** only the selected row shows a time ("Turn 12m"). No clock shows seconds or changes more than once a minute. The rail shows "Step" only once a step has run a minute.
- [ ] **danielrispler/Falinks#571:** no "no estimate", "Step 0s", grid size such as `169 × 38`, or raw `**` anywhere. A long path shows its last 2 segments; hovering shows the full line. A row whose line had a link shows the link's text, and hovering shows the URL.
- [ ] **#162:** in the real app, hover a session name the list cuts with an ellipsis: its full text shows as a tooltip.
- [ ] **#220:** in the real app, rest the pointer on any button, such as the gear, the "⋯" or a row's ×: within about half a second a tooltip says what it does, with its key when it has one. A disabled one, such as a stepper at its bound, says why it is off.
- [ ] **#165:** open the top bar's usage popover: each agent's tile matches that agent's own usage screen (Claude's `/usage`, Codex's, agy's `/usage`), its shares used and its reset times, group by group.
- [x] Retired in #416, with the context share: **danielrispler/Falinks#519:** a row and the rail show `context N%` with the same number as Claude's status line. The hover reads "… tokens used · Claude's status line shows this as M% left".
- [ ] **danielrispler/Falinks#523:** the rail header shows the model and effort, such as `claude-opus-5-5 · effort medium`, on hover.
- [ ] **danielrispler/Falinks#574:** select a session with a few turns and cards, without scrolling the rail: the newest card is at the top, then the boxed intention and the latest turn's summary.
- [ ] **danielrispler/Falinks#574:** the rail's header is one line, the verdict and the phase; hovering shows the times and the model. Rename, Mark unseen and Hide are in its "⋯" menu, which opens under its button (#447) and closes on a choice or a click outside.
- [ ] **danielrispler/Falinks#574:** below, the turns read newest first, each with its prompt in one line, its summary, its learning question (folded), its cards, subagents, checks and full response (folded). Opening an older turn's full response shows its final reply. Each turn shows one "Ask about this", only on hover, and asking works as before.
- [ ] **danielrispler/Falinks#472:** a working session's intention updates live; judge the dimming.

### Keys and the palette (danielrispler/Falinks#598)

- [x] **danielrispler/Falinks#575:** ⌘⇧P opens the palette: every action with its key. Typing filters, Enter runs the first match, Esc closes it. It lists focus mode with ⇧⌘↩, "Toggle split" with ⌘D and "Toggle panel" with ⌃`.

  2026-11-12 (danielrispler/Falinks#598): holds, from the terminal and from the list. But ↑ and ↓ do not move through the results; only the mouse or Enter picks one.
- [x] **danielrispler/Falinks#575:** Tab into the list; ↑ and ↓ move the selection row by row. The terminal still gets ↑ and ↓ when it has focus. Ctrl+C and Ctrl+R still reach Claude Code.
- [x] **danielrispler/Falinks#575:** ⌘, opens `settings.json` in the editor, creating it empty if it was missing.
- [ ] **danielrispler/Falinks#575:** rebind one key in `keymap.json`, such as `[{ "bindings": { "cmd-shift-j": "studio::NextNeedsYou" } }]` (an array, as in Zed). The new key works, ⌘J no longer does, and the palette shows ⇧⌘J. Undo it after.
- [ ] **danielrispler/Falinks#465:** `[`, `]` and Esc work in the real window (⌘1 and ⌘2 before spec #658). Panes and dialogs (the picker, the palette) draw correctly.

  2026-11-12 (danielrispler/Falinks#598): Esc, the picker and the palette hold. ⌘1 and ⌘2 did nothing in a maximised window, where the list and the rail are already shown; retest at strip width.

### Terminal parity with Zed's (danielrispler/Falinks#598)

With a real `claude` session in the pane (danielrispler/Falinks#466, danielrispler/Falinks#464):

- [ ] Ctrl+V and Cmd+V paste a screenshot as an `[Image #N]` chip. Cmd+V pastes text, a long paste included.
- [ ] Cmd+C copies; Ctrl+C interrupts. Esc, Shift+Enter, Shift+Tab and Option as Meta work.
- [ ] Cmd+F searches. Resizing and scrollback work, and Claude's window title appears.
- [ ] Five terminals at once show no lag. OSC 7501 status switches on in a live `claude`.
- [ ] `studio-terminal-daemon attach <terminal>` works from another terminal app. A replay into a window of another size looks right in the visible pane.

### Doctor and skills (danielrispler/Falinks#598)

- [ ] **danielrispler/Falinks#527:** select a session in a task, open the palette and type "doctor". It lists "Doctor: Check the installation" marked "no tokens" and "Doctor: Full checkup" marked "starts a Claude session, spends tokens". There is no Doctor button anywhere.
- [ ] **danielrispler/Falinks#527:** run each. Both open a new terminal in the selected session's folder: the first runs `claude doctor` and leaves a shell; the second starts `claude` on `/doctor`. With nothing selected, both run in the repository.
- [ ] **danielrispler/Falinks#527:** add your own entry under `doctor` in `settings.json`: on save, the palette lists it in place of the defaults, with its kind's warning.
- [ ] **danielrispler/Falinks#565 (6c fix):** add a Doctor `shell` entry whose command fails, `"command": "(exit 3)"`. A notice names the entry's label with code 3, and the shell stays open. Remove the entry after.
- [ ] **danielrispler/Falinks#528:** ⌘⇧P, then "Skills". The browser takes the rail's place, grouped as "Your skills", "This project" and one group per plugin. Opening a skill shows its `SKILL.md` rendered. Esc brings the rail back.
- [ ] **danielrispler/Falinks#528:** "Edit" on one of your skills opens its `SKILL.md` in Zed. Plugin skills have no "Edit".
- [ ] **danielrispler/Falinks#592:** compare the browser's plugin groups with `/plugin` in Claude Code, in the same project. Each enabled plugin shows, at the version `/plugin` names; a plugin turned off there is missing. Turn one off in `/plugin`, reopen "Skills": its group is gone. Turn it back on after. Note any difference on danielrispler/Falinks#592.
- [ ] **danielrispler/Falinks#565 (6c fix):** symlink a skill folder from outside `~/.claude/skills` into it. The browser does not list it. Remove the link after.

## 4. During the work (danielrispler/Falinks#599, except where a section names danielrispler/Falinks#598)

### Questions and "needs you" (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#575, a loop without the mouse:** with two sessions asking a question, press ⌘J. The first one that needs you is selected. Tab into the list and press 1: its question is answered. With the terminal focused, 1 types "1" and the card stays open. Press ⌘J for the second, answer it, then ⌘] and ⌘[ to step between sessions.
- [ ] **danielrispler/Falinks#572:** with several sessions open, which one needs you is clear at a glance: it is first, with the only coloured mark (the yellow "!" bubble), and the top bar's chip says "1 needs you". Clicking the chip selects it. In the strip, its bubble is the only colour.
- [ ] **danielrispler/Falinks#567:** while one session is shown, let another ask a question. Its row and the needs-you count rise; nothing is typed into or answered in its hidden terminal.
- [ ] **danielrispler/Falinks#569:** a question, a plan and a permission each dock within the read loop's 200 ms, not after up to 1.2 s. Time the worst of a few, from the terminal's prompt to the card, and record it on danielrispler/Falinks#569 beside 1.2 s.
- [ ] **danielrispler/Falinks#574:** a question docks at the top of the rail, under the header, and stays there while the rail scrolls. Once answered, the newest card is back at the top.
- [ ] **danielrispler/Falinks#540:** a reply ending with a question shows "your turn", not "needs you". A session waiting on its subagents is not counted as needing you.
- [ ] **danielrispler/Falinks#541:** in the auto-mode session, ask for something auto mode's classifier blocks: the row shows **needs you** and the toast fires, as in default mode.
- [ ] **danielrispler/Falinks#560:** run `agy` or `codex` in a studio terminal. A row named after it and its folder appears, marked "status only", with no step line. Ask for something that needs a permission: the row turns **needs you** and the toast fires; once answered and finished, it shows **your turn**.

### Focus mode, the toast and sounds (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#573:** ⇧⌘↩ folds the list and the rail and gives the terminal the window; ⇧⌘↩ again brings them back.
- [ ] **danielrispler/Falinks#573:** in focus mode, let another session ask a question. A toast shows its name and the question's first line over the terminal's top-right corner, with a sound, and typing in the terminal goes on: nothing moves and no key is lost. A second block shows "+1 more" in the same toast.
- [ ] **danielrispler/Falinks#573:** click the toast: focus mode ends and that session is selected. Its × dismisses it; a press of the pointer on it leaves the keyboard's focus where it was, and Tab reaches the toast's action and its × (#457). In focus mode, ⌘J also jumps to the toast's session and leaves focus mode.
- [ ] **danielrispler/Falinks#573:** a question from the session in the focused terminal shows no toast and makes no sound.
- [ ] **danielrispler/Falinks#556 and the 6c fix:** focused, another session that newly needs you plays one sound (Glass) as its toast shows, in any layout, and never twice. The session you are viewing plays none, and a your-turn plays none.
- [ ] **danielrispler/Falinks#556:** in the background, needs you plays Glass and your turn plays Tink, each only with its notification. The sounds feel right, not alarming.
- [ ] **danielrispler/Falinks#522:** a real "your turn" notification while you are in another app. Take a screenshot for danielrispler/Falinks#522.
- [ ] **danielrispler/Falinks#522:** with Remote Control on (`remoteControlAtStartup`), in a session the studio started: no phone push while the studio is focused, and a push while it is in the background. `~/Library/Application Support/plotkeeper/present` exists only while the window is focused:

  ```sh
  ls ~/Library/Application\ Support/plotkeeper/present
  ```

- [ ] **danielrispler/Falinks#522:** a turn driven from the phone still sends hook events: its row and card update in the studio.

### Unseen (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#556:** a session whose turn ends while you look at another shows a filled dot and a bold name, in the list and the strip. Selecting it with the window focused clears the mark; selecting it while another app has focus does not.
- [ ] **danielrispler/Falinks#565 (6c fix):** let a turn end while focus mode is on, the rail is a closed overlay, or the skills browser shows: the session stays unseen. Show the rail on it: the mark clears.
- [ ] **danielrispler/Falinks#556:** "Mark unseen" in the rail's ⋯ menu brings the mark back until you select the session again. ⌘J with no session needing you goes to the next unseen one.

### Turns, cards and summaries (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#518:** one card written by the app itself, with no plugin footer.
- [ ] **danielrispler/Falinks#520:** a finished turn's intention is its final reply's first line, not a footer.
- [ ] **danielrispler/Falinks#526:** after a long turn ends, its intention first shows the reply's first line, then switches once, about 10 s later, to the turn summary's first line. With `"summaries": { "on_open": true }` in `settings.json`, it stays the reply's first line until the session is opened.
- [ ] **danielrispler/Falinks#574:** with summaries written on open, opening a session writes its waiting turns' summaries one at a time, and not again on each redraw.
- [ ] **danielrispler/Falinks#525:** a table in a response renders. Clicking a link opens the browser, and the studio's window stays on the app.
- [ ] **danielrispler/Falinks#568:** a turn that only writes a `.DS_Store` (open its folder in Finder) gets no card.
- [ ] **danielrispler/Falinks#544:** renaming a session with a half-typed draft leaves the draft intact: the rename waits, and after 60 s shows a notice instead of typing. Once the draft is sent or cleared, `/rename` arrives about 3 s later. Renaming a session in "needs you" shows a notice and types nothing.
- [ ] **danielrispler/Falinks#475:** the phase rules match your sessions (a `ci-checks` run before any implementing counts as orienting), and "kind" (first slash command, else first skill) is the right grouping.

### Cards and answers, staged (danielrispler/Falinks#598)

- [ ] **danielrispler/Falinks#462:** a turn that changes a worktree produces a card in `cards-v2.json`.
- [ ] **danielrispler/Falinks#486:** a turn that ends while the app is down gets its card after the app starts.
- [ ] **danielrispler/Falinks#476:** one real card on a `ci-checks` run: it is ready before the check ends, and the check's exit code settles "Will `<command>` pass?". A check whose exit code does not count (such as `cargo test 2>&1 | tail`) stays not counted; a subagent's check gets no card.
- [ ] **danielrispler/Falinks#473:** a failed background check ends its time.
- [ ] **danielrispler/Falinks#477:** a live question answered from the card, and one answered in the terminal; neither kills the turn. A typed "Other" answer works. Press Esc while the answer hook waits, and record what happens.
- [ ] **danielrispler/Falinks#478:** a live plan and a live permission answered from the card, in auto mode too. A plan rejected in the terminal shows "Rejected" in the decision history.
- [ ] **danielrispler/Falinks#479:** the decision history survives an app restart.
- [ ] **danielrispler/Falinks#482:** "Ask about this" on a real response gets a grounded reply, and the session's transcript gains nothing.

### A run that spawns workers (danielrispler/Falinks#599)

Run one `/implement-spec` (or any run with workers and helpers) in the studio.

- [ ] **danielrispler/Falinks#535:** when each subagent finishes, its row leaves the list and its parent counts it in "N done". A failed one stays, marked failed, until you open it.
- [ ] **danielrispler/Falinks#535 / danielrispler/Falinks#574:** each turn's subagents show inside the turn that ran them, with name, prompt's first line, result, type, duration and kind.
- [ ] **danielrispler/Falinks#535:** open a finished subagent. Within seconds, its written summary shows on its intention line, and on the entry when you go back. Opening it again writes no new summary (no new `claude -p` run).
- [ ] **danielrispler/Falinks#562:** if Claude Code forks the session mid-conversation, the list keeps one row under the session's name, and it does not stay "Running" after the turn ends. Hide a row: only that row goes.

### Tasks, Workspaces and file links (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#576:** open Workspaces at the bottom of the list. It lists the main checkout and each task, one row each; the sessions stay in the list above. Each row's session count matches the sessions in that folder.
- [ ] **#29:** on a real task with commits and edits, the row's tokens match git, run in that task's folder:

  ```sh
  git status --porcelain | wc -l                                  # ●N
  git rev-list --left-right --count HEAD...@{upstream}            # ↑N ↓M
  ```

  A branch never pushed shows `not pushed`; a detached `HEAD` shows `detached`; a clean pushed branch shows just its name.
- [ ] **#29:** the Git line in the top bar shows the selected session's workspace, its branch and the same tokens as that workspace's Workspaces row. Select a session in another task: the line follows. Select none (or have no session): it shows the main checkout. Turn focus mode on: the Git line stays in the top bar. Hovering it says each count in words. While an agent commits in its task, its tokens follow within a few seconds.
- [ ] **#33:** the studio fetches every 5 minutes while the window is focused, and not while blurred. Watch `.git/FETCH_HEAD`'s time (`stat -f %Sm .git/FETCH_HEAD` in the main checkout) over 10 minutes focused: it moves about every 5 minutes. Blur the window for 10 minutes: it does not move. Hover the Git line: it says how long ago the last fetch was. Run **Fetch** from the palette (Cmd+Shift+P): the time moves at once and the tokens follow. Turn the network off and run **Fetch**: the hover says the latest fetch failed, with git's message, and the numbers stay.
- [ ] **danielrispler/Falinks#576:** create a task from Workspaces' field: a session starts in it and its row appears. Click a task: "New session here" starts a session in it. Remove asks first when it would lose work, then removes the worktree.
- [ ] **danielrispler/Falinks#557:** from a task session, clicking `path:line` in the terminal and a file link in the rail opens that worktree's file, not the main checkout's, at that line in Zed.
- [ ] **danielrispler/Falinks#581:** in a rail reply from a task session, inline code such as `` `src/foo.rs:42` `` looks like plain code until hovered, and a click opens that worktree's file at that line. `` `origin/main` `` is not a link.

### Splits and the panel (danielrispler/Falinks#598)

- [ ] **danielrispler/Falinks#529:** with two sessions running, select one and press ⌘D. Its pane stays and the next session shows beside it, the selected one nearer the rail. Both take input. The rail follows the selection, not the pinned pane.
- [ ] **danielrispler/Falinks#529:** on a wide screen (each pane at least 100 columns) they sit side by side. Narrow the window: they stack before the rail becomes an overlay. Focus mode puts them side by side again when the window has room.
- [ ] **danielrispler/Falinks#529:** drag the divider: both resize, and Claude Code redraws in each; it stops before a pane gets too small. Selecting the pinned session shows it alone; selecting another brings the split back. ⌘D again closes it. Dropping a file types its path into the focused pane only.
- [ ] **danielrispler/Falinks#542:** press ⌃` with a session selected. A band opens under the terminal with a shell in that session's folder, and takes the keys; the terminal above stays as wide as before. ⌃` again, from inside the panel too, hides it.
- [ ] **danielrispler/Falinks#542:** the band never covers the list or the rail. Drag its top edge: it stops at 40 % of the terminal's height. Select a session in another folder: the panel shows that folder's shell; going back shows the first shell with its scrollback. With a split open, the panel shows under both panes.
- [ ] **danielrispler/Falinks#542:** rebind it in `keymap.json` (`[{ "bindings": { "ctrl-j": "studio::TogglePanel" } }]`): the new key toggles it, and ⌃` reaches the terminal. Undo it after.

### A program that fails at start (danielrispler/Falinks#598)

- [ ] **danielrispler/Falinks#558:** make `claude` fail at start for one session. The studio starts sessions through a login shell, so put a failing script first on `PATH` in `~/.zprofile`:

  ```sh
  mkdir -p /tmp/fail-bin && printf '#!/bin/sh\necho broken >&2\nexit 7\n' > /tmp/fail-bin/claude && chmod +x /tmp/fail-bin/claude
  echo 'export PATH=/tmp/fail-bin:$PATH  # day-checks danielrispler/Falinks#558' >> ~/.zprofile
  ```

  Start a session from the picker. Within 2 s, the terminal's place says "claude could not start: code 7" above its last lines, with "Show output". A toast at the bottom-right names it and the code, takes no focus, and nothing moves. Then remove the line again:

  ```sh
  sed -i '' '/# day-checks danielrispler/Falinks#558$/d' ~/.zprofile
  ```
- [ ] **danielrispler/Falinks#558:** a hidden pane that fails at start leaves the shown terminal in place; only the toast appears, and its "Show output" shows the failed pane. Two failures show two notices, one under the other.
- [ ] **danielrispler/Falinks#565 (6c fix):** a panel shell that fails at start (for example in a deleted worktree): its notice's "Show output" opens the panel, not the main column.
- [ ] **danielrispler/Falinks#558:** a program that exits with code 0, or after running a while, shows no notice.

### danielrispler/Falinks#578's evidence, mid-day (danielrispler/Falinks#599)

Save everything in a new folder: `local-evidence/<date>-ui-ux-recheck/` (for example `local-evidence/2026-11-12-ui-ux-recheck/`), and add it to `local-evidence/README.md`.

- [ ] Screenshots of a normal moment (⇧⌘4, then Space to capture the window):
  - the full window, maximised;
  - half width;
  - the rail on a session with a long turn;
  - Workspaces, open;
  - the palette (⌘⇧P);
  - focus mode with a needs-you toast showing.
- [ ] One recording (⇧⌘5, with **Options → Show Mouse Clicks** on): switch between 3 sessions, press `]` to open the story, open a card, then start a new session and wait until Claude's prompt is ready.
- [ ] If you timed the five tasks in `local-evidence/2026-11-09-ui-ux/ux-expert.md`, section 8, before round 6: repeat them and write the times beside the old ones.

### The mid-day rebuild (danielrispler/Falinks#599; danielrispler/Falinks#561's check is danielrispler/Falinks#598's)

- [ ] **danielrispler/Falinks#321 / danielrispler/Falinks#470:** with a session mid-turn and another showing "needs you", rebuild:

  ```sh
  cd /Users/danielrispler/work/plotkeeper && npm start
  ```

  Choose "Restart to update" in the top bar. No session is lost, the "needs you" state is still there, and the panel's shell is back with its scrollback (danielrispler/Falinks#542).

- [ ] **danielrispler/Falinks#561 (danielrispler/Falinks#598):** run `agy` in a studio terminal and tell it a word to remember. Revival happens only when the terminal daemon dies, so end it as a crash would:

  ```sh
  pkill -f 'studio-terminal-daemon serve'  # -x misses it: macOS keeps only 16 characters of the name
  ```

  The terminal comes back running `agy --continue`, in the same conversation: ask for the word. Its row, once `agy` reports a status, ends in "latest conversation". If the daemon that died was older than this build, it kept no foreground program and the terminal comes back as a plain shell: run the check again.

- [ ] **#50 (#43):** in a studio terminal, run `agy` on a task that edits a file, runs a check and spawns a subagent. Its row shows the "agy" mark (no context size) and its steps, the card appears at the turn's end, and the subagent nests under it. Ask for a command that agy asks permission for: the row shows "needs you" with no question text, and clears when you answer in agy's terminal. The session's header shows "agy · " and a short model name (for example "agy · Flash high"), and no permission mode. Run a Claude session beside it: its header shows "Claude · " and its model.

## 5. End of the day (danielrispler/Falinks#599)

- [ ] **danielrispler/Falinks#556:** quit and reopen the app. The sessions you had seen stay plain; the unseen ones keep the mark.
- [ ] **danielrispler/Falinks#565 (6c fix):** an unseen session left for 2 hours goes idle and keeps its filled dot and bold name until you select it.
- [ ] **danielrispler/Falinks#541:** end the auto-mode session, then "Open" it from the rail's ⋯ menu: it resumes in auto mode. A session started in default mode and switched to auto with Shift+Tab resumes in default mode.
- [ ] **danielrispler/Falinks#555:** with Claude working in a studio pane, the daemon reports its state:

  ```sh
  (echo '{"op":"list"}'; sleep 1) | nc -U ~/Library/Application\ Support/plotkeeper/terminal-daemon.sock
  ```

  That terminal shows `"state":"working"` and `"app"` set, and `turn` goes up after the turn ends.
- [ ] **danielrispler/Falinks#555:** quitting the app deletes `present`; a CLI `attach` that detaches leaves it.
- [ ] **danielrispler/Falinks#470:** after a reboot, every Claude session comes back with its conversation.
- [ ] **Interrupted turn:** in a studio terminal, send a prompt and press Esc before the reply starts. Within about 5 seconds the row shows your turn, not running, and the Studio log has a `mismatch` line `hook Running, 7501 idle` for it. Send another prompt: the row's name comes from it.
- [ ] **danielrispler/Falinks#560:** review the mismatch lines of the Studio log, `grep mismatch ~/Library/Logs/dev.falinks.studio/studio.log`: each line is a Claude session whose hook state and OSC 7501 state disagreed for over 5 s. Report any pattern on danielrispler/Falinks#560; no line means none did.

## 6. The test-day note (danielrispler/Falinks#599)

Count the day against danielrispler/Falinks#321's "Done when":

- [ ] Every agent session and shell ran in a studio terminal, with no other terminal app open.
- [ ] The mid-day rebuild lost no running session and no "needs you" state.
- [ ] At least 5 cards appeared on real waits, and you opened each one.

Then write one note on danielrispler/Falinks#599, in a file, and post it:

```sh
gh issue comment 599 --body-file <note.md>
```

The note records, from danielrispler/Falinks#471 and danielrispler/Falinks#483:

- what got in the way, and the parity gaps against Zed's terminal;
- the cards that appeared, and the writer's times;
- any lost session or orphan process;
- whether intentions and step text told you what was happening, and how the estimates compared with the real times;
- questions answered from cards and from the terminal, and the decision history;
- naming, usage, "ask about this", check cards and your guesses;
- whether the studio now replaces your terminal app, and your next call, including whether Hebrew in the terminal or a compose box is needed.

Then comment on danielrispler/Falinks#578 that its evidence is in the folder.
