# Fixture provenance

Where each file under `core/tests/fixtures/` came from (#888, spec #886). `core/tests/fixtures_provenance.rs` fails on a fixture file with no row here and on a row whose path no longer exists, so a new fixture adds its row in the same change.

The source is `real <agent> <version>, <date>, <issue>`, `hand-built: <why>` or `unknown: <what was checked>`. A date is the day the run was recorded when its test or commit says so, else the day of the commit that added the file (`by <date>`). `Edits` says what was changed in a real run's lines; a path written `/w/trial`, `/w/home` or `/Users/me/work/...` stands for a scratch folder the recording used.

Rows were checked against the headers of `core/tests/*.rs`, `git log --follow` and the adding commit's message. A real run in these rows is never to be read as a run from the agent's docs, and the reverse.

| Path | Source | Edits |
|---|---|---|
| `agy/run.jsonl` | real agy 1.5.9, by 2026-11-15, #47 (`core/tests/record-agy-run.sh`) | The script scrubs the hook lines. |
| `agy/version.txt` | real agy 1.5.9, by 2026-11-15, #47 | Written by `record-agy-run.sh`. |
| `agy/brain/145c3c4a-3fac-4c6c-8ffc-b1bd95c0f78a/.system_generated/logs/transcript_full.jsonl` | real agy 1.5.9, by 2026-11-15, #47 (`core/tests/record-agy-run.sh`) | Scrubbed by the script. |
| `agy/brain/145c3c4a-3fac-4c6c-8ffc-b1bd95c0f78a/.system_generated/subagents/c267ee38-db35-4a6f-a334-e63925cb0847.json` | real agy 1.5.9, by 2026-11-15, #47 (`core/tests/record-agy-run.sh`) | Scrubbed by the script. |
| `agy/brain/c267ee38-db35-4a6f-a334-e63925cb0847/.system_generated/logs/transcript_full.jsonl` | real agy 1.5.9, by 2026-11-15, #47 (`core/tests/record-agy-run.sh`) | Scrubbed by the script. |
| `agy/trees/run.jsonl` | real agy 1.5.20, by 2026-11-29, #861 | The hook's own log of one `agy -p` turn that edited `a.txt` and started a background subagent; folder written `/Users/me/work/agy`. |
| `agy/trees/version.txt` | real agy 1.5.20, by 2026-11-29, #861 | Holds the version of the run above. |
| `agy/needs-you.jsonl` | real agy 1.5.20, by 2026-11-29, #862 | An interactive `agy -i` told to use `ask_question`, which Daniel answered "alpha"; folder written `/Users/me/work/ask`. |
| `ask-then-plan.jsonl` | hand-built: written to follow the real v0 payload sequences (headers of `replay.rs` and `needs_you.rs`); added with danielrispler/Falinks#340's first hook events | None to record: no run behind it. |
| `background-agent.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `needs_you.rs`); added with danielrispler/Falinks#328's cards | None to record. |
| `bash-steps.jsonl` | unknown: no test header or commit message (ded400356, danielrispler/Falinks#361) says; its ids and times are patterned (like the hand-built v0 files) | None known. |
| `blocked-run.jsonl` | real Claude Code (version not kept), 2026-11-17, #170 (`docs/studio/development.md`, "Recorded logs") | Scrubbed by `scrub`; recorded before the blocked-command card and its Allow went (#572), so it is not re-recorded. |
| `checkpoint-day.jsonl` | real Claude Code (version not kept), 2026-10-30, danielrispler/Falinks#347 (`docs/studio/development.md`, "Recorded logs") | Scrubbed by `scrub`: the 1788 events of the day, 3 of its 8 sessions with no `SessionEnd`, as the live log had. |
| `checks.jsonl` | unknown: no test header or commit message (ded400356, danielrispler/Falinks#361) says; its ids and times are patterned (like the hand-built v0 files) | None known. |
| `child-question.jsonl` | hand-built: a helper asks a question across its session's `Stop`; `notices.rs` and `questions.rs` call their logs of it hand-written (danielrispler/Falinks#379) | None to record. |
| `closed-at-plan.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `needs_you.rs`); added with danielrispler/Falinks#328's cards | None to record. |
| `cline/run.jsonl` | real Cline CLI 3.0.76, 2026-11-27, #371 | One headless `cline --json` run through the Cline plugin; the scratch folder's path is replaced by `/Users/me/work`. |
| `cline/question.jsonl` | real Cline CLI 3.0.76, by 2026-11-29, #862 | An interactive `cline -i` told to ask which word to put in `a.txt`, answered after 13 s; folder written `/Users/me/work/ask`. |
| `cline/batch.jsonl` | real Cline CLI 3.0.76, by 2026-11-29, #859 | One run that edited `a.txt` and `b.txt`, each in a batch of two `editor` calls, with the plugin's `toolStarted` and `afterModel` lines; folder written `/Users/me/work/edits`. |
| `codex/run.jsonl` | hand-built: from Codex's hook docs (https://learn.chatgpt.com/docs/hooks, read 2026-11-23), not a real run (header of `codex.rs`) | Ids, `tool_response` values and the rollout path are made up. Two sessions run at once. |
| `codex/trial.jsonl` | real Codex 0.171 or 0.172 (`docs/studio/plugin.md`: wave 1's trial), 2026-11-24 (the rollout path in its lines), #369 | A Codex TUI turn that ran `calc.py`, patched it and ran it again; folder written `/w/trial`. |
| `codex/context/raw.jsonl` | real Codex 0.172.0, 2026-11-29, #862 | The lines the installed Codex hooks logged for an interactive run that fixed a buggy `calc.py` in one turn, replacing #856's `codex exec` run (whose `Stop` Codex never delivered); throwaway repo written `/w/trial`, Codex's home `/w/home/.codex`. The `Stop` is the real one, with its `transcript_path`; the session ended by Codex's own "Disconnected from this task", so there is no `SessionEnd`. |
| `codex/context/rollout.jsonl` | real Codex 0.172.0, 2026-11-29, #862 | The run's rollout file trimmed to its four `token_count` records, whose latest `last_token_usage.input_tokens` is 17,563; the file `raw.jsonl`'s `Stop` `transcript_path` names (`/w/home/.codex/sessions/...`). |
| `codex/context/logged.jsonl` | real Codex 0.172.0, 2026-11-29, #862, then edited | `raw.jsonl` as the hook now logs it: its `Stop` carries `context_tokens` 17563. |
| `copilot/run.jsonl` | hand-built: from Copilot's hooks reference (https://docs.github.com/en/copilot/reference/hooks-configuration, read 2026-11-23), not a real run (header of `copilot.rs`) | Tool names `edit` and `Read`, the edit's arguments, the ids and the transcript paths are made up. Session `cs-7a1f` is camelCase, `vs-3c9e` snake_case. |
| `copilot/trial.jsonl` | real Copilot CLI 1.0.117, by 2026-11-29, #860 | `copilot -p` told to run `cat b.txt` and change a word in `a.txt`, with the hook's own log of it; folder written `/Users/me/work/edits`. Its first `bash` call was refused and has no `postToolUse`. |
| `copilot/needs-you.jsonl` | real Copilot CLI 1.0.117, by 2026-11-29, #862 | An interactive `copilot -i` told to run `echo hi > b.txt`, which Daniel approved after 7 s; folder written `/Users/me/work/ask`. |
| `copilot/vscode.jsonl` | hand-built: one VS Code agent turn that edits `hello.txt`, shaped as #423's trial lines are; the agent was not trialled for #860 (header of `copilot.rs`) | None to record. |
| `cursor/run.jsonl` | hand-built: from Cursor's hook docs (https://cursor.com/docs/hooks, read 2026-11-23), not a real run (header of `cursor.rs`) | Ids, values and the transcript path are made up. Two sessions run at once, the first from the CLI, the second from the IDE. |
| `cursor/trial.jsonl` | real Cursor 2026.11.22-e9042b2 (`cursor_version` in its lines), by 2026-11-24, #369 | A Cursor CLI turn that ran `calc.py`, rewrote it and ran it again, its `stop` landing before its reply; folder written `/w/trial`. |
| `cursor/trial-windows.jsonl` | real Cursor 3.35.4 on Windows 11 arm64, 2026-12-16, #1154 | The desktop app, opened from Git Bash, given a Hebrew prompt that has it edit `hello.txt`; the raw payloads of a logging hook, in the order they arrived. The folder is written `C:\Users\me\cursor trial\hello`, each path in its own spelling; the ids are made up, equal where the payloads' were (a `Read` and the `Write` after it share one); `user_email` and `tool_output` are removed; the `studio_*` fields, which plotkeeper's hook adds, are added by hand. |
| `cursor/trial-windows-cli.jsonl` | real Cursor CLI (grok 2.0.21, `cursor_version` `headless`) on Windows 11 arm64, 2026-12-16, #1154 | The same prompt in `agent -p`, started from PowerShell, with `cursor_hook_entries` on; edited as the row above. |
| `elicitation.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `needs_you.rs`); added with danielrispler/Falinks#328's cards | None to record. |
| `failing-bash.jsonl` | hand-built: written to follow the real v0 payload sequences (headers of `replay.rs` and `needs_you.rs`); added with danielrispler/Falinks#340 | None to record. |
| `interrupt-by-esc.jsonl` | real Claude Code (version not kept), 2026-10-30, session `5bb84a4a`, danielrispler/Falinks#459 ("New fixtures from the day log") | Scrubbed by `scrub`. |
| `interrupt-then-prompt.jsonl` | unknown: no test header or commit message (ded400356, danielrispler/Falinks#361) says; its ids and times are patterned (like the hand-built v0 files) | None known. |
| `opencode/run.jsonl` | real OpenCode 2.4.1, 2026-11-27, #370 | Two sessions in two folders; the scratch folders' path is replaced by `/Users/me/work`. Recorded before #718, so its spawn's end names no child. |
| `opencode/asks.jsonl` | real OpenCode 2.4.1, 2026-11-27, #370 | A second run where rules asked before every edit and shell command. |
| `opencode/subagent.jsonl` | real OpenCode 2.4.1, 2026-11-27, #718 | One turn started a background subagent that read a file; its result woke the session. |
| `opencode/context.jsonl` | real OpenCode 2.4.2, 2026-11-28, #719 | A first turn read, wrote and ran a command; a second, by `opencode run -s`, started a background subagent. |
| `ordinary-tickets.jsonl` | real Claude Code (version not kept), by 2026-11-05, danielrispler/Falinks#338's sessions (`phases.rs`: seven `/implement` sessions and one `/wayfinder`) | Scrubbed by `scrub`, every text replaced by "…", commands kept only as phase signals; its folders read `/Users/dev/work/Falinks`. |
| `permission-denied.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `needs_you.rs`); added with danielrispler/Falinks#328's cards | None to record. |
| `permission-write.jsonl` | hand-built: written to follow the real v0 payload sequences (headers of `replay.rs` and `needs_you.rs`); added with danielrispler/Falinks#340 | None to record. |
| `queued-prompt.jsonl` | real Claude Code (version not kept), 2026-10-30, session `2afc85f5`, danielrispler/Falinks#459 ("New fixtures from the day log") | Scrubbed by `scrub`. |
| `qwen/run.jsonl` | hand-built: from Qwen Code's hook docs (https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/, read 2026-11-23), not a real run (header of `qwen.rs`) | The ids, the `tool_response` values, the model name and the transcript path are made up. Two sessions run at once. |
| `qwen/trial.jsonl` | real Qwen Code 0.29.0, 2026-11-29, #857 | A headless `qwen --approval-mode auto-edit` run (model `claude-haiku-5-5` through a custom Anthropic provider) that read `calc.py` (`return a - b`) and edited it to `a + b`; the lines of plotkeeper's installed Qwen extension, which had no `StopFailure` entry yet. Throwaway repo written `/w/trial`, scratch home `/w/home`. Its `Stop` carries `input_tokens` 16223. |
| `sandbox-network.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `needs_you.rs`); added with danielrispler/Falinks#328's cards | None to record. |
| `subagent-run.jsonl` | real Claude Code 2.1.309, 2026-10-31, danielrispler/Falinks#370 (`core/tests/record-subagent-run.sh`) | Scrubbed by `scrub`: a scripted session that spawns a worktree worker and a read-only helper in the background and stops the helper. |
| `subagent-tree.jsonl` | hand-built: `subagents.rs` calls its worker-and-helper session hand-written; added with danielrispler/Falinks#372 | None to record. |
| `times.jsonl` | hand-built: sequential ids (`0b1c2d3e-0000-4a00-8000-00000000a001`), round times and plain prompt text, which `scrub` would not keep; the header of `times.rs` calls it a "scrubbed fixture" | None to record. |
| `transcripts/chain.jsonl` | hand-built: a made-up session (header of `intention.rs`) | None to record. |
| `transcripts/naming.jsonl` | hand-built: a made-up transcript (header of `naming.rs`) | None to record. |
| `two-sessions.jsonl` | hand-built: written to follow the real v0 payload sequences (header of `replay.rs`); added with danielrispler/Falinks#340 | None to record. |
