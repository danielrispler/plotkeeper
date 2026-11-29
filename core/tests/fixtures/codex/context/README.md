A real interactive `codex` run (Codex 0.172.0, 2026-11-29, #862) that fixed a buggy `calc.py` in one turn and ended it. It replaces #856's `codex exec` run, whose `Stop` Codex never delivered (its hooks are async, and `exec` exits first), so that fixture's `Stop` was rebuilt; an interactive session delivers its own.

- `raw.jsonl`: the lines plotkeeper's installed Codex hooks logged for it, with the throwaway repo written `/w/trial` and Codex's home `/w/home/.codex`. The `Stop` is the real one, with its `transcript_path`. The session ended by Codex's own "Disconnected from this task", so there is no `SessionEnd`.
- `rollout.jsonl`: the run's rollout file, trimmed to its four `token_count` records, whose latest `last_token_usage.input_tokens` is 17,563, the file `Stop`'s `transcript_path` names (`/w/home/.codex/sessions/...`).
- `logged.jsonl`: `raw.jsonl` as the hook now logs it: the `Stop` carries `context_tokens` 17563.
