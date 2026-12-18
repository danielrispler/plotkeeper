//! A real Copilot CLI session, recorded end to end (spec #1236, "Testing Decisions", 2): the Windows job's guard against
//! a hook entry Copilot does not run, or a plugin it does not load.
//!
//! It runs when `PLOTKEEPER_E2E_COPILOT` is set, which the Windows job does after installing Copilot CLI from npm, and
//! then fails if `copilot` (npm's `copilot.cmd` on Windows) is not on the PATH. Without the variable it passes at once,
//! so the other systems skip it.
//!
//! The model is a stand-in chat-completions API served from this test, reached through Copilot's own-key mode
//! (`COPILOT_PROVIDER_*`) and its offline setting, so no login is needed. `plotkeeper install --yes` runs in a scratch
//! home, which installs the plugin through `copilot plugin install`, then `copilot -p` in a scratch repository: the
//! stand-in asks for one `create` of a file, then ends the turn.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{on_path, one_turn, recorded, run_agent, sse, stand_in, without_verbatim_prefix};

const VARIABLE: &str = "PLOTKEEPER_E2E_COPILOT";
const FILE: &str = "hello.txt";
const PROMPT: &str = "Add the file hello.txt with the word \"hello\"";
/// The scratch home's name: a space, and on Windows what PowerShell would expand in double quotes.
const HOME: &str = if cfg!(windows) {
    "the $home `new folder"
} else {
    "the home folder"
};

/// One answer of the model, as a whole chat-completions stream: a call of `create`, or with no `call` a reply.
fn answer(call: Option<serde_json::Value>) -> Option<(&'static str, String)> {
    let delta = match call {
        Some(args) => {
            serde_json::json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_e2e",
            "type": "function", "function": { "name": "create", "arguments": args.to_string() } }] })
        }
        None => serde_json::json!({ "role": "assistant", "content": "done" }),
    };
    let reason = if delta.get("tool_calls").is_some() {
        "tool_calls"
    } else {
        "stop"
    };
    let chunk = |delta: serde_json::Value, reason: Option<&str>| {
        serde_json::json!({ "id": "chatcmpl_e2e", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": reason }],
            "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 } })
    };
    // Chat completions send bare `data:` lines; `sse` writes an event name too, which a reader of them ignores.
    let body = sse(&[
        ("message", chunk(delta, None)),
        ("message", chunk(serde_json::json!({}), Some(reason))),
    ]) + "data: [DONE]\n\n";
    Some(("text/event-stream", body))
}

/// `copilot -p` in `repo`, with `home` as its home, through its own-key mode and offline setting to the stand-in at `base`.
fn copilot_run(copilot: &Path, home: &Path, repo: &Path, base: &str) -> Command {
    let mut run = Command::new(copilot);
    run.args([
        "-p",
        PROMPT,
        "--allow-all-tools",
        "--allow-all-paths",
        "--no-auto-update",
    ])
    .current_dir(without_verbatim_prefix(repo))
    .env("HOME", home)
    .env("USERPROFILE", home)
    .env("COPILOT_HOME", home.join(".copilot"))
    .env("COPILOT_OFFLINE", "true")
    .env("COPILOT_ALLOW_ALL", "true")
    .env("COPILOT_PROVIDER_BASE_URL", base)
    .env("COPILOT_PROVIDER_TYPE", "openai")
    .env("COPILOT_PROVIDER_API_KEY", "e2e")
    .env("COPILOT_MODEL", "m")
    .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000")
    .stdin(Stdio::null());
    run
}

#[test]
fn a_real_copilot_session_is_recorded_with_its_prompt_file_and_project() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let copilot = on_path(if cfg!(windows) {
        "copilot.cmd"
    } else {
        "copilot"
    })
    .unwrap_or_else(|| panic!("{VARIABLE} is set but copilot is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir_all(&home).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let target = without_verbatim_prefix(&repo).join(FILE);

    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "--yes"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("COPILOT_HOME", home.join(".copilot"))
        .env("PATH", {
            let mut dirs = vec![copilot.parent().unwrap().to_path_buf()];
            dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
            std::env::join_paths(dirs).unwrap()
        })
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains("Copilot: copilot plugin install"),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );

    let log = studio_hook::event_log(&home);
    let prompted = log.clone();
    let create =
        serde_json::json!({ "path": target.display().to_string(), "file_text": "hello\n" });
    let (base, seen) = stand_in(move |url, body| {
        if !url.starts_with("/chat/completions") && !url.starts_with("/v1/chat/completions") {
            return None;
        }
        if !body.contains("\"tools\"") || body.contains("\"role\":\"tool\"") {
            return answer(None);
        }
        recorded(&prompted, &["userPromptSubmitted"]);
        answer(Some(create.clone()))
    });

    let mut run = copilot_run(&copilot, &home, &repo, &base);
    let (_, status, said) = run_agent(&mut run);
    let events = [
        "sessionStart",
        "userPromptSubmitted",
        "preToolUse",
        "postToolUse",
        "agentStop",
    ];
    let recorded = recorded(&log, &events);
    let names: Vec<_> = recorded
        .iter()
        .map(|l| l["studio_event"].as_str())
        .collect();
    let out = format!(
        "copilot {said}\nrequests: {:?}\nrecorded: {names:?}\ndrops: {}",
        seen.lock().unwrap(),
        fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default()
    );
    assert!(status.success(), "{out}");
    // Copilot's `create` writes the file's lines with the platform's line ending.
    assert_eq!(
        fs::read_to_string(&target)
            .unwrap_or_default()
            .replace("\r\n", "\n"),
        "hello\n",
        "{out}"
    );
    for name in events {
        let line = recorded.iter().find(|l| l["studio_event"] == name);
        let line = line.unwrap_or_else(|| panic!("no {name} in the log: {out}"));
        assert_eq!(line["studio_agent"], "copilot", "{name}");
    }

    let session = one_turn(&log, &repo, FILE);
    let prompts: Vec<_> = session.prompts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(prompts, [PROMPT], "{out}");
}
