# Record each session's terminal and add "Open in Herdr"

## Context

Sessions started in Herdr.app can't be reached from plotkeeper. The page shows that a session needs you, but to answer you still have to find its pane by hand. Herdr gives every terminal an `HC_TERMINAL_ID`, and `herdr-app do agent.focus --terminal <id>` followed by `open -a Herdr` brings that exact pane forward (I checked this by hand). This change records the terminal when a session starts and adds a jump to the page.

## Approach

### 1. Record the terminal in the hook

Add `hook/src/terminal.rs` with a small `Terminal { app, id }` read from the environment (`HC_TERMINAL_ID`, `TERM_PROGRAM`). The hook already writes the session's start line; attach the terminal there, so no new event type is needed.

### 2. Move plan and question waits to PermissionRequest

In `hook/src/answer.rs`, `waits_for` waits at `PreToolUse` for `ExitPlanMode` and `AskUserQuestion`, which keeps the terminal's dialog hidden until the hook returns. Wait at `PermissionRequest` instead, and keep waiting while the server runs rather than only while the tab shows the session. Update `plugin/hooks/hooks.json` so its `PermissionRequest` entry matches both tools. This touches the hook's promise that it never makes the agent wait except for your answer: the agent still waits only for you, and the terminal dialog stays usable the whole time.

### 3. The switchboard in the server

New `server/src/switchboard.rs`: `jump(session)` looks up the recorded terminal. For Herdr it runs `herdr-app do agent.focus --terminal <id>` and then `open -a Herdr`; for any other detected terminal, `open -a <app>`. Expose it as `POST /api/jump` in `server/src/web.rs`, behind the same token check as the other commands.

### 4. The page

- `ui/story.ts`: an "Open in Herdr" button in the session's header, named for the detected app, and hidden when none is known.
- `ui/toast.ts`: the same action on the needs-you toast.
- `ui/answer.ts`: say "Answered in the terminal" when the session moved on before the page answered, and "Timed out" when the hook stopped waiting.

## Files to modify

- `hook/src/answer.rs`
- `hook/src/terminal.rs` (new)
- `plugin/hooks/hooks.json`
- `server/src/switchboard.rs` (new)
- `server/src/web.rs`
- `ui/story.ts`, `ui/toast.ts`, `ui/answer.ts`
- `docs/studio/behaviour/sessions.md`

## Verification

- `cargo nextest run -p studio-hook` for the new `waits_for` rows.
- A fake `herdr-app` in `test-support` that records its arguments, for `switchboard::jump`.
- By hand: start Claude in Herdr, enter plan mode, and approve from the page while the terminal dialog is open. Then do it again, answering in the terminal first, and check that the page says so.
