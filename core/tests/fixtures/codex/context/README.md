A real headless `codex exec` run (Codex 0.172.0, 2026-11-29) that ran a buggy `calc.py`, fixed it and ran it again (#856).

- `raw.jsonl`: the lines plotkeeper's installed Codex hooks logged for it, with the throwaway repo written `/w/trial`. Codex 0.172's `exec` never delivered its `Stop` (its hooks are async, and `exec` exits first), so the `Stop` line is built from the fields of a real `Stop` (`../trial.jsonl`), with this run's session, turn and rollout path and its last message.
- `rollout.jsonl`: the run's rollout file, trimmed to its `event_msg` records (the `token_count` ones, whose latest `last_token_usage.input_tokens` is 19,858), the file `Stop`'s `transcript_path` names (`/w/home/.codex/sessions/...`).
- `logged.jsonl`: `raw.jsonl` as the hook now logs it: the `Stop` carries `context_tokens` 19858.
