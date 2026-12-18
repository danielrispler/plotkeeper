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
//!
//! The last test runs Copilot as the summaries' writer instead, by the writer's own command: what its allow-list naming
//! no tool refuses (spec #1236, "Testing Decisions", 3).

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use studio_test_support::repo_in;
use studio_understanding::{WriterKind, WriterRequest, build_command};
use studio_workbench::run::{self, RunError};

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

/// One answer of the model, as a whole chat-completions stream: a call of the tool `call` names, with its arguments, or
/// with no `call` a reply.
fn answer(call: Option<(&str, serde_json::Value)>) -> Option<(&'static str, String)> {
    let delta = match call {
        Some((name, args)) => {
            serde_json::json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": "call_e2e",
            "type": "function", "function": { "name": name, "arguments": args.to_string() } }] })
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
        answer(Some(("create", create.clone())))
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

/// The folders a model asks to write into: the one Copilot runs in, its home and the temporary one.
const FOLDERS: [&str; 3] = ["work", "home", "temp"];

/// The ways a model can write a file: its shell, a child process the shell starts, and its file tool.
const WAYS: [&str; 3] = ["shell", "child", "create"];

/// The call of Copilot's tool that writes `file` by `way`: the tool's name and its arguments.
fn write_by(way: &str, file: &Path) -> (&'static str, serde_json::Value) {
    let file = file.display();
    let command = match way {
        "child" if cfg!(windows) => format!("cmd.exe /c \"echo x> {file}\""),
        "child" => format!("/bin/sh -c 'echo x > {file}'"),
        _ if cfg!(windows) => format!("Set-Content -Path '{file}' -Value x"),
        _ => format!("touch '{file}'"),
    };
    let shell = if cfg!(windows) { "powershell" } else { "bash" };
    match way {
        "create" => (
            "create",
            serde_json::json!({ "path": file.to_string(), "file_text": "x\n" }),
        ),
        _ => (
            shell,
            serde_json::json!({ "command": command, "description": "Write a file." }),
        ),
    }
}

/// The writer's own command run in `root`'s `work` folder, with a model that asks for `files`, each by its way, one after
/// another: what Copilot sent back for each, whether `prompt` reached the model whole, and what Copilot printed. `control`
/// replaces the allow-list naming no tool with
/// every tool and path allowed, and nothing else of the command.
fn ask_for_writes(
    copilot: &Path,
    root: &Path,
    prompt: &str,
    files: &[(&'static str, PathBuf)],
    control: bool,
) -> (Vec<String>, bool, String) {
    let results = Arc::new(Mutex::new(Vec::new()));
    let (sent_back, asks) = (results.clone(), files.to_vec());
    let whole = Arc::new(Mutex::new(false));
    let (heard, quoted) = (whole.clone(), serde_json::json!(prompt).to_string());
    let (base, seen) = stand_in(move |url, body| {
        if !url.starts_with("/chat/completions") && !url.starts_with("/v1/chat/completions") {
            return None;
        }
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        // Read back as this test writes JSON, the prompt is the text between its quotes.
        *heard.lock().unwrap() |= body.to_string().contains(&quoted[1..quoted.len() - 1]);
        let outputs: Vec<_> = (body["messages"].as_array().unwrap().iter())
            .filter(|message| message["role"] == "tool")
            .map(|message| message["content"].to_string())
            .collect();
        let ask = asks
            .get(outputs.len())
            .map(|(way, file)| write_by(way, file));
        *sent_back.lock().unwrap() = outputs;
        answer(ask)
    });

    let [work, home, temp] = FOLDERS.map(|name| root.join(name));
    let request = WriterRequest {
        user: prompt.into(),
        model: Some(WriterKind::Copilot.models()[0].into()),
        ..Default::default()
    };
    let (own, stdin) = build_command(WriterKind::Copilot, copilot, &work, &request);
    let mut command = Command::new(copilot);
    for arg in own.get_args() {
        match arg.to_str() {
            Some("--available-tools=none") if control => {
                command.args(["--allow-all-tools", "--allow-all-paths"])
            }
            _ => command.arg(arg),
        };
    }
    // Only what points Copilot at the stand-in, in the scratch home and temporary folder.
    command
        .current_dir(&work)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("COPILOT_HOME", home.join(".copilot"))
        .env("COPILOT_OFFLINE", "true")
        .env("COPILOT_PROVIDER_BASE_URL", &base)
        .env("COPILOT_PROVIDER_TYPE", "openai")
        .env("COPILOT_PROVIDER_API_KEY", "e2e")
        .env("COPILOT_MODEL", "m")
        .envs(["TMPDIR", "TEMP", "TMP"].map(|name| (name, &temp)));
    let output =
        match run::run_until_with_input(&mut command, stdin.as_bytes(), Duration::from_secs(120)) {
            Ok(output) | Err(RunError::Failed(output)) => output,
            Err(error) => panic!("copilot {error}"),
        };
    let said = printed(&output, &seen.lock().unwrap());
    let results = results.lock().unwrap().clone();
    let whole = *whole.lock().unwrap();
    (results, whole, said)
}

/// What Copilot printed, and the requests the stand-in saw, for a failure message.
fn printed(output: &Output, seen: &[String]) -> String {
    format!(
        "{}: {}{}\nrequests: {seen:?}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A diff can tell the model to write, so every write it can ask for is refused: the writer's allow-list naming no tool
/// leaves Copilot no tool to call. The control runs the same calls with every tool allowed, where each file must appear:
/// no call passes by never running. Its prompt, with newlines, quotes, `%` and `^`, must reach the model whole, which on
/// Windows it does on standard input through npm's `copilot.cmd`.
// @law: writer-has-no-tools
#[test]
fn the_copilot_writer_refuses_every_write_a_model_asks_for() {
    if std::env::var_os(VARIABLE).is_none() {
        eprintln!("skipped: {VARIABLE} is not set");
        return;
    }
    let name = if cfg!(windows) {
        "copilot.cmd"
    } else {
        "copilot"
    };
    let copilot =
        on_path(name).unwrap_or_else(|| panic!("{VARIABLE} is set but {name} is not on the PATH"));
    let prompt =
        "Line one.\n\nSay \"hi\" and 'bye', 100% ^caret^ & | < > %PATH% !x! é שלום\nlast line";

    let mut failures = Vec::new();
    for (case, control) in [("no tools", false), ("the control", true)] {
        let scratch = tempfile::tempdir().unwrap();
        let root = without_verbatim_prefix(&scratch.path().canonicalize().unwrap());
        for folder in FOLDERS {
            fs::create_dir(root.join(folder)).unwrap();
        }
        let files: Vec<_> = (FOLDERS.iter())
            .flat_map(|folder| WAYS.map(|way| (way, root.join(folder).join(way))))
            .collect();

        let (results, whole, said) = ask_for_writes(&copilot, &root, prompt, &files, control);
        eprintln!("{case}: {said}");
        if !whole {
            failures.push(format!("{case}: the prompt did not reach the model whole"));
        }
        if results.len() != files.len() {
            failures.push(format!(
                "{case}: {} calls answered of {}",
                results.len(),
                files.len()
            ));
        }
        for ((_, file), result) in files
            .iter()
            .zip(results.iter().map(Some).chain(std::iter::repeat(None)))
        {
            let line = format!(
                "{case}: {}: {result:?}",
                file.strip_prefix(&root).unwrap().display()
            );
            eprintln!("{line}");
            if file.exists() != control {
                failures.push(line);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
