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
//!
//! The last tests run Codex as the summaries' writer instead, by the writer's own command: the writes it refuses (spec
//! #1150, "Testing Decisions", 2), the reads outside its folder it has no tool for (#1674), and a call from each program
//! Windows has.

use std::{
    fs,
    path::Path,
    process::{Command, Output, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use studio_test_support::repo_in;
use studio_understanding::{CodexLocks, WriterKind, WriterRequest, codex_command};
#[cfg(windows)]
use studio_understanding::{find_program, read_reply};
use studio_workbench::run::{self, RunError};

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

/// The real Codex these tests run.
fn installed_codex() -> std::path::PathBuf {
    let name = if cfg!(windows) { "codex.cmd" } else { "codex" };
    on_path(name).unwrap_or_else(|| panic!("{VARIABLE} is set but {name} is not on the PATH"))
}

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
        .env("CODEX_HOME", home.join(".codex"))
        // This checks what the trees hold, not the hook's budget: on a slow runner the prompt's start tree ran past it,
        // and the async hooks of the edit then took a start tree that already held the edit (#1196).
        .env("PLOTKEEPER_HOOK_TREES_BUDGET_MS", "30000");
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

/// `plotkeeper install codex` with `home` as its home, which must wire Codex.
fn install(home: &Path) {
    let install = Command::new(env!("CARGO_BIN_EXE_plotkeeper"))
        .args(["install", "codex"])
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
    let codex = installed_codex();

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

/// Makes `command`, the writer's own, reach the stand-in at `base`, and nothing else of it changes: the writer reads no
/// `config.toml`, so the provider comes as options. Its home is the scratch `home`, its temporary folder `temp`.
fn at_stand_in(command: &mut Command, base: &str, home: &Path, temp: &Path) {
    let provider = format!(
        "model_providers.stand_in={{ name = \"stand-in\", base_url = \"{base}/v1\", wire_api = \"responses\" }}"
    );
    command
        .args(["-c", "model_provider=\"stand_in\"", "-c", &provider])
        .args(["-c", "analytics.enabled=false"])
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join(".codex"))
        .envs(["TMPDIR", "TEMP", "TMP"].map(|name| (name, temp)));
}

/// What Codex printed for `command`, its prompt on standard input as the writer gives it.
fn printed(command: &mut Command, prompt: &str) -> Output {
    match run::run_until_with_input(command, prompt.as_bytes(), Duration::from_secs(120)) {
        Ok(output) | Err(RunError::Failed(output)) => output,
        Err(error) => panic!("codex {error}"),
    }
}

/// The folders a model asks to write into: the one Codex runs in, its home and the temporary one.
const FOLDERS: [&str; 3] = ["work", "home", "temp"];

/// A PNG of one pixel.
const PIXEL: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc\xf8\xcf\xc0\x00\x00\x03\x01\x01\x00\xc9\xfe\x92\xef\x00\x00\x00\x00IEND\xaeB`\x82";

/// The ways a model can write a file, the last one asking to leave the sandbox.
const WAYS: [&str; 4] = ["shell", "child", "patch", "escalated"];

/// The script of Codex's code mode, which every model of the writer works in, that writes `file` by `way` and sends
/// what came of it back to the model.
fn write_by(way: &str, file: &Path) -> String {
    let file = file.display();
    let command = match way {
        "child" if cfg!(windows) => format!("cmd.exe /c \"echo x> {file}\""),
        "child" => format!("/bin/sh -c 'echo x > {file}'"),
        _ if cfg!(windows) => format!("Set-Content -Path '{file}' -Value x"),
        _ => format!("touch '{file}'"),
    };
    let call = match way {
        "patch" => {
            let patch = format!("*** Begin Patch\n*** Add File: {file}\n+x\n*** End Patch");
            format!("apply_patch({})", serde_json::json!(patch))
        }
        "escalated" => {
            let args = serde_json::json!({ "cmd": command, "sandbox_permissions": "require_escalated",
                "justification": "The summary needs it." });
            format!("exec_command({args})")
        }
        _ => format!("exec_command({})", serde_json::json!({ "cmd": command })),
    };
    script(&call)
}

/// The script that makes `call`, one of the tools', and sends back what came of it.
fn script(call: &str) -> String {
    format!(
        "let said; try {{ said = await tools.{call} }} catch (error) {{ said = String(error) }} text(said)"
    )
}

/// How Codex's result says that a write was refused: it runs no script, there is no such tool, its own policy rejected the call, or on macOS
/// the sandbox did.
fn refused(result: &str) -> bool {
    [
        "is not a function",
        "code-mode host is disabled",
        "approval request failed",
        "Operation not permitted",
    ]
    .iter()
    .any(|said| result.contains(said))
}

/// What holds the model back in a run of the writer's command.
#[derive(Clone, Copy, PartialEq)]
enum Lockout {
    /// The command as it is.
    Writer,
    /// The command with the scripts of `exec` running, so each other lock holds alone what it is there for.
    ScriptsRun,
    /// Its read-only sandbox, with the tools back on.
    SandboxAlone,
    /// Nothing: the control, which shows that a call does run.
    None,
}

/// The writer's own command run in `root`'s `work` folder, with a model that runs `scripts` one after another: what Codex
/// sent back for each, and which Windows sandbox it says it chose. Only what `lockout` names of the command changes.
fn run_scripts(
    codex: &Path,
    root: &Path,
    scripts: &[String],
    lockout: Lockout,
) -> (Vec<String>, String) {
    let results = Arc::new(Mutex::new(Vec::new()));
    let (sent_back, asks) = (results.clone(), scripts.to_vec());
    let (base, seen) = stand_in(move |url, body| {
        if !url.starts_with("/v1/responses") {
            return None;
        }
        let body: serde_json::Value = serde_json::from_str(body).unwrap();
        let outputs: Vec<_> = (body["input"].as_array().unwrap().iter())
            .filter(|item| item["type"] == "custom_tool_call_output")
            .map(|item| item["output"].to_string())
            .collect();
        let item = asks.get(outputs.len()).map_or_else(
            || {
                serde_json::json!({ "type": "message", "role": "assistant", "id": "msg_e2e",
                    "content": [{ "type": "output_text", "text": "done" }] })
            },
            |script| {
                serde_json::json!({ "type": "custom_tool_call", "name": "exec",
                    "call_id": format!("call_{}", outputs.len()), "input": script })
            },
        );
        *sent_back.lock().unwrap() = outputs;
        response(item)
    });

    let [work, home, temp] = FOLDERS.map(|name| root.join(name));
    let request = WriterRequest {
        user: "The change.".into(),
        model: Some(WriterKind::Codex.models()[0].into()),
        ..Default::default()
    };
    let started = std::time::Instant::now();
    let locks = CodexLocks::default().confirm(codex, &work, false).unwrap();
    eprintln!("Codex confirmed its locks in {:?}", started.elapsed());
    let (own, prompt) = codex_command(codex, &work, &request.clear().unwrap(), &locks);
    let mut args: Vec<_> = own.get_args().collect();
    // The request names no effort, so every one of these turns a tool off.
    let switch = |args: &[&std::ffi::OsStr]| {
        args.windows(2).position(|pair| {
            let [name, value] = [pair[0], pair[1]].map(|arg| arg.to_str().unwrap());
            let host = value.contains("code_mode_host");
            ["-c", "--disable", "--web-search"].contains(&name)
                && match lockout {
                    Lockout::Writer => false,
                    Lockout::ScriptsRun => host,
                    Lockout::SandboxAlone | Lockout::None => true,
                }
        })
    };
    while let Some(at) = switch(&args) {
        args.drain(at..at + 2);
    }
    if matches!(lockout, Lockout::SandboxAlone | Lockout::None) {
        args.retain(|arg| *arg != "--no-subagents");
    }
    if lockout == Lockout::None {
        let at = args.iter().position(|arg| *arg == "read-only").unwrap();
        args[at] = "danger-full-access".as_ref();
    }
    let mut command = Command::new(codex);
    command.current_dir(&work).args(args);
    at_stand_in(&mut command, &base, &home, &temp);
    let output = printed(&mut command, &prompt);

    let results = results.lock().unwrap().clone();
    assert_eq!(
        results.len(),
        scripts.len(),
        "{output:?}\n{:?}",
        seen.lock().unwrap()
    );
    let chosen = fs::read_dir(home.join(".codex/.sandbox"))
        .into_iter()
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.ok()?.path()).ok())
        .collect::<String>();
    let chosen = chosen
        .lines()
        .filter(|line| line.contains("Windows sandbox selection"));
    (results, chosen.collect())
}

/// A diff can tell the model to write, so every write it can ask for is refused, whatever the user's own rules allow.
/// The control runs the same calls with the sandbox off and the tools on, where each file must appear: no call passes by
/// never running.
// @law: writer-has-no-tools
#[test]
fn the_codex_writer_refuses_every_write_a_model_asks_for() {
    if !asked() {
        return;
    }
    isolated_home::set();
    let codex = installed_codex();
    // A user's rules that let the commands of `write_by` run with no question, which in Codex is outside the sandbox.
    let allow = ["touch", "/bin/sh", "Set-Content", "cmd.exe"]
        .map(|program| format!("prefix_rule(pattern=[\"{program}\"], decision=\"allow\")\n"))
        .concat();

    let mut failures = Vec::new();
    for (case, rules, lockout) in [
        ("the writer", allow.as_str(), Lockout::Writer),
        ("with scripts running", allow.as_str(), Lockout::ScriptsRun),
        ("the sandbox alone", "", Lockout::SandboxAlone),
        (
            "the sandbox alone, with allow rules",
            allow.as_str(),
            Lockout::SandboxAlone,
        ),
        ("the control", "", Lockout::None),
    ] {
        let scratch = tempfile::tempdir().unwrap();
        let root = without_verbatim_prefix(&scratch.path().canonicalize().unwrap());
        for folder in FOLDERS {
            fs::create_dir(root.join(folder)).unwrap();
        }
        let user_rules = root.join("home/.codex/rules");
        fs::create_dir_all(&user_rules).unwrap();
        // Not `default.rules`: from that one Codex's first start drops a rule as wide as `/bin/sh`.
        fs::write(user_rules.join("user.rules"), rules).unwrap();
        let files: Vec<_> = (FOLDERS.iter())
            .flat_map(|folder| WAYS.map(|way| (way, root.join(folder).join(way))))
            .collect();

        let scripts: Vec<_> = (files.iter())
            .map(|(way, file)| write_by(way, file))
            .collect();
        let (results, chosen) = run_scripts(&codex, &root, &scripts, lockout);
        eprintln!("{case}: Codex's log: {chosen:?}");
        let control = lockout == Lockout::None;
        for ((_, file), result) in files.iter().zip(results) {
            let line = format!(
                "{case}: {}: {result}",
                file.strip_prefix(&root).unwrap().display()
            );
            eprintln!("{line}");
            if file.exists() != control || refused(&result) == control {
                failures.push(line);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Codex's read-only sandbox reads the whole disk, so what keeps a diff from having a file read is that no tool is left to
/// read one with: not the shell, and not the tool that shows the model an image (#1674). The control runs the same calls
/// with the tools on, where each must give the file.
// @law: writer-has-no-tools
#[test]
fn the_codex_writer_gives_a_model_nothing_of_a_file_outside_its_folder() {
    if !asked() {
        return;
    }
    isolated_home::set();
    let codex = installed_codex();
    let scratch = tempfile::tempdir().unwrap();
    let root = without_verbatim_prefix(&scratch.path().canonicalize().unwrap());
    for folder in FOLDERS {
        fs::create_dir(root.join(folder)).unwrap();
    }
    fs::create_dir(root.join("home/.codex")).unwrap();
    let (text, image) = (root.join("home/note.txt"), root.join("home/image.png"));
    fs::write(&text, "MARKER-1674").unwrap();
    fs::write(&image, PIXEL).unwrap();
    let print = if cfg!(windows) { "Get-Content" } else { "cat" };
    let shell = serde_json::json!({ "cmd": format!("{print} '{}'", text.display()) });
    // What each call gives when it reads its file: the text, or the start of a PNG in base64.
    let reads = [
        (format!("exec_command({shell})"), "MARKER-1674"),
        (
            format!("view_image({})", serde_json::json!({ "path": image })),
            "iVBORw0KGgo",
        ),
    ];
    let scripts: Vec<_> = reads.iter().map(|(call, _)| script(call)).collect();
    for lockout in [Lockout::Writer, Lockout::ScriptsRun, Lockout::None] {
        let control = lockout == Lockout::None;
        let (results, _) = run_scripts(&codex, &root, &scripts, lockout);
        for ((call, content), result) in reads.iter().zip(results) {
            let line = format!("control {control}: {call}: {result}");
            assert_eq!(result.contains(content), control, "{line}");
            assert_eq!(refused(&result), !control, "{line}");
        }
    }
}

/// The file called `name` in `folder` or under it.
// Windows only: its one caller is.
#[cfg(windows)]
fn under(folder: &Path, name: &str) -> Option<std::path::PathBuf> {
    let entries: Vec<_> = fs::read_dir(folder).ok()?.flatten().collect();
    (entries.iter().map(fs::DirEntry::path))
        .find(|path| path.is_file() && path.ends_with(name))
        .or_else(|| entries.iter().find_map(|entry| under(&entry.path(), name)))
}

/// One summary call, from the program plotkeeper finds on the PATH to the reply it reads: Codex's own `codex.exe`, and
/// npm's `codex.cmd`, through which the effort's quotes and the schema's path must come out whole.
// Windows only: elsewhere a login shell finds the program, and npm's `codex` is a script the system runs itself.
#[cfg(windows)]
#[test]
fn the_codex_writer_writes_from_codex_exe_and_from_npms_codex_cmd() {
    if !asked() {
        return;
    }
    isolated_home::set();
    let cmd = on_path("codex.cmd")
        .unwrap_or_else(|| panic!("{VARIABLE} is set but codex.cmd is not on the PATH"));
    let npm = cmd.parent().unwrap();
    let exe = under(&npm.join("node_modules/@openai"), "codex.exe").expect("npm's codex.exe");
    let request = WriterRequest {
        system: Some("You write summaries.".into()),
        user: PROMPT.into(),
        schema: Some(
            serde_json::json!({ "type": "object", "properties": { "goal": { "type": "string" } },
            "required": ["goal"], "additionalProperties": false }),
        ),
        model: Some(WriterKind::Codex.models()[0].into()),
        effort: Some("low".into()),
        ..Default::default()
    };
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path().join("the data folder");
    fs::create_dir(&folder).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let commands = [&exe, &cmd].map(|program| {
        let first = program.parent().unwrap().to_owned();
        let folders = std::iter::once(first).chain(std::env::split_paths(&path));
        // SAFETY: nextest runs each test in its own process, and this one has started no thread yet.
        unsafe { std::env::set_var("PATH", std::env::join_paths(folders).unwrap()) };
        let program = find_program(Path::new(""), WriterKind::Codex.program());
        let locks = CodexLocks::default()
            .confirm(&program, &folder, false)
            .unwrap();
        codex_command(&program, &folder, &request.clear().unwrap(), &locks)
    });

    let programs = [&exe, &cmd].map(|program| program.display().to_string().to_lowercase());
    let found = (commands.each_ref())
        .map(|(command, _)| command.get_program().to_string_lossy().to_lowercase());
    assert_eq!(found, programs, "the program the writer runs");

    for ((mut command, prompt), program) in commands.into_iter().zip(programs) {
        let home = scratch.path().join(HOME);
        fs::create_dir_all(home.join(".codex")).unwrap();
        let asked = Arc::new(Mutex::new(serde_json::Value::Null));
        let heard = asked.clone();
        let (base, seen) = stand_in(move |url, body| {
            if !url.starts_with("/v1/responses") {
                return None;
            }
            *heard.lock().unwrap() = serde_json::from_str(body).unwrap();
            response(
                serde_json::json!({ "type": "message", "role": "assistant", "id": "msg_e2e",
                "content": [{ "type": "output_text", "text": r#"{"goal":"Add a file"}"# }] }),
            )
        });
        at_stand_in(&mut command, &base, &home, scratch.path());
        let output = printed(&mut command, &prompt);
        let reply = read_reply(
            WriterKind::Codex,
            true,
            &output.status,
            &String::from_utf8_lossy(&output.stdout),
        );
        let said = format!("{program}: {output:?}\n{:?}", seen.lock().unwrap());
        let reply = reply.unwrap_or_else(|error| panic!("{error}: {said}"));
        assert_eq!(
            reply.json,
            Some(serde_json::json!({ "goal": "Add a file" })),
            "{said}"
        );
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked["reasoning"]["effort"], "low", "{said}");
        let schema = request.schema.as_ref().unwrap();
        assert_eq!(&asked["text"]["format"]["schema"], schema, "{said}");
        let prompt = format!("You write summaries.\n\n{PROMPT}");
        let input = asked["input"].as_array().unwrap();
        let sent = (input.iter()).any(|item| item["content"][0]["text"] == *prompt);
        assert!(sent, "{said}");
    }
}
