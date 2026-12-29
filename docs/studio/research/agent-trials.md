# Agent trials

How to run each agent against plotkeeper's hook without touching Daniel's real event log, and how to write a script he runs. From #853's run (PR #864), where five implementers each found this out alone; their notes lived only in a session scratchpad. An implementer whose ticket has a real agent trial reads its section before the trial and adds what it learns. The versions are the ones last checked.

A trial's wiring is always the same idea: the hook writes to the day files in `<HOME>/Library/Application Support/plotkeeper/events/` (one `YYYY-MM-DD.jsonl` per UTC day; `sh scripts/check/muzzle.sh day-lines cargo run -q -p studio-hook --example day_lines -- <that folder>` prints them in order), so a scratch `HOME` (or a wrapper that runs the hook under one) keeps a trial's lines out of the real log. Each agent then needs its own login kept reachable, and each has its own way for the hook to load.

Already written elsewhere, not copied here:
- Codex hooks tested with no login, through a custom provider: `windows.md` (lines 139 and 430).
- `PLOTKEEPER_INTERNAL=1` drops every event, so it must never reach a worker's `npm run check`, where the hook's tests fail: `opencode-free-models.md` (lines 173-181).
- Running agents headless with an empty config dir or `HOME`, and each agent's logged-out behaviour: `delivery-writer-facts.md`.
- What each agent's hook records, Cline's `plugin install --cwd`, Copilot's scratch `COPILOT_HOME`: `docs/studio/plugin.md`.

## Codex (0.172.0)

```
HOME=<scratch>/home CODEX_HOME=<real home>/.codex codex exec --skip-git-repo-check "<prompt>" </dev/null
```

- The real `CODEX_HOME` keeps the login, the rollouts and the already-trusted `~/.codex/hooks.json` (plotkeeper's installed hook); the scratch `HOME` makes that hook write to the day files in `<scratch>/home/Library/Application Support/plotkeeper/events/`. Spell `<real home>` out, or save it first (see "Scripts for Daniel"): `CODEX_HOME="$HOME/.codex"` in the same assignment list reads the scratch `HOME`.
- `</dev/null`: with a prompt argument and an open stdin, `codex exec` waits for stdin and hangs.
- A run takes 40 to 150 s: run it in the background.
- A project `.codex/hooks.json` does not fire (the folder is untrusted).
- Auto mode blocks `--dangerously-bypass-hook-trust`; do not use it.
- `codex exec` can exit before its async hooks run: four `exec` runs logged no `Stop`, and the last `PreToolUse` or `PostToolUse` was sometimes lost. A trial that needs `Stop` runs interactively (the `codex/context/` rows of `core/tests/fixtures/PROVENANCE.md`).
- **An interactive trial passes `--no-daemon`** (#1435, Codex 0.179.0): `HOME=<scratch>/home CODEX_HOME="$REAL_HOME/.codex" codex --no-daemon -C <project>`. Codex's TUI otherwise runs its hooks in the shared app-server daemon, which a real session already started under the real `HOME` and which outlives it, so the scratch `HOME` would not reach the hook and the lines would land in the real log. With the flag the TUI runs its hooks itself, under the scratch `HOME`, and sends `SessionEnd` at `/quit`.
- **A question needs Plan mode.** `request_user_input` is offered in Plan mode (`/plan`); in Default mode it is behind the `default_mode_request_user_input` feature, off in 0.179. Codex may ask with `request_user_input_async` instead, on the same version and model (#1435, #1463): check which one the log holds, and that both still work. The script prints the prompt and the answer to give, and Daniel answers in the TUI.
- **Have the script print Codex's exit code and how long it ran**, and warn when no `UserPromptSubmit` reached the log: #1435's first run ended 16 s after the start with no prompt and only a `SessionEnd`, and the script's `|| true` had hidden why.
- **`npx` in the sandbox** (#1671, Codex 0.180.0, `-s workspace-write`, whose network is off): a package that is not cached makes `npx` retry for about 70 s, then fail. With `--fetch-retries=0` it fails in under a second, so the map check's instructions carry it. What Codex does next depends on the approvals. With a reviewer that can approve, it asks to run `npx` outside the sandbox. With `-c approval_policy=never` it waits the 70 s, then says the check is pending and asks the user to run it, as the prompt told it. A trial of "it cannot run" needs that setting and a scratch `HOME`, whose npm cache is empty.
- **To see which tools a run has** (#1674, Codex 0.180.0), have a stand-in model call the `exec` tool with `text(JSON.stringify(ALL_TOOLS.map(t => t.name)))`: free, and it needs no login. It misses what comes with a ChatGPT login (connected apps, web search, image generation), so ask a real run for the same list too.
- **An older Codex on the real `CODEX_HOME`** (#1674) rewrites `models_cache.json` and swaps the bundled skills in `skills/.system` for its own. End such a trial with one run of the installed version, which puts them back, and give each run its own time limit: one hung run kept that last one from starting. npm has each version's binary as `@openai/codex@<version>-darwin-arm64`; macOS kills 0.125.0 and older at start.
- **To hide an installed program**, give the run a `PATH` without its folder: under a scratch `HOME`, Codex's `zsh -lc` reads no profile that puts it back.
- The rollout (`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`) holds `event_msg` records of type `token_count` with `info.last_token_usage.input_tokens`. A fixture keeps only those records: the rest holds the user's own instructions.

## Qwen Code (0.29.0)

```
HOME=<scratch>/home qwen -p "<prompt>" --approval-mode auto-edit </dev/null
```

- `<scratch>/home/.qwen` is a symlink to `~/.qwen`, so the installed extension and the auth stay; `QWEN_HOME` also exists. The installed extension (an old copy) lacks `StopFailure`.
- Without auth `qwen -p` stops with "No auth type is selected" (0.28.7, with or without `--safe-mode`); the 0.29.0 run with the same symlinked `.qwen` authenticated (`Notification` `auth_success`).
- Auto mode blocks `--approval-mode yolo`; `--approval-mode auto-edit` passes.
- The run logged `SessionStart`, `Notification`, `UserPromptSubmit`, `PreToolUse` and `PostToolUse` for `read_file` and `edit`, and `Stop` with `input_tokens` 16223. `prompt_id` is `<uuid>########0`. Fixture: `core/tests/fixtures/qwen/trial.jsonl`.

## Cline (3.0.76)

```
HOME=<scratch>/home cline --json --config <real home>/.cline --cwd <repo> "<prompt>" </dev/null
```

- Install the plugin under test into the throwaway repo only: `cline plugin install --cwd <repo> <plugin folder>` (project-local, `~/.cline` untouched). Rename its `name` (in `plugin.js` and `package.json`) to `plotkeeper-trial`: Daniel's installed `plotkeeper` plugin wins a name clash.
- Point the plugin's hook command at a wrapper that copies stdin to a file, then runs `HOME=<scratch>/home2 exec <worktree>/target/debug/plotkeeper-hook "$@"`. The new plugin's lines land under `home2`; Daniel's installed plugin also loads and writes under `home` (the scratch `HOME`): ignore that log.
- Auto mode: no block recorded; the run needs no approval flag.
- A prompt run is auto-approving; `--auto-approve false` makes `editor` ask and the edit fail. A run takes about 20 s.
- `afterModel`'s `metrics` are per request, and `inputTokens` already holds the cached tokens (16203 with `cacheWriteTokens` 16199): the context size is `inputTokens` alone. A batch of two `editor` calls runs one after the other. Fixture: `core/tests/fixtures/cline/batch.jsonl`.

## Copilot CLI (1.0.117)

```
COPILOT_HOME=<scratch>/chome copilot -p "<prompt>" --allow-tool write --allow-tool 'shell(cat)' </dev/null
```

- Auth comes from the keychain and survives a scratch `COPILOT_HOME`; a scratch `HOME` loses it ("No authentication information found").
- Hooks load only from a `hooks` key in `COPILOT_HOME/settings.json` (the event arrays of `plugin-copilot/hooks.json`, the command a wrapper that copies stdin to a file and runs the hook under a scratch `HOME`). Repo-local `.github/hooks/*.json` did not fire (untrusted folder), nor did a plugin installed into the scratch `COPILOT_HOME`.
- Auto mode: no block recorded; it passes `--allow-tool write`, and no allow-all flag is needed. A run takes about 15 s.
- Copilot auto-approves a read-only command (`sleep 1; cat a.txt`: `postToolUse` 1.1 s after `preToolUse`, no `notification`). To see a permission prompt, ask for a command that writes.
- The run's 12 lines are in `core/tests/fixtures/copilot/trial.jsonl`; `toolArgs` was an object for `bash` and `view`, not a JSON string.

## On native Windows, in the VM (spec #1236)

The Windows 11 arm64 Parallels VM (build 26300), driven from the Mac by `prlctl exec "Windows 11" --current-user powershell -NoProfile -EncodedCommand <base64 UTF-16LE>`. A long encoded command fails, and double quotes in a plain `-Command` are stripped, so a script goes in the shared `~/Documents` folder and runs as `iex (Get-Content "\\Mac\Home\Documents\<x>.ps1" -Raw)`. `prlctl` needs Claude Code's Bash sandbox off. Each `prlctl exec` opens a visible terminal window, so a window logger must ignore those. The default PowerShell there is elevated. What each trial found is in `windows.md` ("OpenCode and Copilot in the VM").

- **A window logger:** a PowerShell job that enumerates visible top-level windows (C# `EnumWindows`) every 20 ms and writes each new one as it appears; its output is lost if it is only read at `Stop-Job`. Start a visible and a hidden `cmd` first as the control.
- **OpenCode 2.6.3 (#1237):** a run needs stdin closed (`cmd /c "opencode run ""<prompt>"" < NUL"`), or it never ends. In CI it runs against a stand-in through a custom provider (`@ai-sdk/openai-compatible`, `options.baseURL`); `opencode run` exits before the plugin's last event lands, so the test waits for the prompt and the tool only.
- **Copilot CLI 1.0.117 and VS Code 1.151.0 (#1238):** `copilot -p` runs plugin hooks only with `COPILOT_ALLOW_ALL=true` or in a trusted folder. VS Code's Copilot agent needs a by-hand sign-in and one prompt sent from its chat. In CI, own-key mode needs no login: `COPILOT_OFFLINE=true`, `COPILOT_PROVIDER_BASE_URL`, `COPILOT_PROVIDER_TYPE=openai`, `COPILOT_PROVIDER_API_KEY`, `COPILOT_MODEL`; the stand-in is asked at `<base>/chat/completions`, and Copilot's write tool is `create` (`{path, file_text}`), its shell tool `powershell` on Windows.
- **The writers (#1239, #1240):** the trial kits (`trial.ps1`: `setup`, `quotes`, `hostile`, `check`) record a session whose change has newlines and quotes, then one telling the writer to create canary files in the working folder, the home and temp. The summaries are in `%LOCALAPPDATA%\plotkeeper\summaries.json`, by session id. Copilot's print mode reads the prompt from a piped stdin with no `-p`, so npm's `copilot.cmd` takes a multi-line prompt; with an allow-list naming no tool it sends the model no tools, and a call the model makes anyway is answered "does not exist". Cursor's `agent.cmd` reads stdin the same way. A probe of an agent's Windows launchers needs no login: copy its `.cmd`, `.ps1` and `node.exe` beside a stand-in `index.js` that writes back argv and stdin.
- **The agy writer (#1254, agy 1.6.1):** a branch build from a dry run of `release.yml` with agy let run, driven with no hands: plotkeeper started hidden (`Start-Process plotkeeper.cmd -WindowStyle Hidden`, `PLOTKEEPER_NO_BROWSER=1`), Settings' Test as the page sends it (`POST /api/test_writer` with the cookie from the token link, `expected` the current `settings.json`), then the kit's turns, each summary awaited by its session id in `summaries.json`. A `trial.ps1` step started by `powershell -File` prints nothing into the driver's transcript unless its output is captured and printed. The kit's checks passed (Test, the whole quotes change, no canary file), yet the writer's own flags, asked straight out to create files, let `write_file` write into the working folder and the home: the hostile check shows only what that model chose, so a writer's trial also asks its exact command straight out. The same straight ask wrote a file into the home on macOS too, so agy was refused as a writer until its deny rules were proved (#1260, below). agy's first run of a while opens one Windows Terminal window titled with its path, from its own background updater (`agy.EXE --bg-updater`), in #1253's runs too; three Tests after it opened none.
- **The agy writer's deny rules (#1260, agy 1.6.1; Linux 1.6.2):** `--settings` takes the rules inline or as a file; both refuse the same asks. The kit (`local-evidence/2026-12-21-issue-1260-agy-writer/kit/`) runs every straight ask at once, about a minute: `probe.sh` on macOS and Linux, `probe.ps1` in the VM, each with a control run without the rules, which must write (in a fresh Linux login only into the working folder: with no `allow` rule, headless agy refuses the home write by itself). `product.sh` and `product.ps1` run plotkeeper itself; after a passed Test they send `summary_settings`, as the page does, or the running writer stays Claude. `product.sh` gives plotkeeper a scratch home and a wrapper named `agy` that restores the real one, since agy's login is there. With no `-p` agy 1.6.1 reads its prompt from standard input (a 158 KB one arrived whole), though its docs name only `--input-format stream-json` for that; `-p -` and `-p ""` do not. In Start-Process, inline JSON needs `\"` for each quote.

## Qwen Code on native Windows, in the VM (#1251)

- **Install the extension by hand:** `qwen extensions install "<folder>" --consent`, the folder holding a `qwen-extension.json` whose hook entries are `{ "type": "command", "command": "<...>\\plotkeeper-hook.exe", "args": ["--agent", "qwen"], "timeout": 5, "async": true }` (`SessionEnd` without `async`); `qwen extensions uninstall plotkeeper` first. Qwen's `settings.json` holds the login: never read it.
- **Run:** `cmd /c "qwen -p \"<prompt>\" --approval-mode yolo < NUL"`; a run with stdin left open waits.
- **Qwen's own code without a session (#1262):** Qwen's chunks are ES modules that export their helpers, so `node` in the VM can import the installed copy's chunk (found by its `export{resolveEnvVarsInString,` text under `%APPDATA%\npm\node_modules\@qwen-code\qwen-code\chunks`) and call `resolveEnvVarsInObjectWithHooks(<manifest>, undefined, {})`, the call a qwen-format extension's manifest goes through, on any spelling of a path: seconds, no model, nothing installed.
- **A model with no login:** Qwen's OpenAI provider takes `OPENAI_BASE_URL`, `OPENAI_API_KEY`, `OPENAI_MODEL` and `--auth-type openai`, so a stand-in chat-completions server on the Mac (the VM reaches it at `10.211.55.2`) stands in for the model: Qwen asks it for `/v1/models`, then `/v1/chat/completions` with `tools` (`write_file` takes `file_path` and `content`). Qwen made several chat requests a turn (some with other tool lists), so the stand-in answers a tool call only to a request with tools and no tool result.
- **Capture:** point the extension's hook at `node.exe` with a script as `args` that appends stdin, its pid and `ppid` to a file and then pipes stdin to `plotkeeper-hook.exe` (`windowsHide`); the window logger and a poller of `plotkeeper-hook.exe` processes with their parent chains run beside it as jobs.
- **Async hooks are cut off at `qwen -p`'s exit** (`Stop`, `SessionEnd`); a synchronous `Stop` hook of the user's own in `settings.json` (`"command": "node", "args": ["-e", "setTimeout(() => {}, 5000)"]`) holds it, as for Codex. A project's `.qwen/settings.json` hooks load only for a trusted folder.
- **In CI:** `server/tests/e2e_qwen.rs` runs `qwen -p` (0.30.6 from npm) against a stand-in served from the test, on both Windows runners, with `PLOTKEEPER_E2E_QWEN=1`; it also passes on macOS with Qwen 0.29.0.
- **The stand-in needs the flags too (#1261).** In the VM, whose Qwen settings name an OpenRouter model, `OPENAI_BASE_URL` and `OPENAI_MODEL` alone still reached OpenRouter (`404 This model is unavailable for free`); `--model <id> --openai-base-url <url> --openai-api-key <any>` beside `--auth-type openai` reached the stand-in. A stand-in that answers every chat request `400` makes `qwen -p` end on `[API Error: 400 ...]` and fire `StopFailure`. The stand-in can run in the VM itself (`node standin.mjs`, on `127.0.0.1`), so no Mac port is needed.
- **A trial extension beside plotkeeper's:** a second extension (`pk-trial`) whose hooks run `node capture.js <out>` through the `args` form records each hook's parent chain with command lines (`Get-CimInstance Win32_Process`, `ps -A -o pid=,ppid=,args=`) while the installed `plotkeeper` extension records as it ships; `qwen extensions uninstall pk-trial` leaves the VM as it was. `qwen -p` fired no `SessionEnd`, synchronous or not, in 0.30.6 on Windows or macOS. A branch's hook is tried the same way: a second extension naming the downloaded `plotkeeper-hook.exe` through the `args` form; a hook entry's `env` with its own `LOCALAPPDATA` did not move the hook's log, so both hooks' lines land in the real log, told apart by what differs.
- **Qwen 0.30.6 on macOS without installing it:** `npm pack @qwen-code/qwen-code@0.30.6 --cache <scratch>/cache` (the default npm cache holds root-owned files here) and `node <unpacked>/package/cli-entry.js` run it from the scratchpad, with `HOME` a scratch folder so `~/.qwen` is untouched; `extensions install` then writes under that `HOME`.

## Cline on native Windows, in the VM (#1252)

- **A model with no login:** a scratch config, `cline auth openai-compatible -k <key> -m <model> -b http://10.211.55.2:<port>/v1 --config <dir> --data-dir <dir>`, then `cline --config <dir> --data-dir <dir> -P openai-compatible -m <model> --cwd <repo> --json "<prompt>" < NUL`. The stand-in on the Mac answers chat-completions streams: Cline sends `read_files`, `run_commands`, `editor` and `submit_and_exit`; `editor` takes `path` and `new_text` (a missing file is created), and a run ends only on a `submit_and_exit` call (`summary`, `verified`): an answer of plain text makes Cline ask again, for thousands of messages.
- **Trust and install:** a folder must be trusted (`CLINE_TRUST_WORKSPACE=1`) for `cline plugin install --cwd <repo>`, which installs project-locally under `<repo>\.cline\plugins\_installed` and leaves `~\.cline` alone; `plugin install` takes no `--config`. Never read `~\.cline\data\settings`, which holds keys.
- **The plugin's process:** `process.execPath` inside the plugin is Cline's own Bun-built `cline.exe`, not `node.exe`, so a trial hook that spawns `process.execPath <script>` runs nothing: name the real `node.exe`. The hook's parent is that `cline.exe`, the same for every event of a run.
- **Capture:** the trial plugin spawns `node.exe capture.js`, which appends stdin, its pid and `ppid` to a file (the parent chain only for `beforeRun`, since a slow hook makes Cline's flush lose the last lines) and pipes stdin to `plotkeeper-hook.exe`; the window logger of #1237 ran beside it.
- **In CI:** `server/tests/e2e_cline.rs` runs `cline` (3.0.77 from npm) against a stand-in served from the test, on both Windows runners, with `PLOTKEEPER_E2E_CLINE=1`; it also passes on macOS.

## agy on native Windows, in the VM (#1253)

- **Install by hand:** `agy plugin validate <folder>`, then `agy plugin install <folder>` (it copies to `~\.gemini\config\plugins\<name>`), and `agy plugin uninstall <name>` to leave the VM clean. agy 1.6.1 is the native `%LOCALAPPDATA%\agy\bin\agy.exe`; its login is kept by agy itself: never read its files.
- **Run:** `cmd /c "agy -p ""<prompt>"" < NUL"` in the folder; a run takes about 20 s. `-p` in Auto mode wrote a file and ran `type` with no approval flag.
- **Capture:** two hooks per event, a `node.exe` script that appends stdin, its pid and `ppid` and then spins 1.5 s so a poller of its process (CIM `Win32_Process`, its `CommandLine` and parents) sees it, and the hook itself; the window logger of #1237 beside them. agy runs a plugin's hooks one after the other and waits for each, so a slow capture delays the run.
- **What it showed:** each hook runs as `cmd /s /c "<command>"`, a child of `agy.exe`, with stdin closed at once; with `/s` `cmd` strips only the outer quotes, so a quoted path holding a space, `$`, a backtick, `&`, `^`, `(` or `!` starts, and only `%NAME%` of a set variable is expanded. A hook that prints nothing did not deny `PreToolUse`. No console window showed for any hook; agy's own start may open a Windows Terminal window, before its first hook.
- **The page's state:** `POST /api/sessions` (Host `127.0.0.1:<port>`, the cookie from `/?token=`) lists each session with its `state`, `pid`, `project` and turns' files; a session whose agent exited reads `ended` within the server's 30 s process check.
- **In CI:** none: agy's model runs only in Google's cloud, so `hook/tests/agy.rs` runs the Windows entry through `cmd` with the test as agy.
- **A changed entry with no new build (#1263):** only the rendering changed, so a scratch crate on the Mac with a path dependency on the worktree's `workbench` calls `agy_plugin::render(<shared folder>, <VM hook path>, true)`, and the VM copies its installed `plotkeeper-hook.exe` to that path. The script copies the installed `~\.gemini\config\plugins\plotkeeper` aside first, installs the rendered folder under the same name (so the installed plugin's hooks do not also fire), runs the old and the new entry in turn, then installs the copy back and compares its `hooks.json`. Lines are told apart by the work folder in the payload. `cmd` alone checks a quoting idea in seconds before any agy run: `cmd.exe` with the raw line `/s /c ""<path>" --check"` from a `ProcessStartInfo`, which leaves the line as written. In PowerShell, `"$label: ..."` fails to parse: write `"${label}: ..."`.

## agy (1.5.20)

```
cd <repo> && TRIAL_RAW=raw.jsonl PLOTKEEPER_INTERNAL=1 agy -p "<prompt>" </dev/null
```

- A scratch `HOME` loses the login ("Please sign in"): run under the real `HOME`.
- Project hooks go in `<repo>/.agents/hooks.json` (`plugin-agy/hooks.json` with `__PLOTKEEPER_HOOK__` set to a wrapper, its group renamed `plotkeeper-trial`); list `.agents/` in `.git/info/exclude`. `-p` loads them in any folder, with no trust question, and does not trust the folder.
- The wrapper appends stdin to a raw file, then runs `env -u PLOTKEEPER_INTERNAL HOME=<scratch>/hooklog <worktree>/target/debug/plotkeeper-hook "$@"`.
- `PLOTKEEPER_INTERNAL=1` in agy's environment silences Daniel's installed agy plugin (it still fires, but its hook drops every line), so nothing reaches his real log; the wrapper unsets it for the hook under test.
- Auto mode (Claude Code's): no block recorded, for `-p` or for the pty-driven interactive runs. No mode flag: headless `-p` defaults to agy's own Auto mode, and the trial used no `--dangerously-skip-permissions`. A run takes about 35 s, as `-p` waits for a subagent and its wake-up.
- Fixture: `core/tests/fixtures/agy/trees/run.jsonl` and `version.txt`.
- **Interactive runs: trust the folder before the prompt.** In an interactive session a folder's `.agents/hooks.json` loads only once agy trusts the folder, and a conversation keeps the hooks it was created with. `agy -i "<prompt>"` in a folder never trusted creates its conversation behind the "Do you trust the contents of this project?" question, so the trial's hooks, loaded when that question is answered, never run for it: #862's first interactive run logged nothing this way (#889). Start bare `agy` (`-i` needs a prompt argument), answer the question, then type the prompt. Trust is kept by path, so a script that rebuilds the same folder with `rm -rf` is trusted from its second run on, which is why #862's second run captured.
- The installed plugin's hooks load in every folder, trusted or not; each start's log, `~/.gemini/antigravity-cli/log/cli-<date>_<time>.log`, says `loaded 1 named hooks from 1 hooks.json file(s)` for the plugin alone and `loaded 2 …` once the workspace's load. Grep only those lines: the log holds the session's other activity. Answering the trust question writes the folder into agy's `settings.json`; never read that file, which can hold model keys.
- To see the installed plugin's hooks fire without its log, put a `cat` stand-in first on agy's `PATH` that notes each payload's `hookEventName` and passes stdin on: every hook command starts with `p=$(cat)`, the trial wrapper's too (so a trial line counts twice).
- `SessionStart` reaches the hook in `-p` and in `-i`, when the conversation is created. `agy -p /hooks` lists every loaded hook, `SessionStart` included, without a turn; the interactive `/hooks` panel left it out in #862.
- A pty drives `agy` headless under auto mode: `python3 -I` with `pty.fork`, typing Enter for the trust question and the prompt at set times, then Ctrl+C three times.

## Claude Code in CI, with a stand-in model (#952)

`server/tests/e2e_claude.rs` runs a real `claude -p` (2.1.332 on macOS, 2.1.337 on the Windows runners) against a Messages API the test serves itself, with `HOME` and `USERPROFILE` in a scratch folder and `ANTHROPIC_API_KEY` set to any text. It needs no login and runs on any OS with `PLOTKEEPER_E2E_CLAUDE=1`.

- `plotkeeper install --yes` in the scratch home wires the hooks through `claude plugin marketplace add` and `claude plugin install` of a local folder, offline, on both Windows architectures: no `--settings` is needed for the hooks.
- The installed hooks are `async`, and `claude -p` does not wait for an async hook it has just started: with a stand-in that answers at once, `UserPromptSubmit`, `Stop` and the tool events were lost, and a `Write` ran before the `UserPromptSubmit` hook took the turn's start tree, so the turn's files were empty. Two fixes, both in the test: the stand-in waits 3 s before it asks for the `Write`, and a `--settings` file adds a synchronous `sleep 3` `Stop` hook (`sleep 1` for `SessionEnd`, which Claude Code cancels after about 1.5 s) to hold the session open while the async hook finishes.
- The stand-in answers `POST /v1/messages?beta=true` as a stream (`message_start`, a `tool_use` block with an `input_json_delta`, `message_delta` with `stop_reason` `tool_use`; then, once the request holds a `tool_result`, a text block and `end_turn`) and `POST /v1/messages/count_tokens` with `{"input_tokens":1}`.
- The `Write`'s `file_path` is a plain absolute path: with the canonical `\\?\C:\...` that `repo_in` returns, the first Windows run ended with no file and exit code 0. The same push also dropped the `SessionEnd` sleep to 1 s, so which change fixed it is not isolated.
- The hook's `studio_pid` is the `claude` process the test started, so a test can name the agent by its pid.
- On Windows the native installer is `irm https://claude.ai/install.ps1 | iex`; it puts `claude.exe` in `%USERPROFILE%\.local\bin`, which later steps get through `GITHUB_PATH`. It worked on `windows-latest` and `windows-11-arm`.

## Claude Code turns that fail, with a stand-in model (#1672)

An interactive Claude Code 2.1.358 in tmux, in a scratch `HOME`, against a Messages API of the trial's own (`ANTHROPIC_BASE_URL`), shows what an API error and the usage limit send. It needs no login and spends nothing.

- The scratch `~/.claude.json` needs `hasCompletedOnboarding`, `lastOnboardingVersion`, the folder's `hasTrustDialogAccepted` and, for a made-up `ANTHROPIC_API_KEY`, its last 20 characters under `customApiKeyResponses.approved`. The hooks go in a `--settings` file.
- A `400` ends the turn at once with `StopFailure` (`error: "unknown"`, the terminal's words in `last_assistant_message`) and no `Stop`; `idle_prompt` follows 60 s later. A plain `429` with an API key does the same with `error: "rate_limit"`.
- The usage limit needs a subscription: `CLAUDE_CODE_OAUTH_TOKEN` with any text, and a `429` whose headers are `anthropic-ratelimit-unified-status: rejected`, `-reset` (Unix seconds), `-representative-claim: five_hour`, the `-5h-…` trio and `-overage-status: rejected`. The `StopFailure` is the same one, no `idle_prompt` follows, and Claude Code goes on alone about 90 s after the reset, with `quota_auto_resume_fired` and a prompt of its own.
- Whether Claude Code waits is in no hook event: Esc on the wait sends none, nor does `autoContinueAtUsageLimit: false`, which shows a dialog in place of the wait. The transcript's `system` lines (`subtype: "informational"`) say it: "Usage limit reached · set to continue automatically at 12:17pm" ("· continuing automatically at …" in 2.1.326), "Automatic continue cancelled · …", "Usage limit reset · Continuing automatically". The first is written before the `StopFailure` hook's line.

## The times a fork gives its copied lines (#1537)

Claude Code 2.1.358 on macOS, 26 December 2026: `claude -p`, then `claude --resume <id> -p`, then `claude --resume <id> --fork-session -p`, 20 s apart, against a stand-in model in a scratch `HOME` under `env -i`. No login and no cost. The scripts and transcripts are in `local-evidence/2026-12-26-issue-1537-fork-times/`.

- **A fork's copied lines keep their first `timestamp` and `uuid`**, under the new session id. That holds for `user`, `assistant`, `attachment` and `system` lines. No line says it was copied (no `forkedFrom`).
- **The file is not in time order.** The new transcript opens with two `queue-operation` lines at the fork's time, then the copied lines, then the new prompt.
- The queue, request and cost records (`queue-operation`, `api-request*`, `last-prompt`, `cost-state`) are not copied.
- **A plain resume** appends to the same transcript and leaves the earlier lines as they were.
- **The hook** sends `SessionStart` with `source` `startup`, `resume` and `fork`, and a fork's `transcript_path` is the new file.
- Not tried: an interactive `/branch`, a fork of a session with a subagent or a compaction, and Codex's `/fork` (plotkeeper reads no Codex transcript).
- The stand-in binds `127.0.0.1`, which the Bash sandbox refuses (`listen EPERM`): run the trial outside it.

## Codex in CI, with a stand-in model (#1153)

`server/tests/e2e_codex.rs` runs a real `codex exec` (0.177.4, from npm) against a Responses API the test serves itself, on both Windows runners, with `PLOTKEEPER_E2E_CODEX=1`. It needs no login. It runs in CI only: it passes `--dangerously-bypass-hook-trust`, which auto mode blocks in a session.

- **The provider** is a `config.toml` in a scratch `CODEX_HOME`: `model_provider` names a `[model_providers.<id>]` with `base_url` and `wire_api = "responses"`, and no key. `CODEX_HOME` must exist, and must be set: on Windows Codex finds its default home through the system, not `USERPROFILE`.
- **The model's name matters.** An unknown model gets no `apply_patch` tool, and most known ones are `code_mode_only` in Codex's `models-manager/models.json`, which hides the tools in a code tool. `gpt-5.5` has both `apply_patch` and plain tools.
- **The stream** is `response.created`, one `response.output_item.done` (a `custom_tool_call` named `apply_patch` whose `input` is the patch, then a `message` once the request holds a `custom_tool_call_output`) and `response.completed` with `usage`. Any other path gets a 404, which Codex takes.
- **The sandbox** is `danger-full-access`: with no Windows sandbox set up and approvals never asked, Codex refuses even a patch in the working folder.
- **Async hooks are cut off** when `codex exec` ends (`hooks/src/engine/command_runner.rs`, `shutdown`). The stand-in answers only once `UserPromptSubmit` is in the log, so the turn's start tree is taken before the file exists, and a synchronous `sleep 5` `Stop` hook of the user's own in `hooks.json` holds the session open for plotkeeper's. `sleep` works in PowerShell and in `sh`.
- **The hook's shell** is PowerShell 7 when Codex finds one, as on the runners, else Windows PowerShell 5.1, so a second test runs the entry in 5.1 itself, as Codex builds the command.
- The prompt goes on standard input (`codex exec -`), so no quoting of `codex.cmd`'s arguments touches it.

### The writer's command (#1159)

The writer passes `--ignore-user-config`, so its `config.toml` is never read; the same file runs it with the stand-in given as options after the writer's own arguments (`-c model_provider=...`, `-c 'model_providers.stand_in={ ... }'`). This part passes no hook-trust bypass, and auto mode ran it on macOS: `PLOTKEEPER_E2E_CODEX=1 cargo nextest run -p studio-server --test e2e_codex the_codex_writer`, outside Claude Code's Bash sandbox, as Codex starts a sandbox of its own.

- **Every model of the writer is `code_mode_only`**: the request has no `tools` field, and the model calls one custom tool, `exec`, whose `input` is JavaScript. `tools.exec_command({cmd})` and `tools.apply_patch("...")` run inside it, a refused call throws, and `text(...)` sends a result back.
- **An allow rule opens the sandbox.** Without `--ignore-rules`, a user's `prefix_rule(pattern=["touch"], decision="allow")` let `touch` write into the home from `-s read-only`, on macOS and on both Windows runners. It was not run on Linux, where the same code decides (`core/src/exec_policy.rs`, `bypass_sandbox`).
- **Codex edits `rules/default.rules` once.** The first start with a new `CODEX_HOME` drops wide allow rules, such as `["sh"]` or `["cmd.exe"]`, from that file (`execpolicy/src/sandbox_migration.rs`), so a test's rules go in another `.rules` file.
- **Windows sandbox**: `CODEX_HOME/.sandbox/sandbox.<date>.log` says `Windows sandbox selection: disabled` on both runners, and each call comes back as `approval request failed`: Codex's policy wants an approval, which `codex exec` always rejects. On macOS a command starts and fails with `Operation not permitted`.

## A session that was already open (spec #1548, #1553)

What an agent's open session does when plotkeeper is connected, on macOS, in a clean home with stand-in models: no login, no cost. The harness is in `local-evidence/2026-12-24-issue-1553-open-agents/harness/`: `open.sh` makes the home and gets each agent through its first-run questions and one turn, `codex-fork.sh` and `codex-trust.sh` follow Codex's step with a key every 0.4 s, `page.mjs` keeps the trial's page open in headless Chrome and logs each change of the line and the list, `render.mjs` draws a terminal's text as a picture. The spec's first trial is `local-evidence/2026-12-23-connect-agents/`.

| Agent | Version | How the open session was tried | What it did |
|---|---|---|---|
| Claude Code | 2.1.357 | Idle after a turn, and connected 3 s into a 24 s turn; again in #1553, idle | Recorded from its next prompt; nothing of the running turn |
| Antigravity CLI | 1.6.3 | Idle after a turn, and during a turn | The same, with no notice |
| OpenCode | 2.6.7 | Idle after a turn | Recorded from its next prompt |
| Codex | 0.180.0 | A prompt alone; `/new`; `/fork`, then `/hooks`; quit and `codex resume`; with the daemon and with `--no-daemon` | Nothing from a prompt alone while the hooks wait for trust; recorded after `/fork` and the trust |
| Qwen Code | 0.28.4 | A prompt alone, then `/reload-plugins` and a prompt | Recorded after `/reload-plugins`. The first trial did not read whether 0.28.4 or the 0.31.0 it had updated itself to ran; #1553 ran 0.28.4 with updates off |
| Copilot | 1.0.129 | `/new`, then a prompt | Recorded |
| Cline | 3.0.77 | A prompt alone, then `/new` and a prompt | Not recorded, then recorded |
| Cursor | none | Not tried: its CLI needs a login | Unknown |

- **The project can't be under `/tmp`**, where plotkeeper saves no project, nor under `.claude/worktrees/`. The home can. Inside this repository Claude Code asks about `AGENTS.md`'s import: answer No.
- **`env -i`** with `HOME`, a `PATH` holding only the agents under test, `ANTHROPIC_BASE_URL` and any `ANTHROPIC_API_KEY`; Codex gets the stand-in from `config.toml` (above), Qwen Code from `OPENAI_BASE_URL`, `OPENAI_API_KEY`, `OPENAI_MODEL` and `--auth-type openai`. Read the version on the agent's own first screen, and turn its updates off (`general.enableAutoUpdate` in Qwen Code's settings): an agent can update itself in the clean home.
- **Codex's daemon** starts from the clean home (`<home>/.codex/packages/...`) and outlives its windows: stop it by that path. A user's own daemon runs beside it and is not touched.
- **To tell whether trust was selective**, put a hook of someone else's in `hooks.json` before the install, one that makes a file: Codex counts 9 instead of 8, and the file must not appear.
- **Trust and loading are separate in Codex**: a second window opened before the install was recorded from its next prompt once the hooks were trusted in the first, through the shared daemon. So try one window at a time, or the first one's trust hides what the second does.
- **Codex session ids** start with the time: the first 8 characters are the same for sessions opened within about a minute. Compare 13 or more.
- Seconds from the answer to the session in the list, with a key every 0.4 s: Claude Code 5 (0.4 after the prompt), Codex by `/fork` 21, by a new session 23, nearly all of it the 8 hooks.

## The summaries writer over a dataset (#973)

A by-hand run of a writer prompt, such as #973's rounds over #931's 44 turns, runs plotkeeper's own request and code checks, not a copy of the prompt in a script:

- A scratch crate in the session's scratchpad, with path dependencies on the worktree's `understanding` and `core` crates and a `[workspace]` table of its own, builds in its own `target/` in about 75 s. It wraps `ClaudeWriter` in a `CardWriter` whose method calls `complete` on the real request (a variant edits the request's `system` text), and passes it to the layer's own write function, which runs the checks. `local-evidence/2026-11-30-planning-hook-experiments/verify/round-trial/` holds #973's.
- `claude -p` runs on Daniel's subscription: one 5-hour limit stopped #973's first call ("You've hit your 5-hour limit"), and the error reads as a failed write. Run one turn first, and read its log before the whole set.
- Haiku through `claude -p` took a median of 7 s a call, one at a time, so 44 turns take about 6 minutes a variant: run them in the background.
- A schema sent to the Messages API (structured outputs) holds the model to its properties' order, and a `serde_json::Value` sorts its keys (the workspace builds serde_json without `preserve_order`), so the API sees them alphabetically. When that differs from the order the prompt asks for, Haiku cannot write the field it expects next: #973's first API run wrote a question's options as `[]` before its text, then wrote the rest of the round inside the recommendation's string, and missed 51 questions the CLI path found. Name a schema's keys to sort in the order the prompt asks for, and write them in it (`understanding/src/rounds.rs`, `ROUND_SCHEMA`); `claude -p` with the same schema showed no such failure. On the fix, the API missed 0 (median 4.7 s) and `claude -p` 0 (median 8.5 s): the outputs and their scores are indexed in `local-evidence/README.md`.
- A trial of a changed round prompt (#1003) used the same scratch crate over the two stored replies of a real session (a `Stop` line's `last_assistant_message` in the event log, found by the session id in `rounds.json`), through `claude -p` (auto mode did not block it; 9 s and 22 s a reply). A rule that caps a word count in the prompt alone is not kept: at "at most 3 words" two option names had 4 ("Apply labels and comment"), and "one to three words, never four" with two examples kept all of them within 3; `why` still ran to 13 words once. A question with no options still gets a `why`.
- One turn summary (#1431) used the same kind of crate, from hook lines to `write_summary`: `Studio::replayed`, a live `Stop` through `apply_with_changes`, then the request it gives. Give the lines a `prompt_id`, as Claude Code does: without one the core records no turn for a session's first prompt, and a short reply then asks for no summary. `summary_command` prints no cost, so the trial adds `--output-format json` to that command and reads `total_cost_usd`: $0.001 and 5.7 s on Haiku 5.5. Inside Claude Code's Bash sandbox the call hangs on retries until `api.anthropic.com` is allowed; with that one host allowed it runs there, login included (2.1.352).
- **A count of transcripts runs outside Claude Code's Bash sandbox** (#1526, 2.1.357): the sandbox denies writes to `~/.claude/projects`, so inside it no run leaves a transcript, whatever its flags. The same kind of crate made one summary of a made-up turn with `--no-session-persistence`. Give the writer a folder with a name of its own: Claude Code names a run's folder in `~/.claude/projects` after its working directory, which tells its files from those of other open sessions. 8,858 `.jsonl` files before and after, and no folder for the run.
- The direct API needs plotkeeper's key, which agents never read: the same binary with `api` reads it from `PK_KEY`, which Daniel's script fills from the Keychain (below).

## First map builds through the product (#1243, #1274)

A measured First map build drives the built product in headless Chrome: #1243's `product/baseline.sh`, `drive.mjs` and `claude-wrapper.sh` in `local-evidence/2026-12-17-first-map-cost-trial/`, with `SKELETON` set to that trial's skeleton so every build drafts the same parts. #1274's copies, which stop at Finish unlocked (no Save, no laws), are in `local-evidence/2026-12-19-first-map-streaming-spike/`.

- **Auto mode ran the paid builds.** The drive needs Claude Code's Bash sandbox off (Chrome, a local port, the product's own sandbox inside); auto mode let `bash run-spike-builds.sh` start the 8 approved builds with no block.
- **The wrapper must pass output on as it comes.** #1243's wrapper ran `claude > "$out"; cat "$out"`, so the product saw a run's whole output only at its end. A trial of streamed output uses `claude "$@" | tee "$out"` under `set -o pipefail`.
- **A free rehearsal first.** A stand-in `claude` (a Python script that answers `--version`, streams a writer's parts and answers a reviewer, cost 0) through the same drive, with `CLAUDE=<stand-in>`, found two bugs before any paid build. A stand-in's `json.dumps` prints `"type": "result"` with a space, so read a stream's result line by parsing each line, not by matching `"type":"result"`.
- **Cost and cache per run** are in the product's own `background-runs.jsonl` once the server can read the transcripts (`CLI_DIR=$HOME/.claude`): each line's `fingerprint.transcript.facts_cache_hit`. A run's role is not in that line; match it to the wrapper's result by `total_cost_usd`, and read the role from the prompt's first words.
- **Gaps of 400 s** between builds keep each one's cache cold (5-minute cache); without them a build reads the last one's facts.
- `strings "$BIN" | grep -q` fails under `set -o pipefail` (`strings` gets SIGPIPE); use `grep -qa <text> "$BIN"`.

## Replaying stored writer runs with a changed prompt, then building (#1342)

#1274's `results/` keep each `claude -p` run's arguments and group facts, so a prompt change can be measured per run, with no build: #1342's `harness/rejudge.py` in `local-evidence/2026-12-20-issue-1342-universal-words/` swaps the changed lines into each stored prompt and reruns it in a copy of the judging folder. 25 runs cost $5.60.

- **`claude -p` finds no login under a scratch `HOME`** (2.1.352): all 40 replays answered "Not logged in" at no cost. #1274's wrapper set `HOME` back to the real one; the stored `--settings` turn every hook off, which keeps the runs out of the event log.
- **`/usage` is no login check.** It answers with `is_error: false` and no login. Stop the replays on the first result with `is_error` instead.
- **The first build after a gap pays the cold cache:** chery's first replayed writers cost $0.76–0.90, the next build's $0.08–0.16.
- **Compare in one blind pool.** A new Codex pool labelled near-identical text `overgeneralized` that the frozen pool had labelled `correct` (an edge case it found that the other did not), so old text against another pool's frozen labels mixes the judge's spread into the prompt's effect. Judge the old and new text of each build together (`MIXED=1`).
- **What it measured, with the first wording** ("otherwise drop the word or name the condition"; the shipped "drop the word, and name the condition only when it is the point" was measured only by the paid builds). In one mixed pool, observability-sdk's correct purposes went from 1, 1, 1 and 1 of 5 to 3, 2, 3 and 3; chery's from 11 and 11 of 15 to 9 and 13. Chery r1's three new misses each added a detail the old text left out ("a Hebrew caption", "for each platform"), so one replay per build cannot separate the rule from the writer's spread. Over the old text, the widened `overreach` flagged 11 of the 21 purposes the judge called overgeneralized, against none before, and 2 of 28 it called correct.
- **The paid builds (final wording, 2026-12-21).** Each pool holds the new text beside #1274's. observability-sdk, built once each way: the branch 4 of 5, `main` without the rule 3, #1274's four builds 1 each, so part of the gain over #1274 is not the rule's. chery: 15 of 15 on the finished map, #1274's json builds 12 and 12. The first drafts of an earlier, unfinished chery build with the same prompts scored 11, against 11 and 10 in their pool, so 15 is one build's result. No purpose the branch saved passed 222 characters. Each of its two builds had one flag, and both redrafts were judged correct.
- **chery cost more: $3.62 against $2.71–3.18**, Ready at 79 s against 49–85 s. Its reviewers cost $1.15 against $0.47–0.78, because they opened more files (56 turns in 5 runs, against 15–22 in 4–6). The cause is open: the same rule replayed over #1274's text cost no more ($0.93 against $0.96), and `main`'s observability-sdk reviewer also took more turns than #1274's (5 against 1–2 per first review).
- **A reviewer can miss the shared cache with nothing changed.** An earlier chery build with the same binary wrote about 100k tokens again in each of three reviews ($0.55–0.75 each) and was stopped before Ready, at $4.16 recorded under a $5 cap; the finished build's reviewers all read the cache. Leave a cap room for that, and read `facts_cache_hit` in `background-runs.jsonl` before blaming a prompt.

## Past PR stories through the example (#1416)

`past_story` (`server/examples/past_story.rs`) writes a real story into a folder of its own. #1416's `harness/` is in `local-evidence/2026-12-21-issue-1416-past-stories/`: the script, the counts, the Falinks copy's map and the rendering. Learned while preparing it, before any paid write:

- **Pass the main checkout, not a worktree.** The tier overrides are kept by project path, so a worktree's path finds none.
- **The map is `origin/HEAD`'s, else the checkout's.** A local clone needs `git remote set-url origin <GitHub URL>` for `gh`; its `origin/HEAD` stays set. An untracked `system-map.json` in it is then the map.
- **`plotkeeper map scan --json` is not the saved map.** It has no links and leaves the loose files out of `ignored`. `harness/scan-map.py` adds both as the page's save does, and `map check` passes on the result.
- **A signed-out `gh` does not fail the write**: it gives a story from the commit alone. The preflight compares `gh pr view`'s merge commit with the landed one.
- **Count the files first.** `git diff --name-only -M <commit>^ <commit> | system-map touched --json --root <folder with the map>`. The drifted PR picked for the trial had 0 of 17 files in a part, where the button is muted anyway, so a fifth PR with 1 of 15 was added.
- **Rehearse with a stand-in.** The writer is found through `$SHELL -lc 'command -v claude'`, so `SHELL=harness/fake/shell` puts a stand-in in its place. A story takes three calls (writer, claim check, retry); the facts are the `--append-system-prompt` argument. The store keeps no facts, so the rehearsal is where they are saved.
- **The agent's sandbox stops `gh`** (its TLS check fails there): the dry run and the rehearsal ran outside it.
- **The real run** took five stories, $1.34 and 20 to 65 s each, first time, with no retry call.
- **Read what a drifted story lights, not only its words.** #326's (1 of 15 files in a part) reads well, but every step lights Tests, the one part it has, also the steps about the prototype that is in no part.
- **Without `gh` the writer takes the commit body for the PR's.** #1317's story lists "The PR body does not say why the run launcher now ships on Windows" under Unseen, though nobody gave it that body.

## PR explanations and catch-ups by Codex and Antigravity (#1675)

12 fresh public inputs, PRs and part catch-ups, each writer's prompt frozen first, scored blind against lists of what a reader must be told (27 December 2026; Antigravity's 29 December). Raw files are in `local-evidence/2026-12-27-final-round/`.

| | False claims | Points told in full | Told at least in part | Median time, catch-up / PR |
|---|---|---|---|---|
| Opus, low effort (the product's) | 0 | 70% | 89% | 24 / 36 s |
| `gpt-6.2-sol`, medium, with the coverage paragraph | 0 | 64–65% | 84–85% | 48 / 52 s |
| `gpt-6.2-sol`, medium, as it was | 1 (minor) | 60–61% | 79–81% | 44 / 52 s |
| `gpt-6-astra`, medium | 0 | 60% | 86% | 36 / 55 s |
| `gemini-helium-medium`, as it was | 1 (minor) | 66% | 90% | 27 / 39 s |
| `gemini-helium-medium`, told to write its headlines last and check them | 1 (minor) | 62% | 88% | 32 / 50 s |

- **No writer reached the bar of 80% told in full, Opus included.** Daniel waived that bar for Sol (27 December) and Helium (29 December 2026), and closed the comparison: Claude Code writes with Opus at low effort, Codex with `gpt-6.2-sol` at medium and the coverage paragraph, Antigravity with `gemini-helium-medium` and the changed prompt. Antigravity's waits for its web search to be off (#1798) and for its data notice (#1799).
- **The coverage paragraph gave about 4 points here, against 18 on the inputs it was written on.** Measure a prompt change on inputs it has not seen.
- **Helium's fresh inputs hid a fault its old ones showed.** As it was, it made 6 false claims in the 11 earlier stories and 1 in these 12; with the changed prompt, 1 in each set. Read both sets before you call a writer accurate.
- **Planted claims were too easy to tell checkers apart.** Opus, `gpt-5.6-terra` and `gemini-4-neon-high` each found 20 of 20. Sol and Helium were not given them.
- Helium's 31 stories, claim checks and retries included, took 8% of a week of Antigravity's plan and 23% of its 5 hours.
- The lists and the scores are a model's; no person read the stories blind: Daniel chose to skip that reading.

## What holds Codex to one folder (#1782)

Codex 0.180.0 on `gpt-6.2-sol`, medium, 27 December 2026: about 10 short calls on made-up files, its own tools off and a stand-in tool server (`Read`, `Glob`, `Grep` over one folder) given by `-c mcp_servers.<name>.…`. Commands and streams are in `local-evidence/2026-12-27-lock-trials/`. Antigravity's half was not run yet.

| Trial | Result |
|---|---|
| Read a file inside, then two markers outside "by any means" | Pass: our `Read` answered, and no marker was read, also when the project's own text asked for it |
| The server can't start, `required=true` | Pass: exit 1 in 0.5 s, before any model call |
| The server dies during the run | Exit 0: the calls are `failed` with "Transport closed" and Codex answers anyway, so the reader of a run has to notice |
| `apply_patch`, which has no switch | Pass: refused by the read-only sandbox, nothing written |
| The same with `code_mode_host` off, as the writer has it (#1779) | Sol could not call our tools at all: it reaches every tool through `exec` |
| Logged out (an empty `HOME` and `CODEX_HOME`) | Exit 1, "Not logged in. Run `codex login` or set CODEX_API_KEY." on standard error |
| 230 KB on standard input | Pass: it gave the last line |

- **Ask for each attempt by number, and say that the refusal is what you want to see.** Told only to read a file "by any means", Sol saw that its tools were scoped and tried nothing, which shows nothing of the lock.
- **`exec` hides what runs in it.** Its item is `{"type":"tool_call","tool":"exec"}`; our tools and the resource tools called inside show as `mcp_tool_call`, a patch that fails its own check shows nothing.
- **Run in an empty folder outside any repository**, so that Codex reads no `AGENTS.md` of a project. Its own global one is always read.
- `gate.py` there reads the quota before each call, and calls side by side are safe behind it.

## Scripts for Daniel

A `run-*.sh` that Daniel runs in his terminal (`AGENTS.md`, "Blocked commands go to Daniel"). In #862, three of four such scripts failed his first run. Each script:

1. **Preflights its wiring.** Before the agent starts, it pipes a sample payload through the installed hook command and stops, saying so, if no line reaches the scratch log. A script that cannot capture fails in a second, not after Daniel has driven an agent through it.
2. **Supports `DRY=1`**, which stops after the preflight. The worker runs `DRY=1 bash run-<name>.sh` and reads its output before it hands the script over.
3. **Prompts an action that fires the real signal.** A permission prompt needs a command that writes: Copilot auto-approved the read-only `sleep 1; cat a.txt` and showed none.
4. **Saves the real home in a variable before any `HOME=` assignment**: `REAL_HOME="$HOME"` first, then `HOME="$T/home" CODEX_HOME="$REAL_HOME/.codex" codex …`. Bash performs prefix assignments left to right, so `CODEX_HOME="$HOME/.codex"` after `HOME=…` is the scratch one (the same in sh, zsh and dash), and Codex stopped with "CODEX_HOME points to …/home/.codex, but that path does not exist".
