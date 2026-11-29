# Dev-loop connection: from a read-only tab to a page you act from

> **Correction (2026-11-29):** Daniel runs Herdr.app with herdr-core (`hc`), not the herdr TUI this note's herdr facts describe. A run confirmed the jump from outside it: `herdr-app do agent.focus --terminal <t>`, then `open -a Herdr`. See section 4.0.
>
> **Answer:** Tools outside the editor that stick do two things: a click that lands you in the right file or the right agent's terminal, and status where you already look. The click back to the editor is the most-copied move in the evidence: Storybook, Vite, Next.js, Vue DevTools, Sourcegraph and Nx all added one, and T3 Code and Vibe Kanban have one. It runs as a local server endpoint that starts the editor's CLI, not as a browser link. Agent tools that can *act* on a session own or wrap its process, or use the harness's own channel (Claude Code's Remote Control). The ones that only watch send you to the native UI instead: herdr's `agent focus`, cmux's jump on a notification click, Workmux's `last-agent`. Even Claude Code's own agent view sends you into the session to answer a permission dialog. Embedding the dashboard in an IDE webview is the rarest pattern: no benchmark tool does it, VS Code's docs discourage it, Zed cannot host it, and the one agent tool that shipped one (Vibe Kanban) is sunsetting.
> **Evidence:** Strong for the editor openers, VS Code, Zed, herdr's CLI and socket, Claude Code's docs, and T3 Code's and Vibe Kanban's source (all primary). Moderate for "what sticks": survival and install counts show correlation, not cause. Weak for macOS window raising (docs, plus a third-party library) and for AgentsRoom (maker pages). Nothing was run against a live session.
> **For the studio:** The page cannot act today mainly because of its own answer hook. It holds a Claude Code ask only while the page shows that very session (`hook/src/answer.rs:226-230`), so an ask raised while Daniel is in herdr or the IDE goes straight to the terminal. The page also has no record of which herdr pane a session runs in, no address for one session, and no opener. The jump (idea 2) is cheap and the benchmarks agree on it. herdr already exposes `HERDR_PANE_ID`, `agent focus`, and a session-to-pane map through its own integration, and Ghostty 1.4's AppleScript can raise the window. Acting (idea 3) is cheapest as "jump, then answer natively", plus a wider answer hook for Claude Code. An IDE webview (idea 1) runs into the page's `SameSite=Strict` cookie and costs one plugin per editor. A cue-only extension (active file, status-bar item) keeps its one unique gain.

Research date: 2026-11-29. The studio's code is read at commit [`fbdeb5c`](https://github.com/danielrispler/plotkeeper/tree/fbdeb5c4e); code paths below are at that commit. herdr's CLI and socket schema were read from the installed `herdr 0.9.5` (`herdr <group>` help and `herdr api schema`), with no live state listed and no pane controlled.

**How to read this.** A sentence with a link is established by that source. A sentence marked **Inference** is my own reading, which the sources do not state. **Unverified** marks something that would need a run to confirm. GitHub issues, Hacker News and Reddit comments are **user reports**: they show what one person saw. Maker posts and changelogs are the maker's own claims about their product.

---

## Words used in this note

- **Dev loop:** where Daniel's hands are while he works: his IDE, and herdr's panes with the agents in them.
- **Jump:** one action on the page that puts the right IDE file, or the right herdr pane, in front of him, with the OS window raised.
- **Act:** a reply the page sends to a session: an answer to a question, plan or permission, a follow-up prompt, or an interrupt.
- **Opener:** a way to put a file at a line in an editor: a CLI (`code --goto`), a URL scheme (`vscode://file/…`), or an IDE's own API.
- **Benchmark tools:** herdr, cmux, Workmux, AgentsRoom, T3 Code and Cursor's cloud (formerly background) agents, with Zed second (`docs/agents/learning.md`, "Copy the standard shell").

---

## 1. What plotkeeper already has, and what stops it acting

Read at `fbdeb5c`. All of this is verified in the code or docs named.

**The page and its door.**

- The server listens on 127.0.0.1 only, on port 47800 or the next free one. The browser opens `/?token=<t>` once; the server swaps it for a cookie set `HttpOnly; SameSite=Strict`, and every later request needs that cookie, a `Host` of `127.0.0.1:<port>` or `localhost:<port>`, and a matching `Origin` when one is sent (`server/src/web.rs:1-7`, `:219-256`).
- The running server writes its port and token into `plotkeeper.running.json` beside its lock, so a second `plotkeeper` can open the browser on the first (`server/src/lock.rs:1-3`, `:14-15`).
- Started in a repository, `plotkeeper` opens the page with `#project=<path>` (#756), and the page opens on that project's map (`server/src/bin/plotkeeper.rs:37`, `ui/map-model.ts:646-647`, `ui/map.ts:166-172`). The browser is opened with macOS `open <url>` (`server/src/bin/plotkeeper.rs:64-79`). **Inference:** `open` on an http URL hands it to the default browser, which opens a new tab each time; nothing focuses a tab already open. The page has no address for one session: `#project=` is the only fragment it reads.

**Answering from the page already exists, for Claude Code only, in a narrow window.**

- The Claude Code plugin runs `plotkeeper-answer` synchronously on `PreToolUse` for `AskUserQuestion|ExitPlanMode` and on every `PermissionRequest`, with a 130 s timeout and the status line "Answer in the plotkeeper card" (`plugin/hooks/hooks.json:8`, `:13`). Answering from the page is Claude Code only (`docs/studio/plugin.md`, "What the Claude Code plugin does").
- The hook waits only if the page is watching **that** session at the moment of the ask: `watching.json` must name the session, its heartbeat must be under 5 s old and the server's pid alive (`hook/src/answer.rs:105-116`). Otherwise it returns at once and the terminal asks (`hook/src/answer.rs:226-230`). It also stops waiting as soon as the watch moves away (`hook/src/answer.rs:268-282`), after 120 s at most (`hook/src/answer.rs:33-36`).
- The page watches only the selected session, and only while the tab is visible (`ui/answer.ts:46`, `:87`).
- **So:** a question asked while Daniel is in herdr or his IDE, which is the normal case, is never answerable from the page; opening the page a second later shows it but cannot reply. Codex, agy, Cursor and the rest keep their own prompts (`docs/studio/behaviour/cards.md`, line 31). Auto-mode blocked commands have no card by design (#572).

**The page knows the agent's process, not its terminal.**

- The hook records the agent's pid (the hook's parent, or the grandparent past a shell, or `PLOTKEEPER_AGENT_PID`) and drops it for IDE-hosted processes (`hook/src/lib.rs:1239-1264`, `hook/src/main.rs:69-77`). It reads no `HERDR_PANE_ID`, `TMUX_PANE`, `TERM_PROGRAM` or tty (grep of `hook/src` and `core/src` for those names finds only `PLOTKEEPER_*`).
- So no session row can say "this is herdr pane `w1:p3`" or "this is Ghostty", which every jump needs.

**The page opens nothing in an editor.** "The page has no editor to open a file in" (`docs/studio/behaviour/rail.md`, line 38; `ui/map-brief-model.ts:259`). Two comments still say "Open in editor" (`ui/evidence.ts:165`, `ui/map-drawer.ts:3`) but no code behind them opens one (grep of `ui/` and `server/src/` for `vscode`, `zed`, `cursor://`, `open_in`).

**It has been an owner of terminals before.** The Tauri app owned the terminals through its terminal daemon, with a focus mode where the terminal took the window and a typing rule that waits for Daniel's draft (`docs/studio/CONTEXT.md`, **Terminal daemon** (retired), **Draft**). Spec #319 retired it: "Developers will not leave their IDE for it, and Daniel no longer wants to keep a second IDE alive: he is moving his own daily work to herdr" ([#319](https://github.com/danielrispler/plotkeeper/issues/319)). Any idea that has the page own terminals again reverses that decision.

**herdr already exposes what a jump needs** (read from the installed `herdr 0.9.5`: `herdr pane`, `herdr agent`, `herdr tab`, `herdr workspace`, `herdr plugin`, `herdr notification` help, and `herdr api schema`; nothing was listed or controlled):

- Every managed pane gets `HERDR_WORKSPACE_ID`, `HERDR_TAB_ID` and `HERDR_PANE_ID` (herdr's agent skill, the copy installed for Claude Code at `~/.claude/skills/herdr/SKILL.md`, "Use IDs and caller context"; `herdr --skill` prints it). An agent's hook inherits its agent's environment, so **Inference:** `plotkeeper-hook` could read `HERDR_PANE_ID` beside the pid it already records.
- `herdr agent focus <target>` and `herdr pane focus`/`tab focus`/`workspace focus` exist; the socket has `pane.focus` with `{pane_id}` and `agent.focus` with `{target}` (schema `request.oneOf[69]`, `[43]`). The skill says "explicit focus commands mark the target seen, while reads do not".
- An agent's record carries `agent_session` (`{source, agent, kind, value}`), `cwd`, `pane_id`, `tab_id`, `workspace_id` and `focused` (schema `AgentInfo`), and `pane.report_agent_session` takes an `agent_session_id` and a `resume_argv` (schema `PaneReportAgentSessionParams`). **Inference:** when herdr's own integration reports Claude Code's session id, `herdr agent list` maps a plotkeeper session to its pane with no hook change at all. **Unverified:** that `herdr integration install claude` reports `session_id` there.
- `herdr agent prompt <target> <text>` refuses an agent "already waiting at an approval or question dialog" with `agent_blocked`; `herdr agent send-keys` sends logical keys (skill, "Start and coordinate an agent").
- `herdr pane report-metadata --token NAME=VALUE --state-label STATUS=TEXT --title …` and `herdr workspace report-metadata --token` let an outside source put text on herdr's own rows (`herdr pane` help).
- `herdr plugin pane open|focus|close` and `plugin.action.list/invoke` exist (`herdr plugin` help; schema).
- `herdr notification show <title> --body … --sound none|done|request` (`herdr notification` help).
- **Limit:** herdr's focus moves herdr's own selection. Whether it also raises the host terminal's macOS window is **unverified** here (section 4).

---

## 2. Agent dashboards: how the ones that let you act get that power

Every tool below was checked in its own docs or source on 2026-11-29. The question for each: can you act on a session from it, and how does it get to the session?

| Tool | Where it lives | Can you act on a session? How | Jump to the editor | Source |
|---|---|---|---|---|
| **Claude Code Remote Control** | claude.ai/code and the Claude phone app, for a session running on your machine | Yes, fully: send messages "from your terminal, browser, and phone interchangeably", set model and effort, fork. Started per session with `--remote-control`, `/remote-control`, a `claude remote-control` server, or an auto-connect setting (`remoteControlAtStartup`). Subscription only; Team and Enterprise need an admin toggle | n/a | [Remote Control](https://code.claude.com/docs/en/remote-control) |
| **Claude Code agent view** (`claude agents`, research preview) | A TUI in a terminal | Partly: a peek panel replies to a question or picks a numbered choice "without attaching", but "for a permission prompt or other dialog, replying doesn't answer it. To answer the dialog, attach". Lists only **background** sessions: "Interactive sessions you have open in other terminals don't appear until you background them" | n/a | [agent view](https://code.claude.com/docs/en/agent-view.md) |
| **Claude Code deep links** | OS URL handlers | Start only: `claude-cli://open?cwd=…&q=…` opens a **new** terminal window with the prompt filled, never sent; on macOS it "remembers the terminal from your most recent interactive session", iTerm2, Ghostty, kitty, Alacritty, WezTerm and Terminal.app. No parameter resumes or focuses an existing session | `vscode://anthropic.claude-code/open?session=<id>`: "If the session is already open in a tab, that tab is focused" | [deep links](https://code.claude.com/docs/en/deep-links.md), [VS Code](https://code.claude.com/docs/en/vs-code) |
| **Claude Code `/ide`** | The CLI connected to the IDE extension | n/a. The CLI "includes your current editor selection and the path of the active file as context on each prompt" and "opens diffs in VS Code's native diff viewer" | The agent drives the IDE, not a dashboard | [VS Code](https://code.claude.com/docs/en/vs-code) |
| **T3 Code** | Web app, also desktop | Yes: it starts and owns the agent processes (its README lists Codex, Claude, Cursor, Grok Build and OpenCode) | An "Open in" picker on chats, diffs, files and markdown links. Locally the server runs the editor's CLI (`cursor --classic --goto`, `code --goto`, `zed <path>`, JetBrains `--line`/`--column`, 26 editors in one table); for a remote host it builds URL-scheme links (`vscode`, `cursor`, `zed`, …) instead | [`packages/contracts/src/editor.ts`](https://github.com/pingdotgg/t3code/blob/0fbd32628b41e1de98f14b2ac178b50409cabc91/packages/contracts/src/editor.ts), [`apps/web/src/remoteOpen.ts`](https://github.com/pingdotgg/t3code/blob/0fbd32628b41e1de98f14b2ac178b50409cabc91/apps/web/src/remoteOpen.ts), [README](https://github.com/pingdotgg/t3code) |
| **Vibe Kanban** (sunsetting since 2026-04-10) | `npx` local web page | Yes: it starts agents in its own workspaces and sends review comments "directly to the agent without leaving the UI" | "Open in IDE" spawns the editor's CLI (VS Code, Insiders, Cursor, Windsurf, IntelliJ, Zed, Xcode, Antigravity, custom); for SSH it returns `vscode://vscode-remote/ssh-remote+…` or `zed://ssh/…`. On first open it auto-installs its VS Code extension `bloop.vibe-kanban` ("Control your Vibe Kanban coding agents from within VS Code"), which shows 6,820 installs against the repo's 28,850 stars | [`editor/mod.rs`](https://github.com/BloopAI/vibe-kanban/blob/80b5ab49eaf4433e08ec71fc4ac77774b24d46a0/crates/services/src/services/config/editor/mod.rs) lines 143-200, [README](https://github.com/BloopAI/vibe-kanban), [shutdown post](https://www.vibekanban.com/blog/shutdown), [Marketplace](https://marketplace.visualstudio.com/items?itemName=bloop.vibe-kanban) |
| **Conductor** | Mac app | Yes, its own workspaces; an HTTP API (beta) sends prompts and reads replies for cloud workspaces, and responses carry a `deepLink` "to open it in Conductor" | "use agents directly in Conductor, or open the workspace in your IDE" | [workflow](https://www.conductor.build/docs/concepts/workflow), [API](https://www.conductor.build/docs/api) |
| **AgentsRoom** | Desktop app plus phone companion | Yes, it "spawns real CLI processes", each "in its own isolated xterm.js PTY". A **Question pop-up** (off by default) lets you "Allow, Always allow or Deny a permission request with the command or file shown", or type a reply, "without opening AgentsRoom". A local status API lets "a tmux status line" read agent status | Not documented; it has its own file editor | [features](https://agentsroom.dev/llms.txt) (maker pages: notifications, multi-project, multi-agent-dashboard) |
| **Cursor cloud agents** | cursor.com/agents (installable as a PWA on Android), iOS app, Slack, Linear, Cursor Desktop | Yes, follow-ups from any of them; "Take control of the agent's desktop" | Handoff is git: agents "push changes to your repo" | [Cloud Agents](https://cursor.com/docs/cloud-agent) |
| **Claude Squad** | Go TUI over tmux | Yes, by attaching: `↵/o` "Attach to the selected session to reprompt", `ctrl-q` detach; `--autoyes` accepts prompts | n/a | [README](https://github.com/smtg-ai/claude-squad) |
| **Happy** | Phone, web and desktop apps | Yes, because the agent was started through it: "The original CLI wraps the Claude Code and Codex harnesses directly in your terminal and lets you continue from your phone" (`happy claude`) | n/a | [README](https://github.com/slopus/happy) |
| **Crystal** | Desktop app; deprecated February 2026 for Nimbalyst | Own sessions | n/a | [repo](https://github.com/stravu/crystal) |
| **herdr** | The terminal itself | Yes: it owns the PTY, so `agent prompt`, `send-keys` and `focus` work on any agent in it | Not its job | section 1 |

**What the table says.**

1. **Acting needs a hand on the process.** Every tool that can reply owns or wraps the agent (T3 Code, Vibe Kanban, Conductor, AgentsRoom, Claude Squad, Happy, herdr's PTY) or rides the harness's own channel (Remote Control). A pure observer of hooks, as plotkeeper is, can only answer what a synchronous hook holds open, and only while it holds it. **Inference** from the table; no tool states it.
2. **Even first-party, permission dialogs are the hard part.** Claude Code's own agent view answers a question from its peek panel but sends you into the session to answer a permission dialog ([agent view](https://code.claude.com/docs/en/agent-view.md)). AgentsRoom's pop-up can answer one because it owns the PTY.
3. **"Open in editor" is universal among the web-first tools, and it is a server-side CLI call, not a browser link.** T3 Code and Vibe Kanban both spawn the editor's CLI from their local server and fall back to `vscode://`/`zed://` links only for remote hosts (sources above). Both keep a table of editors with each one's argument style.
4. **IDE extensions are a side door, not the main one.** Vibe Kanban auto-installs its VS Code panel on the first "Open in IDE", and its install count is a quarter of its stars (**Inference:** auto-install inflates that count, so deliberate use is lower). Claude Code's IDE work goes the other way: the agent reads the IDE's active file and opens diffs in it.

---

## 3. Dev dashboards outside the editor: what stuck and what did not

Read for this note by a research helper on 2026-11-29. Install counts are cumulative and npm counts include CI, so they show reach, not daily use.

| Tool | Where it lives | Fate | What the source says about why | Source |
|---|---|---|---|---|
| **Sourcetrail** (code-graph explorer) | Desktop app | Archived 14 December 2021 | It went free in 2019 after too few paying customers (secondary, quoting the makers). The 2021 reasons post did not load: **unverified** | [repo](https://github.com/CoatiSoftware/Sourcetrail), [InfoWorld](https://www.infoworld.com/article/2264662/sourcetrail-code-navigator-now-free-open-source.html) |
| **CodeSee** (codebase maps) | Browser | Bought by GitKraken in May 2024; maps folded into its "DevEx platform", with no word on where they live | A co-founder's post gives a commercial shutdown on 22 February (year **unverified**, likely 2024) | [GitKraken](https://www.gitkraken.com/blog/gitkraken-launches-devex-platform-acquires-codesee) |
| **Nx graph** | `nx graph` opens a browser window; Nx Console shows the same graph in VS Code, JetBrains and Cursor | Both alive; Nx Console has 2,375,009 Marketplace installs | Nx Console "visualizes the Nx project & task graphs right in your editor", focused on the current file, and opens "the files behind project dependencies with a single click" | [explore-graph](https://nx.dev/docs/features/explore-graph), [Nx Console](https://github.com/nrwl/nx-console), [Marketplace](https://marketplace.visualstudio.com/items?itemName=nrwl.angular-console) |
| **Storybook** | Browser tab from a dev server | Thriving (35.2M npm downloads a week) | Core "open in editor" merged 2025-09-18, dev only, through `launch-editor`; community add-ons did it before. No Storybook-made VS Code extension; WebStorm 2026.1 adds a "Storybook Connect" tool window | [PR #32452](https://github.com/storybookjs/storybook/pull/32452), [WebStorm](https://www.jetbrains.com/help/webstorm/storybook-connect.html), [npm](https://api.npmjs.org/downloads/point/last-week/storybook) |
| **Jupyter** | Browser, and notebooks inside VS Code | Browser Jupyter survives as a second tool | Main editor (PSF/JetBrains 2023): VS Code 41%, Jupyter Notebook 3%, JupyterLab 1%; "used in addition": Jupyter Notebook 20% | [Python survey 2023](https://lp.jetbrains.com/python-developers-survey-2023/) |
| **Sourcegraph** | Browser search; IDE and code-host extensions | 2022: retired its extension framework and made **open-in-editor** a built-in; its local app was later deprecated, users moved to the VS Code extension; 7.0 (2026-02-25) replaces Cody in the browser with Deep Search, "does not affect Cody … in your editor" | | [deprecation](https://4.2.sourcegraph.com/extensions/deprecation), [app FAQ](https://handbook.sourcegraph.com/departments/engineering/teams/app/app-faq), [7.0](https://sourcegraph.com/changelog/7-0-removals-deprecations) |
| **Swimm** | Web app plus IDE plugins | IDE plugin added May 2023 | Cites "4 hours a week reorienting ourselves after switching between apps"; still, "some of the features are not available via the IDE plugin" (maker) | [blog](https://swimm.io/blog/announcing-swimm-s-ide-plugin-the-most-intuitive-way-to-document-code), [help](https://swimm.zendesk.com/hc/en-us/articles/41205785016347) |
| **Backstage** | Browser portal | Alive, low uptake outside Spotify | "Spotify officials have publicly estimated that the average Backstage adoption rate is 10%" (press, quoting the maker); CNCF: "complex, and almost always requires significant investment" | [TechTarget](https://www.techtarget.com/searchITOperations/news/366558592/Behind-the-scenes-Spotify-Backstage-a-work-in-progress), [CNCF](https://contribute.cncf.io/techdocs/analyses/2023/backstage/insights-summary) |
| **Vue DevTools** | Browser extension, now pushed to a Vite plugin | v9's extension "can't open source files … Use the Vite plugin instead" | Open-in-editor needs the dev server, which the extension does not have | [open in editor](https://devtools-next.vuejs.org/getting-started/open-in-editor) |
| **Vite / webpack overlays** | Inside the app's own page | Relied on widely: a Vite regression in `/__open-in-editor` broke the overlay's links and the Svelte inspector | | [vite#20563](https://github.com/vitejs/vite/issues/20563), [webpack-dev-server#4587](https://github.com/webpack/webpack-dev-server/pull/4587) |
| **GitKraken → GitLens** | Desktop app → VS Code extension | The commit graph moved into GitLens (54.2M installs), now its "main interactive view" | | [Marketplace](https://marketplace.visualstudio.com/items?itemName=eamodio.gitlens) |
| **CodeScene** | Web dashboard plus PR reviews | Added an IDE extension | "a PR is pretty late in the development process" (maker) | [blog](https://codescene.com/blog/sneak-peek-of-the-ide-integration) |
| **SciTools Understand** | Desktop app | Went from one-way "open in VS Code" to a VS Code extension backed by its own language server | | [docs](https://docs.scitools.com/help/editor/understand-for-vscode.html) |
| **dependency-cruiser, Madge** | CLIs | Alive (9.4M and 3.7M npm a week) | They live in CI as eslint-like text; the graphs are extras | [dependency-cruiser](https://github.com/sverweij/dependency-cruiser), [Madge](https://github.com/pahen/madge) |

**On interruptions.** Developers in one observation study switched tasks 13.3 times an hour (slides summarising the study, secondary: [slides](https://www.slideshare.net/slideshow/software-developer-productivity-what-we-know-and-how-to-make-it-better/59659312)). In recorded sessions only about 10% resumed coding within a minute of an interruption, and "return to last edit" was a common resumption strategy ([Parnin and Rugaber](https://sites.cc.gatech.edu/reverse/repository/resumptionstrategies.pdf)). Self-interruptions, a switch you choose, were more disruptive than external ones ([arXiv 1805.05508](https://arxiv.org/pdf/1805.05508)). **Inference:** each visit to the page is a self-interruption, and the cost is paid on the way back, which is what a jump shortens.

**Patterns the evidence supports** (correlation, not proof that the move caused survival):

1. **Standalone visualizers with no way back to the editor died or were absorbed:** Sourcetrail, CodeSee, Sourcegraph's local app.
2. **Browser tools that stuck added a click back to the editor:** Storybook (2025), Vue DevTools, Vite and webpack overlays, Sourcegraph (2022), Nx. It is the cheapest and most copied move in the table.
3. **Vendors put the same view inside the IDE, not the reverse:** Nx Console, GitLens, Swimm, CodeScene, Understand. Their stated reasons are switching cost and feedback that arrives too late. None of them dropped the outside view.
4. **A tab survives when it is a live sidecar of something you already run**: a dev server's page (Storybook, DevTools, overlays), or a second tool beside the main editor (Jupyter at 20%).
5. **Destinations you must remember to visit get low use** (Backstage's 10%).

---

## 4. Terminals and multiplexers: jumping to a pane, and acting in it

Docs and source read for this note by a research helper on 2026-11-29, plus the local `herdr 0.9.5` and `tmux 3.8`. No focus or input command was run against a live session.

### 4.0 Correction, 2026-11-29: Daniel runs Herdr.app, not the herdr TUI

Checked on Daniel's machine after this note was written. Sections 4.1, 4.4 and the herdr parts of sections 7 to 9 describe the herdr terminal multiplexer (`herdr 0.9.5`, Homebrew). Daniel doesn't use it: `herdr session list` shows its only session `stopped`, and `herdr agent list` answers `server_not_running`. He works in **Herdr.app** (`dev.herdr.app` 0.1.18, a native GPUI window), whose terminals run in **herdr-core**, `hc` 0.1.22 (`~/.local/bin/herdr-core`, pid parent `/Applications/Herdr.app`). Its guide is `~/.config/herdr-app/AGENTS.md`, which the app writes; the older note [herdr.md](herdr.md) read both repos. What was run, from a Claude Code session inside Herdr.app:

- **Session-to-terminal identity is in the environment.** Every terminal's process gets `HC_TERMINAL_ID` (`t10y`), `HC_TERMINAL_SOCKET` and `HC_SCOPE` (`env`, run). plotkeeper's hook runs as a child of the agent, so it can read `HC_TERMINAL_ID`; it doesn't yet (`grep -rn HERDR server hook ui` finds only test fakes for a delegate script). `hc ls --json` lists live terminals with `address`, `agent` (`claude-code`), `cwd`, `status` (`working`) and `turn` (run).
- **The jump works from outside the window, in two steps.** `herdr-app do agent.focus --terminal t10y` answered `{"ok": true}` and `herdr-app status` then showed `"agent": "t10y"`. With Chrome frontmost, Chrome **stayed** frontmost (`lsappinfo front`). `open -a Herdr` then brought Herdr to the front. So: `agent.focus` switches the view and `open -a Herdr` raises the window. No Automation prompt appeared, since `herdr-app do` uses the app's own channel and `open -a` sends no Apple Event a prompt guards. (`herdr-app do` with a JSON object of the shape `{"name":…,"terminal":…}` did not switch the agent, so pass flags.)
- **No URL scheme.** `Info.plist` has no `CFBundleURLTypes`, so a `herdr://` link from the page can't work; the server has to run the two commands.
- **The way back is a mod.** Herdr.app mods are JavaScript drawn natively (gpui-kit). The guide says they can "fetch URLs", "run programs (`exec`)", run "any app command", rebind any key, and use `cx.timer.every(ms, …)`. They cannot use "HTML, CSS, a web view". Root `link_handlers` choose which mods handle Cmd-click on links in terminals, and a root `toast` mod replaces how every notification shows (guide, lines 33-41, 290-298). So a mod can poll plotkeeper's local API, draw a cue on an agent's row ("plan ready", "brief waiting"), and open the page on a key or a click (`exec("open", [url])`). **Unverified:** no mod was written.
- **Inference:** herdr TUI facts that don't carry over: `HERDR_PANE_ID`, `report-metadata` tokens, `herdr-plugin.toml`, and `herdr integration install claude`. Their Herdr.app counterparts are `HC_TERMINAL_ID`, a mod, and a terminal's labels (`hc label <t> k=v`).

### 4.1 herdr

- **Reachable from outside.** The socket is newline-delimited JSON at `~/.config/herdr/herdr.sock` (a named session's under `~/.config/herdr/sessions/<name>/`), chosen by `--session`, then `HERDR_SOCKET_PATH`, then `HERDR_SESSION` ([socket API](https://herdr.dev/docs/socket-api/)). No authentication is documented beyond the file's permissions (**unverified**). So a process outside herdr, such as plotkeeper's server, can call it. Note that the herdr skill tells *agents* not to control herdr from outside it; that is advice to agents, not a limit of the socket.
- **It already maps Claude Code sessions to panes.** `herdr integration install claude` writes `~/.claude/hooks/herdr-agent-state.sh` and adds it to Claude Code's settings: "The hook reports Claude Code session identity to the local Herdr socket on session start. Claude Code state comes from Herdr's screen manifest detection" ([integrations](https://herdr.dev/docs/integrations/)). Codex gets the same through `~/.codex/hooks.json`. `agent list` and `pane list` then carry a read-only `agent_session` with the session id ([socket API](https://herdr.dev/docs/socket-api/)). A user report confirms the pane's `agent_session` follows Claude's `SessionStart`, including a wrong replacement when a nested `claude -p --resume` inherits `HERDR_PANE_ID` ([herdr#4919](https://github.com/herdrdev/herdr/issues/4919), user report).
- **Pane identity.** Each pane process gets `HERDR_ENV=1`, `HERDR_PANE_ID` (`w1:p1`), `HERDR_TAB_ID`, `HERDR_WORKSPACE_ID`, `HERDR_SOCKET_PATH` and `HERDR_BIN_PATH`; a pane moved to another workspace gets a new id, and the old one stays an alias ([add herdr support](https://herdr.dev/docs/add-herdr-support/)).
- **Focus is inside herdr only.** Since v0.9.1 "`agent focus` and `pane move --focus` now move attached clients to the requested pane" ([v0.9.1](https://github.com/herdrdev/herdr/releases/tag/v0.9.1)). No doc says it raises the host terminal on macOS; only on Windows does clicking a system notification "bring its terminal window forward" ([v0.9.4](https://github.com/herdrdev/herdr/releases/tag/v0.9.4)). On macOS, herdr's `system` toasts use `terminal-notifier` and, "for a supported, detected terminal, it can activate the terminal app when you click the notification" ([configuration](https://herdr.dev/docs/configuration/)).
- **Acting.** `agent.prompt` (with an optional wait), `pane.send_text`, `pane.send_keys`, `agent.send_keys`; agent states include `blocked` ("approval/question UI recognised") and `done` (idle, not yet seen) ([socket API](https://herdr.dev/docs/socket-api/)). `agent prompt` refuses a `blocked` agent (section 1). So herdr can type a follow-up for plotkeeper, and can press keys in a dialog, but answering a dialog by keys means knowing the dialog's layout.
- **Display on herdr's own rows.** `pane.report_metadata` sets display-only `title`, `state_labels` and `tokens` (at most 16 keys a report, 32 a pane), shown as `$name` in sidebar rows, with a TTL ([integrations, "Custom status labels"](https://herdr.dev/docs/integrations/)).
- **Plugins, keys and links.** A plugin (`herdr-plugin.toml`) declares `[[actions]]`, `[[panes]]`, `[[link_handlers]]` and `[[keys.command]]`; an action gets the focused pane in `HERDR_PANE_ID` and `HERDR_PLUGIN_CONTEXT_JSON`. "The entire Herdr CLI is the plugin API." Plugin panes are terminal-only: "native non-terminal plugin UI are not part of plugin v1" ([plugins](https://herdr.dev/docs/plugins/)). With mouse capture on (the default), Ctrl-click on a link in a pane runs a matching `link_handler` first; "Unmatched http:// and https:// links open in the default browser"; other schemes need a plugin ([plugins](https://herdr.dev/docs/plugins/); a custom-scheme bug was reported and closed: [herdr#4874](https://github.com/herdrdev/herdr/issues/4874), user report).
- **Window title.** herdr can set the outer terminal's title from `{workspace}`, `{tab}`, `{pane}` (`ui.window_title`, [v0.8.2](https://github.com/herdrdev/herdr/releases/tag/v0.8.2)), which a script could match.

### 4.2 The other benchmark terminals

- **cmux** refuses outside callers by default: its socket mode "cmux processes only" means "Only processes spawned inside cmux terminals can connect"; `allowAll` needs `CMUX_SOCKET_MODE=allowAll` ([API](https://cmux.com/docs/api)). Inside, it has `select-workspace`, `focus-panel`, `send --surface`, `notify`, and "Click a notification to jump to that workspace" ([notifications](https://cmux.com/docs/notifications)). It also has an in-app browser pane, `cmux browser open <url>`, and registers itself as an `http`/`https` handler ([browser](https://cmux.com/docs/browser-automation)). **Inference:** cmux is the one benchmark that would show plotkeeper's page *beside* the agent, inside the terminal.
- **Workmux** jumps with plain tmux, `switch-client -t <pane_id>` ([source](https://github.com/raine/workmux)); its `workmux dashboard` is a TUI meant for a tmux `display-popup`, and `workmux last-done` / `last-agent` jump to the latest finished or waiting agent ([README](https://github.com/raine/workmux)). Status comes from hooks calling `workmux set-window-status working|waiting|done` ([status tracking](https://workmux.dev/guide/status-tracking/)). It raises no OS window.
- **tmux**: `$TMUX_PANE` is a pane id that never changes, `switch-client -c <client> -t %N` jumps, `send-keys -l` types literally; "tmux never raises the host terminal window" ([tmux(1)](https://man7.org/linux/man-pages/man1/tmux.1.html)).

### 4.3 Raising the terminal's window on macOS

- **Ghostty** has AppleScript since 1.3.0, on by default, with "the system will prompt before another app can control Ghostty" ([AppleScript](https://ghostty.org/docs/features/applescript)). Its dictionary has `focus` ("Focus a terminal, bringing its window to the front"), `input text` and `send key`; terminals expose `tty` and `pid` from v1.4.0 (2026-10-27) ([Ghostty.sdef](https://github.com/ghostty-org/ghostty/blob/main/macos/Ghostty.sdef)). So with 1.4 one script finds the terminal by tty and raises it. Clicking a Ghostty notification focuses the surface that sent it (`handleUserNotification`, [Ghostty.App.swift](https://github.com/ghostty-org/ghostty/blob/main/macos/Sources/Ghostty/Ghostty.App.swift)).
- **iTerm2** AppleScript (labelled deprecated, Python API preferred) has session `tty`, window `select` and `write text` ([scripting](https://iterm2.com/documentation-scripting.html)). **WezTerm** `wezterm cli activate-pane --pane-id` and **kitty** `kitten @ focus-window --match id:` switch inside the app; kitty needs `allow_remote_control` (default `no`) and `listen_on` ([WezTerm](https://wezterm.org/cli/cli/activate-pane.html), [kitty](https://sw.kovidgoyal.net/kitty/remote-control/)). Neither is documented to raise itself over Chrome.
- **VS Code and Cursor terminals** cannot be focused one by one from outside; only the window (a third-party library's claim, `focal`'s [vscode.rs](https://docs.rs/crate/focal/0.2.8/source/src/terminals/vscode.rs)).
- **Prior art in Rust:** the `focal` crate goes process → tmux or zellij pane → tty → owning terminal → that terminal's focus, with a single-window raise that "Requires accessibility permissions on macOS" or a whole-app activation that needs none, and calls `open -a` "the most reliable method" ([focal 0.2.8](https://docs.rs/crate/focal/0.2.8)). It has no Ghostty handler.
- **macOS limits.** Since macOS 14, activation is cooperative: the frontmost app yields, then the target activates ([Apple](https://developer.apple.com/documentation/appkit/passing-control-from-one-app-to-another-with-cooperative-activation)); a user report says a background app's `activate` silently fails ([forum](https://developer.apple.com/forums/thread/793253), user report). **Inference:** plotkeeper's server has no window, so it should raise the terminal with `open -a` or an Apple Event, never by activating itself. Apple Events bring a one-time Automation prompt, attributed to whichever app macOS deems responsible for the server (**unverified**: probably the terminal it was started from).

**The jump is two steps in every terminal** (**Inference**, from the facts above): focus the pane inside the multiplexer (`herdr agent focus <pane>`, `tmux switch-client`), then raise the terminal app (`open -a Ghostty`, or Ghostty's `focus` by tty). Only Ghostty 1.4+, iTerm2 and Terminal.app do both in one AppleScript.

### 4.4 The way back: from the terminal to the page

- **Claude Code's status line** gets `session_id` and can print OSC 8 links ("Cmd+click on macOS"), refreshing on `refreshInterval`; Terminal.app cannot click them ([status line](https://code.claude.com/docs/en/statusline)). Inside herdr, Ctrl-click on an `http://` link opens the default browser (4.1).
- **Hooks cannot print links:** `terminalSequence` is "Restricted to OSC 0/1/2/9/99/777 and BEL"; OSC 8 is rejected, and it does not work from `async` hooks ([hooks](https://code.claude.com/docs/en/hooks)). A hook can raise a desktop notification instead.
- **`terminal-notifier -open URL`** opens "Web, file or any custom scheme" on click, and `-execute` runs a command ([terminal-notifier](https://github.com/julienXX/terminal-notifier)): a notification whose click opens plotkeeper at the session, or runs the jump.
- **A herdr key**: a plugin action bound with `[[keys.command]]` gets the focused pane and can run `open "http://127.0.0.1:<port>/…"` (4.1). **Unverified**: not built or tried.

---

## 5. IDE surfaces, openers, installed windows and menu bars

Docs and source read for this note by a research helper on 2026-11-29.

### 5.1 VS Code and its forks

- **Webviews are discouraged for this kind of feature.** They "should also be used sparingly and only when VS Code's native API is inadequate" and "are resource heavy" ([webview guide](https://code.visualstudio.com/api/extension-guides/webview)). The UX guidelines' don'ts include "Add functionality that is unrelated to the editor or workspace" and "Repeat existing functionality" ([UX guidelines](https://code.visualstudio.com/api/ux-guidelines/webviews)).
- **State is lost when hidden.** "Any state inside the webview will be lost when the webview is moved to a background tab"; `retainContextWhenHidden` keeps it but "has high memory overhead" (webview guide). **Inference:** the page keeps a live event stream and a drawn map, so a sidebar view would either rebuild on every reveal or pay the memory.
- **Framing a localhost server is the documented pattern:** an iframe in the webview, its address from `env.asExternalUri` (a no-op when the extension runs locally) or `portMapping`; the returned URI "may not reference localhost at all", so "use it in its entirety" ([remote extensions](https://code.visualstudio.com/api/advanced-topics/remote-extensions)).
- **A built-in browser since 1.109 (January 2026):** "a new integrated browser for VS Code desktop"; localhost links in the terminal and chat open in it by default (`workbench.browser.openLocalhostLinks`) ([1.109](https://code.visualstudio.com/updates/v1_109), [integrated browser](https://code.visualstudio.com/docs/debugtest/integrated-browser)). No extension API opens a URL in it. Whether Cursor has the same browser is **unverified**.
- **Active file and links.** `onDidChangeActiveTextEditor` gives the active file; `registerUriHandler` takes `vscode://<publisher>.<ext>/…` links (one handler per extension, "the topmost window will handle the uri"); `env.uriScheme` gives the fork's own scheme ([API](https://code.visualstudio.com/api/references/vscode-api)). `vscode://file/<abs>:L:C` opens a file at a line; `code -g file:L:C`, `-r` to reuse the window ([command line](https://code.visualstudio.com/docs/configure/command-line)).
- **Forks.** Cursor's app bundle registers `cursor` (read from `/Applications/Cursor.app/Contents/Resources/app/product.json` on this Mac) and "Cursor uses the Open VSX extension registry" ([Cursor](https://cursor.com/docs/configuration/extensions)); VSCodium uses `vscodium` and Open VSX ([prepare_vscode.sh](https://github.com/VSCodium/vscodium/blob/master/prepare_vscode.sh)). So one extension goes to two registries. That `cursor://file/…` behaves as `vscode://file/…` is **unverified** in a Cursor source (shared VS Code code makes it likely). T3 Code passes `--classic` to `cursor` so that "File and workspace opens must target the IDE even when the Agents Window is active" ([editor.ts](https://github.com/pingdotgg/t3code/blob/0fbd32628b41e1de98f14b2ac178b50409cabc91/packages/contracts/src/editor.ts)).

### 5.2 JetBrains and Zed

- **JetBrains** can show a web page in a tool window through JCEF, with `JBCefJSQuery` as the bridge; since 2026.2 a plugin declares `com.intellij.modules.jcef` and checks `JBCefApp.isSupported()` ([JCEF](https://plugins.jetbrains.com/docs/intellij/embedded-browser-jcef.html)). The open-file REST call on port 63342 lives in the separate **IDE Remote Control** plugin and asks the user to confirm each outside request ([OpenFileHttpService.kt](https://github.com/JetBrains/intellij-community/blob/master/plugins/remote-control/src/org/jetbrains/ide/OpenFileHttpService.kt), [HttpRequestHandler.kt](https://github.com/JetBrains/intellij-community/blob/master/platform/platform-util-netty/src/org/jetbrains/ide/HttpRequestHandler.kt)). `jetbrains://…/navigate/reference` is internal and undocumented ([JBProtocolNavigateCommand.kt](https://github.com/JetBrains/intellij-community/blob/master/platform/lang-impl/src/com/intellij/navigation/JBProtocolNavigateCommand.kt)); the documented opener is `idea --line N --column N <path>`, whose launcher is not installed by default ([docs](https://www.jetbrains.com/help/idea/opening-files-from-command-line.html)).
- **Zed has no UI for extensions.** Extensions provide "Languages, Debuggers, Themes, Icon Themes, Snippets, MCP Servers" ([extensions](https://zed.dev/docs/extensions/developing-extensions)). The request "Webview via Extensions" has 517 reactions (user reports), and a collaborator wrote on 2026-01-28 "I don't want this for extensions as the title implies" ([zed#21208](https://github.com/zed-industries/zed/issues/21208)). Zed's source handles `zed://file/<abs>:L:C` though the user docs do not list it ([open_listener.rs](https://github.com/zed-industries/zed/blob/main/crates/zed/src/zed/open_listener.rs)); the CLI is `zed file:L:C` ([CLI](https://zed.dev/docs/reference/cli)).

### 5.3 The open-in-editor pattern

- **Two camps.** (a) The page calls its own local server, which runs the editor's CLI: Vite's `/__open-in-editor`, Next.js's `/__nextjs_launch-editor`, the Vue and Svelte inspectors, Nuxt DevTools ([Vite server](https://github.com/vitejs/vite/blob/main/packages/vite/src/node/server/index.ts), [Next.js](https://github.com/vercel/next.js/blob/canary/packages/next/src/server/dev/middleware-turbopack.ts), [Nuxt](https://github.com/nuxt/devtools/blob/main/packages/devtools/src/server-rpc/general.ts)); T3 Code and Vibe Kanban do the same (section 2). (b) The page builds a `vscode://` URL itself: React DevTools' default is `vscode://file/{path}:{line}:{column}` ([utils.js](https://github.com/facebook/react/blob/main/packages/react-devtools-shared/src/utils.js)), and click-to-component supports `vscode`, `vscode-insiders` and `cursor` ([README](https://github.com/ericclemmons/click-to-component/blob/main/packages/click-to-react-component/README.md)).
- **How the editor is found.** `launch-editor` checks `LAUNCH_EDITOR`, then scans running processes (`ps x -o comm=` on macOS) against a table of known editor paths, then `VISUAL`, then `EDITOR` ([guess.js](https://github.com/yyx990803/launch-editor/blob/master/packages/launch-editor/guess.js)); it knows each family's argument style: `-r -g file:L:C` for VS Code and forks, `--line L --column C file` for JetBrains, `file:L:C` for Zed ([get-args.js](https://github.com/yyx990803/launch-editor/blob/master/packages/launch-editor/get-args.js)). It had 28.5M npm downloads in the week of 2026-11-22 ([npm](https://api.npmjs.org/downloads/point/last-week/launch-editor)).
- **Chrome's prompt for camp (b).** Chrome asks before launching an external protocol; the "Always allow" box is offered when the initiating origin is trustworthy, which `http://127.0.0.1` is, and it is remembered per protocol and origin ([external_protocol_dialog.cc](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/ui/views/external_protocol_dialog.cc), [external_protocol_handler.cc](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/external_protocol/external_protocol_handler.cc)). **Inference:** the origin includes the port, and plotkeeper's port moves when 47800 is taken (section 1), so the "always" would not always hold.

### 5.4 An installed app window

- Chromium treats `localhost` and `127.0.0.1` as secure for installability ([installable_evaluator.cc](https://chromium.googlesource.com/chromium/src/+/main/components/webapps/browser/installable/installable_evaluator.cc), [Secure Contexts](https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts)), so the page can be installed as an app with a manifest and icons ([install criteria](https://web.dev/articles/install-criteria)).
- From Chrome 139 links "automatically open in their corresponding installed PWA", and `launch_handler` `focus-existing` hands a new launch to the running window ([navigation management](https://developer.chrome.com/docs/capabilities/pwa-navigation-management), [launch handler](https://developer.chrome.com/docs/web-platform/launch-handler)). **Inference:** that answers "the shortcut opens a new tab every time" (section 1).
- `navigator.setAppBadge(n)` puts a count on the Dock icon of an installed app, with no permission ([badging](https://developer.chrome.com/docs/capabilities/web-apis/badging-api)). `protocol_handlers` accepts only `web+<lowercase>` or safelisted schemes ([protocol handlers](https://developer.chrome.com/docs/web-platform/best-practices/url-protocol-handler)). Window Controls Overlay gives the title-bar area to the page ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/Window_Controls_Overlay_API)).
- Cursor itself offers cursor.com/agents as an installable PWA on Android ([Cloud Agents](https://cursor.com/docs/cloud-agent)).

### 5.5 Menu bar

SwiftBar runs any script as a menu-bar item, and "Streamable" plugins keep running and redraw on each `~~~` line ([SwiftBar](https://github.com/swiftbar/SwiftBar/blob/main/README.md)); Raycast menu-bar commands refresh at most every 10 seconds ([Raycast](https://developers.raycast.com/api-reference/menu-bar-commands)). AgentsRoom's Question pop-up (section 2) is the agent-tool version: a small always-reachable surface that answers without opening the app.

---

## 6. What sticks and what gets ignored

Grounded in sections 2 to 5. Confidence is mine.

1. **A click back to the editor is the one move almost every surviving outside tool made** (Storybook, Vue DevTools, Vite, Next.js, Sourcegraph, Nx, T3 Code, Vibe Kanban). The tools that never made it (Sourcetrail, CodeSee) are gone. *High* that the pattern is universal; *medium* that it is why they survived.
2. **The working version runs on the server, not in the browser:** a local endpoint spawns the editor's CLI, found from the running processes, with no browser prompt (camp (a), section 5.3). *High*.
3. **Outside tools that moved into the IDE kept the outside view too** (Nx graph and Nx Console, Jupyter, Swimm, Sourcegraph). The IDE view is a second door to the same thing, built when the tool has a team behind it. *Medium*.
4. **In agent tools, "act" comes from owning or wrapping the process**, or from the harness's own channel (Remote Control). Tools that only watch do not act; they jump (section 2, pattern 1). *High* for the table; the reason is my inference.
5. **Status in the place you already look, plus one key or click to the waiting agent, is what the benchmark terminals ship:** herdr's sidebar and `agent focus`, cmux's ring and "Click a notification to jump to that workspace", Workmux's `last-done`/`last-agent` and tmux-window icons (section 4). Users name "one glance shows which agent needs you" as herdr's main draw ([herdr.md](herdr.md), "What they love", user reports). *High*.
6. **A destination you have to remember to visit loses** (Backstage's 10%), and **a sidecar of something you already run survives** (Storybook's tab from the dev server, Jupyter as a second tool). Daniel's description, "he visits, looks, leaves", is the first shape. *Medium*: the comparisons are across very different tools.

---

## 7. Daniel's three ideas, against the evidence

### 7.1 Idea 1: an IDE extension embedding the page, synced with the active file

**For it.** Nx Console is the closest precedent: a codebase graph shown "right in your editor", focused on the current file, with 2.4M installs (section 3). The system map is the same kind of thing. Active-file sync is the one thing only an extension can give: the page cannot know which file Daniel is looking at.

**Against it, and blind spots.**

- **The door does not open from inside a webview.** The page's cookie is `SameSite=Strict` (section 1), and a page framed inside a VS Code webview is a cross-site frame. **Inference** (*high*; **unverified** by a run): the cookie is not sent on the frame's requests, so every API call fails with 403; it would need a new way in (a token per frame, or a partitioned cookie), a change to the page's security rule, not a thin wrapper.
- **VS Code's own guidance argues against it:** webviews "sparingly", not for "functionality that is unrelated to the editor", state lost on hide or a high memory cost to keep it (section 5.1). The session list and story rail are not editor-shaped; the map half is.
- **Upkeep per editor.** One extension covers VS Code, Cursor and VSCodium if published to the Marketplace and Open VSX (section 5.1). JetBrains is a second plugin in Kotlin with JCEF; Zed cannot have it at all, and its team does not want it (section 5.2). Continue, with a team, stopped maintaining its JetBrains plugin ([delivery-surfaces.md](delivery-surfaces.md), 5.3). Vibe Kanban auto-installed its VS Code panel and is sunsetting (section 2).
- **It does not solve herdr.** Daniel's agents mostly live in herdr panes, outside the IDE; an IDE panel moves the read-only tab into the IDE, still read-only.
- **A zero-code version exists to try first:** VS Code 1.109+ opens localhost links in its integrated browser by default (section 5.1). If Daniel's IDE is VS Code, he can dock the page there today. **Unverified:** whether the token-to-cookie redirect works in that browser, and whether Cursor has it.

**Cheaper cut of the same idea.** A tiny extension with no webview: it posts the active file to the server and adds a status-bar item and a command, "Show in plotkeeper", that opens the page at that file's part. That keeps active-file sync and drops the webview's costs. Nx Console and Swimm both pair a panel with such in-editor cues (section 3), but no benchmark agent tool ships the cue alone (**Inference** from absence).

**Maintenance:** *M* to *L* for the webview version (security change, extension, two registries, each VS Code release); *S* to *M* for the cue-only extension.

### 7.2 Idea 2: two-way handoff and deep links

**For it.** This is where the evidence agrees most (section 6, findings 1, 2 and 5). It turns the page from a place into a switchboard: Daniel still answers in the native UI, but one click gets him there.

**Three different jumps, three different costs.**

- **Page → file in the IDE.** Copy T3 Code and Vibe Kanban: a server endpoint that runs the editor's CLI with each family's argument style, the editor found by a setting or by `launch-editor`'s process scan (section 5.3), URL-scheme links only as a fallback. *S*. Blind spots:
  - **Which checkout?** The map is drawn for the project's main checkout, while a session's turn changed files in its task's worktree. A file opened from a turn should open in the worktree; from a map part, probably the main checkout, or the worktree of the spotlit session. A decision for Daniel.
  - **Which window?** `code -r -g` reuses the last active window, which may be another project; Cursor needs `--classic` to avoid its Agents window (section 5.1).
  - **Lines.** A map part is a set of files, not a line; a part needs an entry file or a file picker.
- **Page → herdr pane.** Two steps (section 4.3): `herdr agent focus <pane>` (or `pane.focus` over the socket), then raise the terminal with `open -a <terminal>` or Ghostty's AppleScript `focus` by tty (Ghostty 1.4+). Finding the pane: read `HERDR_PANE_ID` in the hook (*S*, needs a new field on the event), or look up the session id in `herdr agent list` (*S*, needs herdr's own Claude and Codex integrations, which Daniel may already run). Blind spots:
  - herdr's focus "move[s] attached clients" (section 4.1): with two clients attached (say, the laptop and a phone over SSH), both move.
  - Apple Events bring a one-time Automation prompt, attributed to the terminal plotkeeper was started from (**unverified**); `open -a` raises the app but not the right window when there are several.
  - Sessions in the IDE's own terminal or agent panel cannot be focused one by one (section 4.3); for Claude Code in VS Code, `vscode://anthropic.claude-code/open?session=<id>` focuses the session's tab (section 2), which covers that case.
  - herdr's pane id changes on a move to another workspace (the old one stays an alias), and herdr TUI and herdr-app are different products with different sockets ([herdr.md](herdr.md), section 1).
- **IDE or herdr → page at this session.** Needs two things the page lacks: an address for one session (`#session=<id>` beside `#project=`), and a way to land in the open tab rather than a new one. Options: an installed app with `launch_handler: focus-existing` (section 5.4); a Claude Code status line with an OSC 8 link built from `session_id` (section 4.4); a herdr plugin key that opens the focused pane's session (section 4.1); a notification whose click opens it (`terminal-notifier -open`). *S* each. Blind spot: the port moves when 47800 is taken, which breaks saved links, an installed app's identity and Chrome's "always allow" (sections 1, 5.3, 5.4).

**Maintenance:** low. An editor table drifts slowly (T3 Code's has 26 entries in one file); the herdr calls depend on its CLI, which has moved fast (0.9.x in two months, [herdr.md](herdr.md)).

### 7.3 Idea 3: acting from plotkeeper

**What exists.** For Claude Code only, the answer hook already lets the page answer a question, a plan or a permission, but only for the session the page is showing at that moment (section 1). That is why it feels read-only.

**Options, by what they need.**

| Option | Reach | What it needs | Cost and risk |
|---|---|---|---|
| **A. Widen the answer hook**: hold the ask whenever the page is open, not only on the selected session, and show the answer in the toast | Claude Code only (Codex has a `PermissionRequest` hook too, per [delivery-surfaces.md](delivery-surfaces.md) 5.2, unwired for answers) | Change the watch from one session to "page alive" in `hook/src/answer.rs` and `ui/answer.ts` | *S* to *M*. The hook holds the call while it waits (status line "Answer in the plotkeeper card"); whether the terminal's own dialog stays usable meanwhile is **unverified** (the hook's comment says the terminal answering ends the wait, `hook/src/answer.rs:1-5`). One ask per session at a time (`hook/src/answer.rs:247-248`). The narrowing comes from danielrispler/Falinks#461, decisions 16 and 22 (`hook/src/answer.rs:1`, `:33-36`), which should be reread first |
| **B. Jump instead of answer** (idea 2's pane jump on the needs-you toast and row) | Every harness in herdr; IDE sessions only to the window | Pane mapping and raise (7.2) | *S*. Answers in the native UI, so no dialog is re-implemented. What the benchmark terminals do (section 6, finding 5) |
| **C. Type through herdr**: follow-up prompts with `herdr agent prompt`, keys with `send-keys` | Any agent in herdr | Pane mapping; herdr refuses a prompt to a blocked agent | *S* for prompts. Answering dialogs by keystrokes means knowing each harness's dialog layout: fragile. Typing into a pane Daniel is typing in needs the draft rule the old app had (`docs/studio/CONTEXT.md`, **Draft**) |
| **D. Hand off to Remote Control** for Claude Code: a link from the row to the session on claude.ai/code | Claude Code sessions with Remote Control on | `remoteControlAtStartup` or `/rc` per session; the session URL, which the hook payload may not carry (**unverified**) | *S* if the URL is findable. First-party, full acting, phone too; another tab, subscription only |
| **E. Own the process again** (start agents from the page into its own terminals) | Everything it starts | Reverses #319 | *XL*, and the reason the Tauri app was retired |

**Blind spots.** Answering from a summary is the risky case: a permission seen out of its terminal context is easy to approve blind, which is why agent view sends you into the session for dialogs (section 2). Acting also makes the page a control surface on 127.0.0.1: today a stolen token can read; with acting it can approve tool calls, which the answer hook already guards with a nonce and file modes (`hook/src/answer.rs:19-20`).

---

## 8. Angles not on Daniel's list

1. **Jump as the primary action.** Make the needs-you toast and row's main action "Go there" (pane focus plus window raise), and keep answering for the cases the hook already covers. Copies herdr, cmux and Workmux (section 6, finding 5).
2. **plotkeeper's words on herdr's rows.** Push the Headline or Intention into herdr's sidebar as a token with `pane report-metadata --token` and a TTL (section 4.1), so the understanding layer reaches Daniel where he already looks. *S*. **Unverified:** how a long token renders.
3. **An installed app window** for the page: its own Dock icon with a needs-you badge, `focus-existing` so every link lands in the one window, out of the tab pile (section 5.4). *S*, but needs a fixed port.
4. **A herdr plugin as the bridge in both directions:** a key that opens the focused pane's session on the page, and a `link_handler` for the page's links printed in panes (section 4.1). The plugin system is "the entire Herdr CLI", so it is small. *S*.
5. **A CLI peer:** `plotkeeper next` (the next session that needs you, like `workmux last-agent`), `plotkeeper jump <session>`, `plotkeeper open <file-or-part>`, bound to herdr keys or IDE tasks. One implementation behind the page's buttons, herdr keys and IDE commands. *S*.
6. **The page as a launcher through herdr, not its own terminals:** "new session here" asks herdr to split a pane and `agent start` in the worktree, so the page starts work without owning a terminal (section 1's `herdr agent start`; `claude-cli://open?cwd=` is the herdr-less fallback, which opens a new terminal window, section 2). *M*. Watch for #319's line: herdr owns the terminal.
7. **The status line as the agent pointing at the page:** a Claude Code status-line segment with a link to the session's page and its one-line Headline (section 4.4). It costs nothing to the agent's context, unlike an MCP tool. *S*. Daniel's own status line, if any, would need to compose with it.
8. **The IDE status-bar item** from 7.1's cheap cut: the needs-you count and "Show in plotkeeper" for the active file, no webview.

---

## 9. Where the benchmark tools agree

- **Jump to the native agent UI rather than answer from outside**, unless the tool owns the PTY: herdr (`agent focus`, notification activation), cmux (notification click to workspace, latest-unread key), Workmux (`last-done`, `last-agent`, dashboard popup), and Claude Code's own agent view (attach for dialogs). They agree.
- **Open in editor from the local server with a table of editors:** T3 Code and Vibe Kanban, the same as Vite, Next.js and Storybook. They agree. Cursor's cloud agents hand off through git instead, a different problem.
- **Acting comes with owning the process:** AgentsRoom, T3 Code, Conductor and Happy own or wrap it; herdr owns the PTY. They agree; plotkeeper is the only one in the set that only watches.
- **No benchmark tool embeds its dashboard in an IDE webview.** Vibe Kanban, outside the benchmark set, did. Cursor's answer for reaching agents from elsewhere is its web page, an installable PWA, Slack and a phone app. Zed has no surface for it. They agree by absence (**Inference**).

---

## 10. Unverified or not read

- Whether the page works inside a VS Code webview iframe or VS Code's integrated browser with its `SameSite=Strict` cookie (7.1); whether Cursor has the integrated browser.
- Whether `herdr agent focus` from a process outside herdr moves the TUI client, and whether `herdr agent list` from outside returns the Claude session id (docs say yes; not run).
- Ghostty AppleScript syntax for `focus` by `tty`, the Automation prompt's attribution, and `open -a` behaviour on macOS 26/27.
- Whether Claude Code's terminal dialog stays usable while `plotkeeper-answer` waits; whether the hook payload or transcript carries a Remote Control session URL.
- Which IDE Daniel uses daily and whether he runs herdr's Claude and Codex integrations; which terminal hosts herdr (this note's own session ran under `TERM_PROGRAM=ghostty`, outside herdr).
- iTerm2 and WezTerm notification-click behaviour; Windsurf's URL scheme; whether JetBrains' IDE Remote Control plugin ships enabled.
- Sourcetrail's 2021 reasons post (did not load); CodeSee's shutdown year.
- AgentsRoom pages are the maker's own; nothing of it was run.
