//! A real OpenCode session, recorded end to end (spec #1236, "Testing Decisions", 2): the Windows job's guard against
//! a plugin OpenCode does not load or a hook it cannot start.
//!
//! It runs when `PLOTKEEPER_E2E_OPENCODE` is set, which the Windows job does after installing OpenCode 2, and then
//! fails if `opencode` is not on the PATH. Without the variable it passes at once, so the other systems skip it.
//!
//! The model is a stand-in chat-completions API served from this test, reached as a custom provider named in the
//! scratch home's `opencode.json`. `plotkeeper install --yes` runs in that home, then `opencode run` in a scratch
//! repository: the stand-in asks for one `write` of a file, then ends the turn. OpenCode's plugin sends its lines
//! through hooks that run on their own, so the stand-in answers only once the prompt is recorded.

use std::{
    fs,
    process::{Command, Stdio},
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{on_path, one_turn, recorded, run_agent, sse, stand_in, without_verbatim_prefix};

const VARIABLE: &str = "PLOTKEEPER_E2E_OPENCODE";
const FILE: &str = "hello.txt";
const PROMPT: &str = "Add the file hello.txt with the word \"hello\"";
/// The scratch home's name: a space, and on Windows what PowerShell would expand in double quotes.
const HOME: &str = if cfg!(windows) {
    "the $home `new folder"
} else {
    "the home folder"
};

/// One answer of the model, as a whole chat-completions stream: a call of `write`, or with no `call` a reply.
fn answer(call: Option<serde_json::Value>) -> Option<(&'static str, String)> {
    let delta = match call {
        Some(args) => {
            serde_json::json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_e2e",
            "type": "function", "function": { "name": "write", "arguments": args.to_string() } }] })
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
    let body = sse(&[
        ("message", chunk(delta, None)),
        ("message", chunk(serde_json::json!({}), Some(reason))),
    ]) + "data: [DONE]\n\n";
    Some(("text/event-stream", body))
}

#[test]
fn a_real_opencode_session_is_recorded_with_its_prompt_file_and_project() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let opencode = on_path(if cfg!(windows) {
        "opencode.exe"
    } else {
        "opencode"
    })
    .unwrap_or_else(|| panic!("{VARIABLE} is set but opencode is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir_all(&home).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let target = without_verbatim_prefix(&repo).join(FILE);

    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "--yes"])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PATH", {
            let mut dirs = vec![opencode.parent().unwrap().to_path_buf()];
            dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
            std::env::join_paths(dirs).unwrap()
        })
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains("OpenCode: write plotkeeper's plugin"),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );

    let log = studio_hook::event_log(&home);
    let prompted = log.clone();
    let write = serde_json::json!({ "path": target.display().to_string(), "content": "hello\n" });
    let (base, seen) = stand_in(move |url, body| {
        if !url.starts_with("/v1/chat/completions") {
            return None;
        }
        // OpenCode also asks for a session title, with no tools.
        if !body.contains("\"tools\"") || body.contains("\"role\":\"tool\"") {
            return answer(None);
        }
        recorded(&prompted, &["session.prompt"]);
        answer(Some(write.clone()))
    });
    let config = serde_json::json!({
        "autoupdate": false,
        "model": "stand_in/m",
        "permission": { "*": "allow" },
        "provider": { "stand_in": { "npm": "@ai-sdk/openai-compatible", "name": "stand-in",
            "options": { "baseURL": format!("{base}/v1"), "apiKey": "e2e" },
            "models": { "m": { "name": "m", "tool_call": true, "limit": { "context": 100000, "output": 4000 } } } } }
    });
    fs::write(
        home.join(".config/opencode/opencode.json"),
        config.to_string(),
    )
    .unwrap();

    let mut run = Command::new(&opencode);
    run.args(["run", PROMPT])
        .current_dir(without_verbatim_prefix(&repo))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000")
        .stdin(Stdio::null());
    let (_, status, said) = run_agent(&mut run);
    // `opencode run` exits at the turn's end, which can come before the plugin's line of it: it is not asked for.
    let events = [
        "session.prompt",
        "tool.execute.before",
        "tool.execute.after",
    ];
    let recorded = recorded(&log, &events);
    let names: Vec<_> = recorded
        .iter()
        .map(|l| l["hook_event_name"].as_str())
        .collect();
    let out = format!(
        "opencode {said}\nrequests: {:?}\nrecorded: {names:?}\ndrops: {}",
        seen.lock().unwrap(),
        fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default()
    );
    assert!(status.success(), "{out}");
    assert_eq!(
        fs::read_to_string(&target).unwrap_or_default(),
        "hello\n",
        "{out}"
    );
    for name in events {
        let line = recorded.iter().find(|l| l["hook_event_name"] == name);
        let line = line.unwrap_or_else(|| panic!("no {name} in the log: {out}"));
        assert_eq!(line["studio_agent"], "opencode", "{name}");
    }

    let session = one_turn(&log, &repo, FILE);
    let prompts: Vec<_> = session.prompts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(prompts, [PROMPT], "{out}");
}
