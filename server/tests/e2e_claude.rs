//! A real Claude Code session, recorded end to end (spec #936, "Testing Decisions", "End to end"): the Windows job's guard
//! against a hook that silently stops running.
//!
//! It runs when `PLOTKEEPER_E2E_CLAUDE` is set, which the Windows job does after installing Claude Code's native
//! build, and then fails if `claude` (`claude.exe` on Windows) is not on the PATH. Without the variable it passes at
//! once, so macOS and Linux skip it.
//!
//! The model is a stand-in Anthropic Messages API served from this test (a process started in another CI step is gone
//! by the next one). `plotkeeper install --yes` runs in a scratch home, so Claude Code's own `claude plugin
//! marketplace add` and `claude plugin install` wire the hooks, offline: the marketplace is a local folder. Then
//! `claude -p` runs in a scratch repository with `ANTHROPIC_BASE_URL` at the stand-in and `--allowedTools Write`; the
//! stand-in asks for one `Write` of a file there, then ends the turn.
//!
//! `claude -p` also gets two hooks of the test's own through `--settings`: a synchronous `sleep 3` on `Stop` and a
//! `sleep 1` on `SessionEnd`. The hooks install wires are asynchronous, and `claude -p` exits without waiting for one it
//! has just started, so the last events' `plotkeeper-hook` would be cut off before it writes; a synchronous hook that
//! sleeps holds the session open until they have.
//! `docs/studio/plugin.md` ("What the Claude Code plugin does") states this headless limit for real runs (#1128).

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{on_path, one_turn, recorded, run_agent, sse, stand_in, without_verbatim_prefix};

const VARIABLE: &str = "PLOTKEEPER_E2E_CLAUDE";
const FILE: &str = "hello.txt";

/// The stand-in's answer to `/v1/messages`: one `Write` of `file` while the conversation holds no tool result, then a
/// short text that ends the turn.
fn reply(request: &str, file: &str) -> String {
    let start = serde_json::json!({ "type": "message_start", "message": { "id": "msg_e2e", "type": "message",
        "role": "assistant", "model": "e2e", "content": [], "stop_reason": null,
        "usage": { "input_tokens": 1, "output_tokens": 0 } } });
    let stop = serde_json::json!({ "type": "message_stop" });
    if request.contains("\"tool_result\"") || !request.contains("\"Write\"") {
        return sse(&[
            ("message_start", start),
            (
                "content_block_start",
                serde_json::json!({ "type": "content_block_start", "index": 0,
                "content_block": { "type": "text", "text": "" } }),
            ),
            (
                "content_block_delta",
                serde_json::json!({ "type": "content_block_delta", "index": 0,
                "delta": { "type": "text_delta", "text": "done" } }),
            ),
            (
                "content_block_stop",
                serde_json::json!({ "type": "content_block_stop", "index": 0 }),
            ),
            (
                "message_delta",
                serde_json::json!({ "type": "message_delta",
                "delta": { "stop_reason": "end_turn", "stop_sequence": null }, "usage": { "output_tokens": 1 } }),
            ),
            ("message_stop", stop),
        ]);
    }
    // A model takes seconds to answer: the asynchronous `UserPromptSubmit` hook records the turn's start tree in that
    // time, before the file exists. An instant answer would let the write come first.
    thread::sleep(Duration::from_secs(3));
    let input = serde_json::json!({ "file_path": file, "content": "hello\n" }).to_string();
    sse(&[
        ("message_start", start),
        (
            "content_block_start",
            serde_json::json!({ "type": "content_block_start", "index": 0,
            "content_block": { "type": "tool_use", "id": "toolu_e2e", "name": "Write", "input": {} } }),
        ),
        (
            "content_block_delta",
            serde_json::json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "input_json_delta", "partial_json": input } }),
        ),
        (
            "content_block_stop",
            serde_json::json!({ "type": "content_block_stop", "index": 0 }),
        ),
        (
            "message_delta",
            serde_json::json!({ "type": "message_delta",
            "delta": { "stop_reason": "tool_use", "stop_sequence": null }, "usage": { "output_tokens": 1 } }),
        ),
        ("message_stop", stop),
    ])
}

/// The stand-in's answer to a request, whose `Write` names `file`.
fn answer(url: &str, body: &str, file: &str) -> Option<(&'static str, String)> {
    if url.starts_with("/v1/messages/count_tokens") {
        Some(("application/json", r#"{"input_tokens":1}"#.into()))
    } else if url.starts_with("/v1/messages") {
        Some(("text/event-stream", reply(body, file)))
    } else {
        None
    }
}

const EVENTS: [&str; 4] = ["SessionStart", "UserPromptSubmit", "Stop", "SessionEnd"];

/// `claude -p` in `repo` against the stand-in at `base`, with `home` as its home: its process id, and what it said.
/// Fails when it does not end well.
fn run_claude(
    claude: &Path,
    home: &Path,
    repo: &Path,
    base: &str,
    settings: &Path,
) -> (u32, String) {
    let (pid, status, said) = run_agent(
        Command::new(claude)
            .args([
                "-p",
                "write the file",
                "--allowedTools",
                "Write",
                "--settings",
            ])
            .arg(settings)
            .current_dir(repo)
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("ANTHROPIC_API_KEY", "e2e-not-a-key")
            .env("ANTHROPIC_BASE_URL", base)
            .env("DISABLE_AUTOUPDATER", "1")
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .stdin(Stdio::null()),
    );
    assert!(status.success(), "claude {said}");
    (pid, said)
}

#[test]
fn a_real_claude_code_session_is_recorded_with_its_file_and_project() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let claude_name = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let claude = on_path(&claude_name)
        .unwrap_or_else(|| panic!("{VARIABLE} is set but {claude_name} is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join("home");
    fs::create_dir(&home).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let file = repo.join(FILE);
    let named = without_verbatim_prefix(&file).display().to_string();
    let (base, seen) = stand_in(move |url, body| answer(url, body, &named));

    // Every agent on the PATH together, all six on the Windows job: one that cannot be connected fails it. The other
    // end-to-end tests install their own agent alone.
    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "--yes"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains("claude plugin install"),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );

    // The installed hooks are asynchronous, and `claude -p` exits without waiting for one it has just started, so a
    // `Stop` or `SessionEnd` hook would be cut off. A synchronous hook that sleeps holds the session open for it.
    let settings = scratch.path().join("hold.json");
    let hold = serde_json::json!([{ "hooks": [{ "type": "command", "command": "sleep 3" }] }]);
    // `SessionEnd` hooks are cut off after a second and a half.
    let end = serde_json::json!([{ "hooks": [{ "type": "command", "command": "sleep 1" }] }]);
    let hooks = serde_json::json!({ "hooks": { "Stop": hold, "SessionEnd": end } });
    fs::write(&settings, hooks.to_string()).unwrap();

    let (claude_pid, said) = run_claude(&claude, &home, &repo, &base, &settings);
    let out = format!("{said}\nrequests: {:?}", seen.lock().unwrap());
    assert_eq!(
        fs::read_to_string(&file).unwrap_or_default(),
        "hello\n",
        "{out}"
    );

    // The hooks are asynchronous: wait for the four events.
    let log = studio_hook::event_log(&home);
    let recorded = recorded(&log, &EVENTS);
    let drops = fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default();
    for name in EVENTS {
        let line = recorded.iter().find(|l| l["hook_event_name"] == name);
        let line = line
            .unwrap_or_else(|| panic!("no {name} in the log: {recorded:?}\ndrops: {drops}\n{out}"));
        assert_eq!(line["studio_agent"], "claude", "{name}");
        assert_eq!(
            line["studio_pid"], claude_pid,
            "{name}: claude's own process\n{out}"
        );
    }

    one_turn(&log, &repo, FILE);
}
