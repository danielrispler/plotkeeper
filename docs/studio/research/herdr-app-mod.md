# herdr plugins and herdr-app mods: what plotkeeper's map would take

Research, 24 November 2026. Daniel leans toward a small herdr TUI plugin that opens plotkeeper's Map view, and maybe later a herdr-app mod that shows the map. Both are a learning project that might lead to upstream contributions. How herdr works inside is in [`herdr.md`](herdr.md); this note does not repeat it.

Studio terms follow `docs/studio/CONTEXT.md`. Sizes are `herdr.md`'s: **S** is a day or less, **M** a few days, **L** one to two weeks, **XL** more.

## How this was read

- **plotkeeper** at `12c9cad` (`origin/main`). Paths are repo-relative.
- **herdr TUI** at tag `v0.9.5` (commit `2ecf19a`), the version installed here (`herdr --version` prints `herdr 0.9.5`). Docs are `docs/next/website/src/content/docs/<page>.mdx` at that tag, cited as `tui-docs:<page>.mdx:<lines>`. Source is cited as `tui:src/<file>:<lines>`. All read with `gh api repos/herdrdev/herdr/contents/<path>?ref=v0.9.5`.
- **herdr-app** at tag `v0.1.17` (commit `a751b75`), the version installed here (`herdr-app --version` prints `herdr-app 0.1.17`; `hc --version` prints `hc 0.1.22`). Cited as `app:<path>:<lines>`. The mod guide is `defaults/AGENTS.md`, cited as `app-guide:<lines>`. gpui-kit is vendored at `vendor/gpui-kit/crates/shell/src/`, cited as `kit:<file>:<lines>`. `master` was at `2d1464e`, 24 commits ahead; where it differs it is said.
- **Repo facts** from `gh api repos/herdrdev/<repo>` on 24 November 2026: herdr-app was created 16 October 2026, has 3,411 stars, and is Apache-2.0.
- **Limits.** Nothing was installed, built or run against plotkeeper. No herdr config was changed. Claims marked **unverified** were not checked against code or a run.

## 1. `herdr.md` row 20 rejects a mod API in plotkeeper, not a mod for herdr

Section 4 of `herdr.md` is the "Feature table": herdr features marked copy, later or skip "for the studio, with the code it touches" (`herdr.md:289-291`). Row 20 (`herdr.md:314`) marks "Spaces, tabs, free-form splits, layout files, mods" **skip**, because "Daniel's agent edits the studio's own source, so a mod API would be a second, weaker way to change it."

So the row is about plotkeeper growing its own mod API. It says nothing against plotkeeper shipping a plugin or mod *for* herdr. Verified by reading the table's heading and intro; high confidence.

## 2. Pane identity: what a program in a herdr pane can know

### herdr TUI: `HERDR_PANE_ID` is in every managed pane

- **Docs.** "Herdr also injects `HERDR_SOCKET_PATH`, `HERDR_ENV=1`, `HERDR_WORKSPACE_ID`, `HERDR_TAB_ID`, and `HERDR_PANE_ID` into managed pane processes. Herdr-managed variables are authoritative when they conflict with caller-provided env" (`tui-docs:socket-api.mdx:252-257`).
- **Code.** `apply_pane_launch_env` sets `HERDR_ENV`, the socket path, and, for a `Managed` identity, `HERDR_WORKSPACE_ID`, `HERDR_TAB_ID` and `HERDR_PANE_ID` (`tui:src/pane.rs:184-220`; names at `tui:src/integration/env.rs:8-10`). A managed identity is given to a new workspace's first pane (`tui:src/workspace.rs:363-367`), to every new pane (`launch_env_for_new_pane`, `tui:src/workspace.rs:979-990`), to panes the app opens (`tui:src/app/ids.rs:40-57`), and to restored panes, which keep their old public id (`tui:src/persist/restore.rs:568-580`). Verified; high confidence.
- **The value** is the public pane id, `<workspace_id>:p<n>` (`tui:src/workspace.rs:143-145`). That is the same `pane_id` that `pane.report_metadata` takes, such as `"w1:p1"` (`tui-docs:socket-api.mdx:729-751`).
- **Exceptions.** A popup gets no `HERDR_PANE_ID`; it gets `HERDR_ACTIVE_PANE_ID` for the pane under it (`tui-docs:configuration.mdx:209-210`, `tui-docs:plugins.mdx:333-336`). Plugin commands get `HERDR_PANE_ID` "when available", plus `HERDR_PLUGIN_CONTEXT_JSON` (`tui-docs:plugins.mdx:266-275`).
- **A risk, unverified.** The env var is fixed when the process starts. The public id is built from the workspace's id and a per-workspace number, so a pane moved to another workspace (`pane.move`) probably gets a new id while its shell keeps the old `HERDR_PANE_ID`. This was inferred from `workspace.rs:143-145`, not run.
- **Another way in.** herdr's own Claude Code integration "reports Claude Code session identity to the local Herdr socket on session start" (`tui-docs:integrations.mdx:112`). `pane.list` then shows it as `agent_session.value` (`tui-docs:socket-api.mdx:708-719`). A Claude session's id is plotkeeper's session id, so a plugin could join the two through `herdr pane list` with no change to plotkeeper's hook. This needs herdr's Claude integration installed. Whether `value` is exactly Claude's `session_id` is **unverified**.

### herdr-app (herdr-core): `HC_TERMINAL_ID`

- Every program started by herdr-core gets `HC_TERMINAL_ID` and `HC_TERMINAL_SOCKET` (`herdr.md:181`).
- This shell runs under herdr-app, not the TUI. `env | grep -E '^(HERDR|HC_)'` printed no `HERDR_*` variable and printed `HC_TERMINAL_ID=t2b`, `HC_TERMINAL_SOCKET=…/.local/state/herdr-core/default/default.…` and `HC_SCOPE=…`. Verified by command.
- So the two products name a pane differently: `w1:p3` in the TUI, `t2b` in herdr-core. A plotkeeper feature that wants both must record both.

### What plotkeeper's hook records today

- The hook copies `PLOTKEEPER_TERMINAL_ID` into each event as `studio_terminal_id`, when set (`hook/src/main.rs:52-55`; the answer path, `hook/src/answer.rs:296-298`).
- Nothing in today's build sets `PLOTKEEPER_TERMINAL_ID`. `git grep` outside `docs/`, `hook/` and tests finds only comments and test scripts. The studio terminal that set it was archived (#332).
- `studio_terminal_id` is not just a label. Core uses it to match a `/clear` to its session (`core/src/lib.rs:2302-2305`), a fork (`:2311-2316`), a resume's throwaway id (`:2631-2641`), and to move a session's terminal (`:2709-2720`). It becomes `Session.terminal` (`core/src/lib.rs:218-220`), shown as `terminal` in `ui/types.ts:146-147`.
- **What it would need.** To put tokens on the right herdr pane, the hook would record `HERDR_PANE_ID` (TUI) and `HC_TERMINAL_ID` (herdr-app) as new fields, for example `studio_herdr_pane` and `studio_hc_terminal`. They should not go into `studio_terminal_id`: that field drives the session matching above, and a herdr id there would change it. This is a recommendation from reading the code, not tested. A new stored field also needs a new frozen sample beside the old ones (`AGENTS.md`, "Checks").

## 3. A herdr-app mod that shows the map

### What a herdr-app mod can do (verified against `v0.1.17`)

- **Language and drawing.** "JavaScript that describes **GPUI** elements … There's no DOM: the script describes, Rust draws" (`app-guide:39-48`). "You can't: use HTML, CSS, a web view, Node APIs or `setTimeout`" (`app-guide:35-37`). The elements are `div()`, `svg(path)` (a tinted icon) and `image(path)` (full colour, SVG or PNG) (`kit:typings.rs:2097-2116`). Elements can be placed with `absolute()` and `left`/`top` offsets (`kit:style.rs:114-117`).
- **Events.** `on_click`, `on_mouse_down`/`on_mouse_up` per button, and `on_mouse_move` "while this element is hovered" (`kit:typings.rs:1406-1455`). Window-wide move and release (`on_window_mouse_move`, `on_window_mouse_up`), which a drag needs once the pointer leaves the element, are on `master` (`2d1464e`'s `defaults/AGENTS.md`, "UI"), not in `v0.1.17`.
- **No line primitive found.** `style.rs` has no rotate or transform, and the typings show no path or canvas element. A grep found none. Links between parts would need a generated SVG file written under `~/.config/herdr-app/mods/<name>/` and shown with `image()`. The guide says saving an asset under `mods/` updates every mod showing it (`app-guide:914-918`). That this works for a map-sized SVG redrawn on change is **unverified**.
- **fetch, exec and files.** herdr-app gives every mod `read_roots([home()])`, `write_roots([app_dir()])`, `ExecuteGrant::Unrestricted` and `NetworkGrant::Unrestricted` (`app:src/mods.rs:1297-1306`). The guide: "Mods are trusted code: commands and network access (including `fetch`) are unrestricted" (`app-guide:1184`); fs reads "in home" (`app-guide:1186`). So `fetch("http://127.0.0.1:47800/…")` is allowed. There is no permission prompt or host list for mods; the only notice is "Only install code you trust" (`app:docs/mods.md:26`).
- **fetch's limits.** It may set any header except `host`, `content-length`, `connection` and a few hop headers (`kit:engine/quickjs/standard/fetch.rs:156-170`), so `Cookie` is allowed. It reads the whole body, at most 8 MB, with a 30 s timeout (`fetch.rs:10-12`, `:268-276`). So it cannot follow plotkeeper's `GET /events` stream: a mod polls. A raw TCP `net.connect` exists in the typings (`kit:typings.rs:3897`) and could read the stream; whether herdr-app registers that module for mods is **unverified**.
- **Polling cost.** "Every redraw of a mod redraws the whole window" and mod timers keep running while hidden, so poll gently (`app-guide:908-912`, `:1046-1056`).

### plotkeeper's server, as a mod would see it

Everything goes through one transport (`server/src/web.rs:1-6`): `POST /api/<command>` with a JSON body, answered with JSON, and `GET /events`, a server-sent stream.

**The gate.** Every request needs a Host of `127.0.0.1:<port>` or `localhost:<port>` (`web.rs:190-194`). An Origin, when sent, must be one of those (`web.rs:195-199`). And it needs the `plotkeeper` cookie holding the start's random token (`web.rs:202-210`, `:234-236`), which is new on each start (`server/src/bin/plotkeeper.rs:182`). The token is in `~/Library/Application Support/plotkeeper/plotkeeper.running.json`, mode 0600, as `{"port", "token"}` (`server/src/lock.rs:14`, `:79-90`; folder from `hook/src/lib.rs:22-26`).

A mod passes the gate without a server change, by reading:

1. `readTextFile` the running file (inside home, so readable: `app:src/mods.rs:1299`).
2. `fetch` with `headers: { Cookie: "plotkeeper=<token>" }`. reqwest sets Host to `127.0.0.1:<port>` and sends no Origin, so both checks pass. This was read from the code and **not run**.
3. On a 403, read the file again: plotkeeper restarted.

Reading plotkeeper's own token file is not one of the CLI credential files `AGENTS.md` forbids. It is still a secret any mod could read, and herdr-app mods are unrestricted anyway.

**The commands a map mod would call** (`server/src/api.rs`):

| Need | Command | As-is? | Notes |
| --- | --- | --- | --- |
| Project list | `projects` (`api.rs:291`) | yes | `{path, gone}` per project (`server/src/projects.rs:97-106`). |
| A project's map | `map_state {project, fetch: false}` (`api.rs:158`) | yes | `source` is the raw `system-map.json` text; the client parses it (`server/src/map.rs:43-44`). Parts, actors, links and laws come from that parse, which lives in `ui/map-model.ts:31-57`. `fetch: true` runs `git fetch`, asks GitHub for PRs and reads CI (`map.rs:330-339`), so a mod should send `false`. Even `false` walks new commits and files their fog (`server/src/fog.rs:271-300`). |
| Positions | in `map_state.user.positions` | partly | Saved `[x, y]` per part or actor (`map.rs:76-81`). Placement is done in the page, not the server: `autoPlace` in `ui/map-model.ts:55-90` places what has no saved position and `ui/map.ts:359-368` saves the result through `map_save_positions`. So any project Daniel has opened in the Map view has every part's position on the server. A part added since has none until the page opens; the mod would port `autoPlace` (about 35 lines, pure) or leave it out. Plate size is 264 by 76 (`ui/map-model.ts:14`). |
| Fog per part | `map_state.fog` | yes | `thin` or `thick` per fogged part; a part not listed is clear (`map.rs:53-54`, `fog.rs:21-24`). |
| Laws | in `map_state.source` | yes | Parsed by the client, as above. CI per law is `map_state.ci`. |
| Staleness | `map_state.stale` | yes | Band 1 to 3 per stale Core part (`map.rs:67-69`). |
| PR briefs waiting | `briefs_waiting {cwd}` (`api.rs:212`) | yes | `{project, numbers}` (`server/src/pr_briefs.rs:444-456`). `map_state.ready` lists PRs ready for review. |
| One dot per project | `map_marks {projects}` (`api.rs:231`) | yes | `fog`, `broken` or `brief` per project; reads local refs and the last CI only (`map.rs:441-458`). |
| Sessions and state | `sessions` (`api.rs:76`) | yes | `Row {line, session}` per session, in list order (`server/src/lib.rs:597-616`). |
| Live updates | `GET /events` (`web.rs:238`, `:286-312`) | no | A stream; herdr-app's `fetch` cannot read one. Poll instead. |

All are JSON, all on 127.0.0.1 only. **Nothing is missing for a read-only mod**, given that it parses `system-map.json` itself and polls. What a mod cannot get from the server is the drawing: plates, links, fog style, camera. That is all in `ui/` (`ui/map.ts`, 545 lines; `ui/map-model.ts`, 657 lines).

### herdr's contribution rules

- **herdr TUI:** "Herdr does not accept unsolicited pull requests" (`tui:CONTRIBUTING.md:3`). Only maintainers and people on `.github/APPROVED_CONTRIBUTORS` may open implementation PRs; others are closed automatically (`:25`). An issue does not authorize a PR (`:31`).
- **herdr-app is different.** Its `CONTRIBUTING.md` (same at `v0.1.17` and `master`) takes code: "Discuss bigger changes in an issue first. Keep PRs small and focused." But "the layouts and mods Herdr ships take fixes only. Build the features you want as your own mod", and issues asking for a custom mod are closed. It invites issues for "things a mod cannot do yet (a missing API, an event, a setting)", with an issue template for that (`.github/ISSUE_TEMPLATE/mod-api.yml`). So the upstream path from a plotkeeper mod is a "mod can't do this yet" issue, such as a line primitive or a streaming fetch, not a PR of the mod.
- Plugins for the TUI are shared as the author's own GitHub repo tagged `herdr-plugin`, which the marketplace indexes (`tui-docs:plugins.mdx:380-390`). No upstream PR is involved.

## 4. Sizes

### (a) TUI launcher plugin: **S**

- A manifest with one pane entrypoint whose command is `plotkeeper`, and one action that opens it (`tui-docs:plugins.mdx:60-98`). A key binds to an action, not a pane (`type = "plugin_action"`, `:347-356`), so the action runs `$HERDR_BIN_PATH plugin pane open --plugin <id> --entrypoint <pane>` (`:184-190`) and exits. Commands are argv, not a shell (`:119-121`).
- `plotkeeper` already does both cases. A second start "opens the browser on the first and exits" (`server/src/bin/plotkeeper.rs:1-2`, `:93-97`). A first start serves in that pane, which matches "started by hand in any terminal" (`AGENTS.md`, "Implementation language"); Ctrl+C there stops it.
- Use a pane, not an action. Plugins "must stop detached background processes before their parent command or pane exits" (`tui-docs:plugins.mdx:220-222`), and startup hooks are one-shot, not daemons (`:256-258`).
- `herdr plugin link <dir>` for development; publish by tagging the repo `herdr-plugin` (`tui-docs:plugins.mdx:184-190`, `:380-390`).

### (b) Sidebar tokens: **M**

- herdr's side is one call: `herdr pane report-metadata <pane_id> --source … --token pk=…` (`tui-docs:cli-reference.mdx:309-312`). Tokens are at most 80 characters, 16 per report and 32 per pane, and are not restored after a herdr restart (`tui-docs:socket-api.mdx:755-769`).
- They show only where Daniel adds `$pk` to `[ui.sidebar.agents] rows` in his herdr config (`tui-docs:configuration.mdx:456-470`).
- plotkeeper's side is the work: the pane-to-session join (section 2), a process that keeps reporting while things change, and deciding which few words matter (needs you, brief waiting, fog count). The reporter can be plotkeeper's server calling the herdr CLI, or a plugin pane that polls plotkeeper. The first couples the server to herdr; the second needs the auth steps above.
- Plus a hook field, a frozen sample and tests if the join goes through the hook.

### (c) Minimal read-only herdr-app map mod: **L**

- Reading is S: three commands, one file, a poll.
- Drawing is the cost. Plates are easy with `absolute()` `div`s. Links need a generated SVG behind them, since no line element was found. Pan and zoom need a camera, which the page already has (`zoomAt`, `fitCamera` and `cameraRig`, `ui/map-model.ts:517-583`) but the mod would rewrite, with only element-local mouse moves at `v0.1.17`. Fog, tiers and laws need their own look in GPUI.
- It is a second renderer of the Map view, in another UI toolkit, against a mod API that is five weeks old and changes weekly (24 commits from `v0.1.17` to `master` in two days, and the window-wide mouse events in between). The map's look is still moving too (#378, #380 in the last few commits).

## 5. Recommendation

1. **Build (a).** It is small, needs no plotkeeper change, and teaches herdr's plugin model. It is your own repo, so herdr's PR policy does not apply.
2. **Hold (b)** until Daniel actually works in the herdr TUI daily. The value is real (needs you in the sidebar without switching to the browser), but it costs a hook field and a reporter, and herdr's tokens vanish on a herdr restart.
3. **Push back on (c).** It duplicates the Map view, whose whole point is the drawing, in a toolkit with no lines, against an API that moves weekly. If a herdr-app presence is wanted, two cheaper things get most of it:
   - A tiny mod, a button that runs `open <plotkeeper url>` with `exec` (`app-guide:1146`): **S**, the launcher again. On `master`, a `palette` list in `mod.json` adds it to the command palette (`2d1464e`'s `docs/mods.md`); `v0.1.17`'s guide does not have it.
   - A mod that lists projects with `map_marks` dots and sessions with their state, as text rows, and opens the browser on click: **M**. It uses only `div`, `fetch` and `exec`, all verified above.
4. **Upstream.** For the TUI, the path is issues with a reproduction, not PRs. For herdr-app, a "mod can't do this yet" issue is welcome, and a line or path element is a fair one if (c) is ever tried.
