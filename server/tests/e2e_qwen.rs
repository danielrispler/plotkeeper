//! A real Qwen Code session, recorded end to end (spec #1247, "Testing Decisions", 3): the Windows job's guard against
//! an extension Qwen Code does not load or a hook it cannot start.
//!
//! It runs when `PLOTKEEPER_E2E_QWEN` is set, which the Windows job does after installing Qwen Code from npm, and then
//! fails if `qwen` (npm's `qwen.cmd` on Windows) is not on the PATH. Without the variable it passes at once, so the
//! other systems skip it.
//!
//! The model is a stand-in chat-completions API served from this test, which Qwen Code reaches as its OpenAI provider
//! (`OPENAI_BASE_URL`, `--auth-type openai`) with no login. `plotkeeper install --yes` runs in a scratch home, then
//! `qwen -p` in a scratch repository: the stand-in asks for one `write_file`, then ends the turn.
//!
//! The extension's hooks are asynchronous and `qwen -p` exits without waiting for them, so the stand-in answers only once
//! the prompt is recorded, and a `Stop` hook of the user's own (`node`, in the `args` form, which needs no shell), which install leaves alone, holds the session open until
//! plotkeeper's has written (the Codex test does the same).

use std::{
    fs,
    process::{Command, Stdio},
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{
    chat_answer, install, is_chat, on_path, one_agent_pid, one_turn, recorded, run_agent, stand_in,
    without_verbatim_prefix,
};

const VARIABLE: &str = "PLOTKEEPER_E2E_QWEN";
const FILE: &str = "hello.txt";
const PROMPT: &str = "Add the file hello.txt with the word \"hello\"";
/// The scratch home's name: a space, and on Windows a `$` and a backtick. Qwen Code expands `$NAME` in a hook's command
/// when an environment variable has that name (`$home` read `HOME`, in the VM), so no `$` here is followed by a letter.
const HOME: &str = if cfg!(windows) {
    "the $ `new folder"
} else {
    "the home folder"
};

#[test]
fn a_real_qwen_session_is_recorded_with_its_prompt_file_project_and_process() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    isolated_home::set();
    let name = if cfg!(windows) { "qwen.cmd" } else { "qwen" };
    let qwen =
        on_path(name).unwrap_or_else(|| panic!("{VARIABLE} is set but {name} is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir_all(home.join(".qwen")).unwrap();
    let own = serde_json::json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "node", "args": ["-e", "setTimeout(() => {}, 5000)"] }] }] } });
    fs::write(home.join(".qwen/settings.json"), own.to_string()).unwrap();
    let repo = repo_in(scratch.path(), "repo");
    let target = without_verbatim_prefix(&repo).join(FILE);

    install(
        "qwen",
        &home,
        &qwen,
        &[],
        "Qwen Code: qwen extensions install",
    );

    let log = studio_hook::event_log(&home);
    let prompted = log.clone();
    let write =
        serde_json::json!({ "file_path": target.display().to_string(), "content": "hello\n" });
    let (base, seen) = stand_in(move |url, body| {
        if url.starts_with("/v1/models") {
            return Some(("application/json", r#"{"data":[{"id":"m"}]}"#.to_owned()));
        }
        if !is_chat(url) {
            return None;
        }
        if !body.contains("\"tools\"") || body.contains("\"role\":\"tool\"") {
            return chat_answer(None);
        }
        recorded(&prompted, &["UserPromptSubmit"]);
        chat_answer(Some(("write_file", write.clone())))
    });

    let mut run = Command::new(&qwen);
    run.args([
        "-p",
        PROMPT,
        "--approval-mode",
        "yolo",
        "--auth-type",
        "openai",
    ])
    .current_dir(without_verbatim_prefix(&repo))
    .env("HOME", &home)
    .env("USERPROFILE", &home)
    .env("OPENAI_BASE_URL", format!("{base}/v1"))
    .env("OPENAI_API_KEY", "e2e")
    .env("OPENAI_MODEL", "m")
    .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000")
    .stdin(Stdio::null());
    let (started, status, said) = run_agent(&mut run);
    let events = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
    ];
    let recorded = recorded(&log, &events);
    let names: Vec<_> = recorded
        .iter()
        .map(|l| l["hook_event_name"].as_str())
        .collect();
    let out = format!(
        "qwen {said}\nrequests: {:?}\nrecorded: {names:?}\ndrops: {}",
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
        assert_eq!(line["studio_agent"], "qwen", "{name}");
    }
    one_agent_pid(&recorded, "qwen", &events, started, &out);

    let session = one_turn(&log, &repo, FILE);
    let prompts: Vec<_> = session.prompts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(prompts, [PROMPT], "{out}");
}
