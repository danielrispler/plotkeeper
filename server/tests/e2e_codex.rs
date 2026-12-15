//! A real Codex session, recorded end to end (spec #1150, "Testing Decisions", 1): the Windows job's guard against a
//! hook entry Codex's shell does not run.
//!
//! It runs when `PLOTKEEPER_E2E_CODEX` is set, which the Windows job does after installing Codex from npm, and then
//! fails if `codex` (npm's `codex.cmd` on Windows) is not on the PATH. Without the variable it passes at once, so macOS
//! and Linux skip it.
//!
//! The model is a stand-in Responses API served from this test. `plotkeeper install --yes` runs in a scratch home, then
//! `codex exec` in a scratch repository, with a `config.toml` that names the stand-in as a provider that needs no login.
//! The stand-in asks for one `apply_patch` that adds a file, then ends the turn. The sandbox is off: a Windows with none
//! set up refuses the patch otherwise. Only this test skips Codex's hook trust, which a user gives once in `/hooks`.
//!
//! The hooks install wires are asynchronous and `codex exec` exits without waiting for them, so the stand-in answers
//! only once the prompt is recorded, with the turn's start tree, and a `Stop` hook of the user's own, which install
//! must keep, holds the session open until plotkeeper's has written.

use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use studio_test_support::repo_in;

mod e2e_session;
mod isolated_home;

use e2e_session::{on_path, one_turn, recorded, run_agent, sse, stand_in, without_verbatim_prefix};

const VARIABLE: &str = "PLOTKEEPER_E2E_CODEX";
const FILE: &str = "hello.txt";
const PROMPT: &str = "תוסיף את הקובץ hello.txt עם המילה \"שלום\"";
/// The scratch home's name: a space, and on Windows what PowerShell would expand in double quotes.
const HOME: &str = if cfg!(windows) {
    "the $home `new folder"
} else {
    "the home folder"
};

/// One answer of the model: `item`, as a whole stream.
fn response(item: serde_json::Value) -> Option<(&'static str, String)> {
    let usage = serde_json::json!({ "input_tokens": 1, "output_tokens": 1, "total_tokens": 2 });
    let body = sse(&[
        (
            "response.created",
            serde_json::json!({ "type": "response.created", "response": { "id": "resp_e2e" } }),
        ),
        (
            "response.output_item.done",
            serde_json::json!({ "type": "response.output_item.done", "item": item }),
        ),
        (
            "response.completed",
            serde_json::json!({ "type": "response.completed", "response": { "id": "resp_e2e", "usage": usage } }),
        ),
    ]);
    Some(("text/event-stream", body))
}

/// `codex exec` in `repo`, with `home` as its home, its prompt to come on standard input.
fn codex_exec(codex: &Path, home: &Path, repo: &Path) -> Command {
    let mut command = Command::new(codex);
    command
        .args(["exec", "--dangerously-bypass-hook-trust"])
        .args(["--sandbox", "danger-full-access", "-"])
        .current_dir(without_verbatim_prefix(repo))
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join(".codex"));
    command
}

/// Points the Codex of `home` at the stand-in at `base`, with a model Codex gives its patch tool to.
fn use_stand_in(home: &Path, base: &str) {
    let config = format!(
        "model = \"gpt-5.5\"\nmodel_provider = \"stand_in\"\n\
         [analytics]\nenabled = false\n\
         [model_providers.stand_in]\nname = \"stand-in\"\nbase_url = \"{base}/v1\"\nwire_api = \"responses\"\n"
    );
    fs::write(home.join(".codex/config.toml"), config).unwrap();
}

/// `plotkeeper install --yes` with `home` as its home, which must wire Codex.
fn install(home: &Path) {
    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "--yes"])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&install.stdout);
    assert!(
        install.status.success() && said.contains("Codex: added plotkeeper's hooks"),
        "install: {said}{}",
        String::from_utf8_lossy(&install.stderr)
    );
}

/// Whether the Windows job asked for the real Codex; without it a test here passes at once.
fn asked() -> bool {
    let asked = std::env::var_os(VARIABLE).is_some();
    if !asked {
        eprintln!("skipped: {VARIABLE} is not set");
    }
    asked
}

#[test]
fn a_real_codex_session_is_recorded_with_its_prompt_file_and_project() {
    if !asked() {
        return;
    }
    isolated_home::set();
    let name = if cfg!(windows) { "codex.cmd" } else { "codex" };
    let codex =
        on_path(name).unwrap_or_else(|| panic!("{VARIABLE} is set but {name} is not on the PATH"));

    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir_all(home.join(".codex")).unwrap();
    let own = serde_json::json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "sleep 5" }] }] } });
    let hooks = home.join(".codex/hooks.json");
    fs::write(&hooks, own.to_string()).unwrap();
    let repo = repo_in(scratch.path(), "repo");

    install(&home);

    let log = studio_hook::event_log(&home);
    let prompted = log.clone();
    let (base, seen) = stand_in(move |url, body| {
        if !url.starts_with("/v1/responses") {
            return None;
        }
        if body.contains("\"custom_tool_call_output\"") || !body.contains("\"apply_patch\"") {
            return response(
                serde_json::json!({ "type": "message", "role": "assistant", "id": "msg_e2e",
                "content": [{ "type": "output_text", "text": "done" }] }),
            );
        }
        recorded(&prompted, &["UserPromptSubmit"]);
        let patch = format!("*** Begin Patch\n*** Add File: {FILE}\n+hello\n*** End Patch");
        response(
            serde_json::json!({ "type": "custom_tool_call", "call_id": "call_e2e",
            "name": "apply_patch", "input": patch }),
        )
    });
    use_stand_in(&home, &base);
    let prompt = scratch.path().join("prompt");
    fs::write(&prompt, PROMPT).unwrap();

    let mut exec = codex_exec(&codex, &home, &repo);
    let (_, status, said) = run_agent(exec.stdin(fs::File::open(&prompt).unwrap()));
    let recorded = recorded(&log, &["SessionStart", "UserPromptSubmit", "Stop"]);
    let out = format!(
        "codex {said}\nrequests: {:?}\nhooks: {}\nrecorded: {recorded:?}\ndrops: {}",
        seen.lock().unwrap(),
        fs::read_to_string(&hooks).unwrap(),
        fs::read_to_string(studio_hook::drops_file(&log)).unwrap_or_default()
    );
    assert!(status.success(), "{out}");
    assert_eq!(
        fs::read_to_string(repo.join(FILE)).unwrap_or_default(),
        "hello\n",
        "{out}"
    );
    for name in ["SessionStart", "UserPromptSubmit", "Stop"] {
        let line = recorded.iter().find(|l| l["hook_event_name"] == name);
        let line = line.unwrap_or_else(|| panic!("no {name} in the log: {out}"));
        assert_eq!(line["studio_agent"], "codex", "{name}");
    }

    let session = one_turn(&log, &repo, FILE);
    let prompts: Vec<_> = session.prompts.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(prompts, [PROMPT], "{out}");
}

/// Codex takes PowerShell 7 when there is one, as on the runners, and else Windows PowerShell 5.1, which every Windows
/// has. The entry is run there as Codex 0.177.4 runs it (`hooks/src/engine/command_runner.rs`, `build_command`).
// Windows only: no other system has Windows PowerShell.
#[cfg(windows)]
#[test]
fn the_codex_entry_records_a_prompt_whole_in_windows_powershell_too() {
    if !asked() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let home = scratch.path().join(HOME);
    fs::create_dir(&home).unwrap();
    install(&home);

    let text = fs::read_to_string(home.join(".codex/hooks.json")).unwrap();
    let hooks: serde_json::Value = serde_json::from_str(&text).unwrap();
    let entry = hooks["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    let script = format!(
        "{entry}\nif ($?) {{ exit 0 }}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nexit 1"
    );
    let payload = scratch.path().join("payload");
    let line = serde_json::json!({ "session_id": "e2e", "turn_id": "turn", "hook_event_name": "UserPromptSubmit",
        "cwd": without_verbatim_prefix(scratch.path()), "prompt": PROMPT });
    fs::write(&payload, line.to_string()).unwrap();
    let ran = Command::new("powershell.exe")
        .args(["-Command", &script])
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .stdin(fs::File::open(&payload).unwrap())
        .output()
        .unwrap();

    let recorded = recorded(&studio_hook::event_log(&home), &["UserPromptSubmit"]);
    let prompts: Vec<_> = recorded.iter().map(|l| l["prompt"].as_str()).collect();
    assert_eq!(prompts, [Some(PROMPT)], "{entry}: {ran:?}");
}
